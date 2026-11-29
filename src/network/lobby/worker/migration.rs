//! Re-form the playing star before releasing the ordered promotion event.
use super::*;
use network::{
    Frame, SessionBinding, codec,
    commands::{Commit, Gameplay},
};
use std::{
    collections::VecDeque,
    io::{Read, Write},
    net::TcpStream,
};

const RESUME_WINDOW: Duration = Duration::from_secs(10);
const HISTORY: usize = 256;

/// Ordered ingress retained until the simulation admits it. A role transition
/// is behind this entire prefix in the same gameplay FIFO.
pub(super) struct History {
    commits: VecDeque<Commit>,
    next: u64,
    pub deadline: u32,
}
impl Default for History {
    fn default() -> Self {
        Self {
            commits: VecDeque::new(),
            next: 0,
            deadline: 25,
        }
    }
}
impl History {
    pub fn retain(&mut self, message: &Message) -> Result<(), String> {
        match message {
            Message::CommandCommit(commit) => {
                if commit.order != self.next {
                    return Err("Migration commit history is out of order".into());
                }
                self.next = self.next.checked_add(1).ok_or("Commit order exhausted")?;
                self.commits.push_back(commit.clone());
                if self.commits.len() > HISTORY {
                    self.commits.pop_front();
                }
            }
            Message::CommandDeadline { after, tick } => {
                if *after != self.next || *tick <= self.deadline {
                    return Err("Migration deadline history is out of order".into());
                }
                self.deadline = *tick;
            }
            _ => (),
        }
        Ok(())
    }
    fn tail(&self, next: u64) -> Result<Vec<Commit>, bool> {
        if next > self.next {
            return Err(true);
        }
        if next < self.commits.front().map_or(self.next, |c| c.order) {
            return Err(false);
        }
        Ok(self
            .commits
            .iter()
            .filter(|c| c.order >= next)
            .cloned()
            .collect())
    }
}

pub(super) struct Coordinator<'a> {
    pub owner: &'a Owner,
    pub binding: SessionBinding,
    pub local_peer: u8,
    pub peers: &'a mut [Option<Connection>; SLOTS],
    pub departed: &'a mut [bool; SLOTS],
    pub history: &'a mut History,
    pub cancel: &'a AtomicBool,
    pub timeout: Duration,
    pub gameplay: &'a mpsc::Sender<Gameplay>,
}
impl Coordinator<'_> {
    fn publish(&self, item: Gameplay) -> Result<(), String> {
        self.gameplay
            .send(item)
            .map_err(|_| "Gameplay ingress queue is closed".into())
    }
    pub fn resume(&mut self) -> Result<u8, String> {
        let (entries, session) = {
            let state = self.owner.lock().map_err(|e| e.to_string())?;
            (
                state.directory.clone(),
                state.session.ok_or("Migration without a session")?,
            )
        };
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Migration cancelled".into());
            }
            let live = std::array::from_fn(|i| !self.departed[i]);
            let candidate = network::directory::successor(&entries, &live)
                .ok_or("No surviving authority candidate")?;
            if candidate == self.local_peer {
                self.collect(&entries, session)?;
                return Ok(candidate);
            }
            let address = entries
                .iter()
                .find(|e| e.0 == candidate)
                .ok_or("Successor address missing")?
                .2;
            // All connects and bounded handshake I/O run on the worker.
            let connected =
                TcpStream::connect_timeout(&address, self.timeout).and_then(|mut socket| {
                    socket.set_nonblocking(true)?;
                    let bytes = codec::encode(&Frame {
                        session,
                        sequence: 0,
                        message: Message::Resume {
                            slot: self.local_peer,
                            next_enqueued: self.history.next,
                            deadline: self.history.deadline,
                        },
                    })
                    .map_err(std::io::Error::other)?;
                    write_until(
                        &mut socket,
                        &bytes,
                        Instant::now() + self.timeout,
                        self.cancel,
                    )?;
                    Ok(socket)
                });
            match connected {
                Ok(socket) => {
                    let connection = self
                        .owner
                        .admit_resume(self.binding, socket, session, candidate, true)
                        .map_err(|e| e.to_string())?;
                    self.peers[usize::from(candidate)] = Some(connection);
                    // Retained old-host frames precede the new authority's tail.
                    self.publish(Gameplay::Authority {
                        binding: self.binding,
                        slot: candidate,
                    })?;
                    return Ok(candidate);
                }
                Err(_) => self.departed[usize::from(candidate)] = true,
            }
        }
    }
    fn collect(
        &mut self,
        entries: &[network::directory::Entry],
        session: [u8; 16],
    ) -> Result<(), String> {
        let end = Instant::now() + RESUME_WINDOW;
        let mut resumed = Vec::new();
        let expected: Vec<_> = entries
            .iter()
            .map(|e| e.0)
            .filter(|&p| p != self.local_peer && !self.departed[usize::from(p)])
            .collect();
        while resumed.len() < expected.len() && Instant::now() < end {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Migration cancelled".into());
            }
            let Some(mut socket) = self
                .owner
                .accept_standby(self.binding)
                .map_err(|e| e.to_string())?
            else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            // Resume has a fixed 13-byte payload. Read exactly it, leaving any
            // following application bytes for the newly adopted transport.
            let mut bytes = [0; codec::HEADER + 13];
            if read_until(
                &mut socket,
                &mut bytes,
                end.min(Instant::now() + self.timeout),
                self.cancel,
            )
            .is_err()
            {
                continue;
            }
            let Ok(frame) = codec::decode(&bytes) else {
                continue;
            };
            let Message::Resume {
                slot,
                next_enqueued,
                deadline,
            } = frame.message
            else {
                continue;
            };
            if frame.session != session
                || frame.sequence != 0
                || !expected.contains(&slot)
                || resumed.iter().any(|(p, _)| *p == slot)
            {
                continue;
            }
            let tail = self.history.tail(next_enqueued);
            if let Err(ahead) = tail {
                let bytes = codec::encode(&Frame {
                    session,
                    sequence: 0,
                    message: Message::ResumeRejected { ahead },
                })
                .map_err(|e| e.to_string())?;
                let _ = write_until(
                    &mut socket,
                    &bytes,
                    end.min(Instant::now() + self.timeout),
                    self.cancel,
                );
                self.departed[usize::from(slot)] = true;
                // Count a rejected survivor as answered, but never send it grants.
                resumed.push((slot, None));
                continue;
            }
            let connection = self
                .owner
                .admit_resume(self.binding, socket, session, slot, false)
                .map_err(|e| e.to_string())?;
            self.peers[usize::from(slot)] = Some(connection);
            self.history.deadline = self.history.deadline.max(deadline);
            resumed.push((
                slot,
                Some((connection, tail.map_err(|_| "Missing migration tail")?)),
            ));
        }
        for (slot, resumed) in &resumed {
            let Some((connection, tail)) = resumed else {
                continue;
            };
            for commit in tail {
                self.owner
                    .send_reliable(*connection, Message::CommandCommit(commit.clone()))
                    .map_err(|e| e.to_string())?;
            }
            self.owner
                .send_reliable(
                    *connection,
                    Message::Authority {
                        slot: self.local_peer,
                        deadline: self.history.deadline,
                    },
                )
                .map_err(|e| e.to_string())?;
            self.departed[usize::from(*slot)] = false;
        }
        self.publish(Gameplay::Ceiling {
            binding: self.binding,
            tick: self.history.deadline,
        })?;
        // Publish absences behind Promoted in the caller, including candidates
        // skipped because their bounded connect failed.
        for &(slot, _, _) in entries {
            if slot != self.local_peer && self.peers[usize::from(slot)].is_none() {
                self.departed[usize::from(slot)] = true;
            }
        }
        Ok(())
    }
}

/// Socket timeouts apply per read/write and restart after partial progress.
/// Check one absolute deadline instead, so a fragmented handshake cannot
/// stretch the ten-second resume window.
fn wait_io<T>(
    end: Instant,
    cancel: &AtomicBool,
    mut operation: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= end {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        match operation() {
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(1))
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => (),
            result => return result,
        }
    }
}
fn read_until(
    socket: &mut TcpStream,
    mut bytes: &mut [u8],
    end: Instant,
    cancel: &AtomicBool,
) -> std::io::Result<()> {
    while !bytes.is_empty() {
        let count = wait_io(end, cancel, || socket.read(bytes))?;
        if count == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        bytes = &mut bytes[count..];
    }
    Ok(())
}
fn write_until(
    socket: &mut TcpStream,
    mut bytes: &[u8],
    end: Instant,
    cancel: &AtomicBool,
) -> std::io::Result<()> {
    while !bytes.is_empty() {
        let count = wait_io(end, cancel, || socket.write(bytes))?;
        if count == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[count..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_partial_handshake_obeys_one_wall_clock_deadline() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        server.set_nonblocking(true).unwrap();
        client.write_all(b"OMT1").unwrap();
        let start = Instant::now();
        let error = read_until(
            &mut server,
            &mut [0; codec::HEADER + 13],
            start + Duration::from_millis(40),
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(start.elapsed() >= Duration::from_millis(40));
    }
    #[test]
    fn bounded_history_detects_ahead_and_expired_prefixes() {
        let mut history = History::default();
        for order in 0..300 {
            history
                .retain(&Message::CommandCommit(Commit {
                    order,
                    due: 400,
                    request: network::commands::Request::player_removal(order, 0),
                }))
                .unwrap();
        }
        assert_eq!(history.commits.len(), 256);
        assert_eq!(history.tail(301), Err(true));
        assert_eq!(history.tail(43), Err(false));
        assert_eq!(history.tail(44).unwrap().len(), 256);
        assert_eq!(history.tail(299).unwrap()[0].order, 299);
        assert!(history.tail(300).unwrap().is_empty());
    }
}

#[cfg(test)]
mod loopback_tests {
    use super::*;
    #[test]
    fn an_ahead_survivor_ends_with_an_explicit_prefix_error() {
        let (host, mut clients) = super::super::tests::playing_peers(2);
        let (late, late_slot) = clients.pop().unwrap();
        let (early, _) = clients.pop().unwrap();
        let binding = host.bind_world(1).unwrap();
        early.bind_world(2).unwrap();
        let late_binding = late.bind_world(3).unwrap();
        let state = host.owner.lock().unwrap();
        let peer = state.peers[usize::from(late_slot)].as_ref().unwrap();
        let target = Connection {
            attempt: binding.attempt(),
            slot: late_slot,
            identity: peer.identity,
        };
        drop(state);
        host.send_gameplay(
            binding,
            Some(target),
            Message::CommandCommit(Commit {
                order: 0,
                due: 35,
                request: network::commands::Request::player_removal(0, 0),
            }),
        )
        .unwrap();
        host.submit_chat(b"ahead prefix".to_vec(), None).unwrap();
        let end = Instant::now() + Duration::from_secs(60);
        while !late.chat_view().is_some_and(|view| {
            view.lines
                .iter()
                .any(|line| line.text.ends_with(b"ahead prefix"))
        }) {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(5));
        }
        drop(host);
        loop {
            if let Some(Update::Failed(error)) = late.poll() {
                assert!(error.contains("ahead of the successor"), "{error}");
                assert!(
                    late.validate_binding(late_binding)
                        .unwrap_err()
                        .contains("ahead of the successor")
                );
                break;
            }
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(5));
        }
    }
}

//! Re-form the playing star before releasing the ordered promotion event.
mod arrivals;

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
    pub fn reset(&mut self, next: u64, deadline: u32) {
        self.commits.clear();
        self.next = next;
        self.deadline = deadline;
    }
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

struct ResumePeer {
    slot: u8,
    next: u64,
    socket: Option<TcpStream>,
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
    pub gameplay: &'a ingress::Sender<Gameplay>,
}
impl Coordinator<'_> {
    fn publish(&self, item: Gameplay) -> Result<(), String> {
        self.gameplay
            .send(item)
            .map_err(|_| "Gameplay ingress queue is closed".into())
    }
    /// The new authority's slot, or `None` when this peer's session is lost:
    /// it was given up on and must not carry the city on by itself.
    pub fn resume(&mut self) -> Result<Option<u8>, String> {
        let started = Instant::now();
        let (entries, session) = {
            let state = self.owner.lock().map_err(|e| e.to_string())?;
            (
                state.directory.clone(),
                state.session.ok_or("Migration without a session")?,
            )
        };
        // Humans still playing besides this peer, including any candidate
        // that is skipped below.
        let others = entries
            .iter()
            .any(|e| e.0 != self.local_peer && !self.departed[usize::from(e.0)]);
        loop {
            pulse::beat();
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Migration cancelled".into());
            }
            let live = std::array::from_fn(|i| !self.departed[i]);
            let candidate = network::directory::successor(&entries, &live)
                .ok_or("No surviving authority candidate")?;
            if candidate == self.local_peer {
                let held = self.collect(&entries, session, others.then_some(started))?;
                return Ok(held.then_some(candidate));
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
            if let Ok(mut socket) = connected {
                // The standby exchange is outside application sequences.
                // Keep the worker here so its History cannot change while
                // the successor asks for the reported prefix (possibly more
                // than once when another peer bridges an expired window).
                let end = Instant::now() + RESUME_WINDOW + self.timeout;
                loop {
                    let reply = read_message(&mut socket, session, end, self.cancel);
                    if self.cancel.load(Ordering::Relaxed) {
                        return Err("Migration cancelled".into());
                    }
                    let Ok(reply) = reply else { break };
                    match reply {
                        Message::ResumeTail { from } => {
                            let sent = match self.history.tail(from) {
                                Ok(tail) => tail.into_iter().try_for_each(|commit| {
                                    send_message(
                                        &mut socket,
                                        session,
                                        Message::CommandCommit(commit),
                                        end,
                                        self.cancel,
                                    )
                                }),
                                Err(ahead) => send_message(
                                    &mut socket,
                                    session,
                                    Message::ResumeRejected { ahead },
                                    end,
                                    self.cancel,
                                ),
                            };
                            if sent.is_err() {
                                break;
                            }
                        }
                        Message::Authority { slot, .. } if slot == candidate => {
                            // The successor counts only survivors who say they
                            // are still there, so neither side acts on a wait
                            // the other has abandoned.
                            if send_message(
                                &mut socket,
                                session,
                                Message::ResumeVerdict { follow: true },
                                end,
                                self.cancel,
                            )
                            .is_err()
                            {
                                break;
                            }
                            let Ok(connection) = self.owner.admit_resume(
                                self.binding,
                                // Kept for the notice below if admission fails.
                                socket.try_clone().map_err(|e| e.to_string())?,
                                session,
                                candidate,
                                true,
                            ) else {
                                break;
                            };
                            self.peers[usize::from(candidate)] = Some(connection);
                            // Retained old-host frames precede the new authority's tail.
                            self.publish(Gameplay::Authority {
                                binding: self.binding,
                                slot: candidate,
                            })?;
                            return Ok(Some(candidate));
                        }
                        Message::ResumeVerdict { follow: false } => return Ok(None),
                        Message::ResumeRejected { ahead } => return Err(rejected(ahead)),
                        _ => break,
                    }
                }
                // Tell a successor that is only stalled that it was given up
                // on; it reads this when it runs again.
                let _ = send_message(
                    &mut socket,
                    session,
                    Message::ResumeVerdict { follow: false },
                    Instant::now() + Duration::from_millis(100),
                    self.cancel,
                );
            }
            // A candidate lost during its standby exchange is no more usable
            // than one whose connect failed. Keep admission order for the next.
            self.departed[usize::from(candidate)] = true;
        }
    }
    /// Re-form the star around this peer. `contested` is the migration's start
    /// when other humans were still playing. Returns false, adopting nobody,
    /// when this peer stalled during such a migration and either no survivor
    /// still follows it or one reports having given it up: those players may
    /// already have another authority.
    fn collect(
        &mut self,
        entries: &[network::directory::Entry],
        session: [u8; 16],
        contested: Option<Instant>,
    ) -> Result<bool, String> {
        let stalled = || contested.is_some_and(|start| pulse::stalled_around(start, RESUME_WINDOW));
        let end = Instant::now() + RESUME_WINDOW;
        let mut resumed = Vec::new();
        let mut gave_up = Vec::new();
        let expected: Vec<_> = entries
            .iter()
            .map(|e| e.0)
            .filter(|&p| p != self.local_peer && !self.departed[usize::from(p)])
            .collect();
        let mut arrivals = arrivals::Arrivals::default();
        // Complete handshakes not yet examined.
        let mut ready = VecDeque::new();
        while resumed.len() + gave_up.len() < expected.len() && Instant::now() < end {
            pulse::beat();
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Migration cancelled".into());
            }
            if ready.is_empty() {
                let accept = || self.owner.accept_standby(self.binding);
                ready.extend(
                    arrivals
                        .poll(accept, self.timeout)
                        .map_err(|e| e.to_string())?,
                );
            }
            let Some((mut socket, bytes)) = ready.pop_front() else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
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
                || resumed.iter().any(|peer: &ResumePeer| peer.slot == slot)
                || gave_up.contains(&slot)
            {
                continue;
            }
            // A survivor sends nothing more until asked, except to say that
            // it stopped waiting. That is already here if this peer stalled.
            if socket.peek(&mut [0]).is_ok_and(|count| count > 0) {
                // It was sent in one write, so do not wait long for the rest.
                let notice = end.min(Instant::now() + Duration::from_millis(250));
                if matches!(
                    read_message(&mut socket, session, notice, self.cancel),
                    Ok(Message::ResumeVerdict { follow: false })
                ) {
                    gave_up.push(slot);
                }
                continue;
            }
            self.history.deadline = self.history.deadline.max(deadline);
            resumed.push(ResumePeer {
                slot,
                next: next_enqueued,
                socket: Some(socket),
            });
        }
        if stalled() && (resumed.is_empty() || !gave_up.is_empty()) {
            for socket in resumed.iter_mut().filter_map(|peer| peer.socket.as_mut()) {
                let _ = send_message(
                    socket,
                    session,
                    Message::ResumeVerdict { follow: false },
                    Instant::now() + Duration::from_millis(100),
                    self.cancel,
                );
            }
            return Ok(false);
        }
        // Try the longest prefix first. If its window expired, a shorter peer
        // may still bridge the gap, after which the longest can supply the rest.
        // One absolute transfer deadline also bounds a silent or broken donor.
        let transfer_end = end.max(Instant::now() + self.timeout);
        resumed.sort_by_key(|peer| std::cmp::Reverse(peer.next));
        loop {
            let mut advanced = false;
            for peer in &mut resumed {
                if peer.next <= self.history.next {
                    continue;
                }
                let Some(socket) = peer.socket.as_mut() else {
                    continue;
                };
                let tail = fetch_tail(
                    socket,
                    session,
                    self.history.next,
                    peer.next,
                    transfer_end,
                    self.cancel,
                );
                match tail {
                    Ok(Some(tail)) => {
                        for commit in tail {
                            self.history
                                .retain(&Message::CommandCommit(commit.clone()))?;
                            self.publish(Gameplay::Adopted {
                                binding: self.binding,
                                commit,
                            })?;
                        }
                        advanced = true;
                        break;
                    }
                    Ok(None) => (), // Another peer may bridge this expired window.
                    Err(_) => peer.socket = None,
                }
            }
            if !advanced {
                break;
            }
        }
        // Resolve every tail while donors are still in the standby exchange.
        // Adopting a long prefix can evict entries that a shorter peer retained;
        // those entries can still repair an even farther-behind survivor.
        let mut tails = Vec::new();
        for index in 0..resumed.len() {
            let from = resumed[index].next;
            tails.push(self.catch_up(&mut resumed, session, from, transfer_end));
        }
        let mut following = 0;
        for (peer, tail) in resumed.into_iter().zip(tails) {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Migration cancelled".into());
            }
            let Some(mut socket) = peer.socket else {
                continue;
            };
            let tail = match tail {
                Ok(tail) => tail,
                Err(ahead) => {
                    let _ = send_message(
                        &mut socket,
                        session,
                        Message::ResumeRejected { ahead },
                        transfer_end,
                        self.cancel,
                    );
                    continue;
                }
            };
            // End the standby exchange before adopting either end. Application
            // sequences restart at zero, independently of the tail transfer.
            if send_message(
                &mut socket,
                session,
                Message::Authority {
                    slot: self.local_peer,
                    deadline: self.history.deadline,
                },
                transfer_end,
                self.cancel,
            )
            .is_err()
                || !matches!(
                    read_message(
                        &mut socket,
                        session,
                        Instant::now() + self.timeout,
                        self.cancel
                    ),
                    Ok(Message::ResumeVerdict { follow: true })
                )
            {
                continue;
            }
            // Retain a handle to shut down this socket if queuing its initial
            // application frames fails after admission. The ordinary transport
            // pump then reports Failed/Lost, after the caller's Promoted event.
            let Ok(shutdown) = socket.try_clone() else {
                continue;
            };
            let Ok(connection) =
                self.owner
                    .admit_resume(self.binding, socket, session, peer.slot, false)
            else {
                continue;
            };
            self.peers[usize::from(peer.slot)] = Some(connection);
            let sent = tail.into_iter().try_for_each(|commit| {
                self.owner
                    .send_reliable(connection, Message::CommandCommit(commit))
            });
            if sent
                .and_then(|()| {
                    self.owner.send_reliable(
                        connection,
                        Message::Authority {
                            slot: self.local_peer,
                            deadline: self.history.deadline,
                        },
                    )
                })
                .is_err()
            {
                let _ = shutdown.shutdown(std::net::Shutdown::Both);
            }
            self.departed[usize::from(peer.slot)] = false;
            following += 1;
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err("Migration cancelled".into());
        }
        if following == 0 && stalled() {
            return Ok(false);
        }
        self.publish(Gameplay::Ceiling {
            binding: self.binding,
            tick: self.history.deadline,
        })?;
        // Include absences in Promoted in the caller, including candidates
        // skipped because their bounded connect or standby exchange failed.
        for &(slot, _, _) in entries {
            if slot != self.local_peer && self.peers[usize::from(slot)].is_none() {
                self.departed[usize::from(slot)] = true;
            }
        }
        Ok(true)
    }
    fn catch_up(
        &self,
        peers: &mut [ResumePeer],
        session: [u8; 16],
        mut from: u64,
        end: Instant,
    ) -> Result<Vec<Commit>, bool> {
        if from > self.history.next {
            return Err(true);
        }
        let mut commits = Vec::new();
        loop {
            if let Ok(tail) = self.history.tail(from) {
                commits.extend(tail);
                return Ok(commits);
            }
            let mut advanced = false;
            for peer in peers.iter_mut() {
                if peer.next <= from || peer.next > self.history.next {
                    continue;
                }
                let Some(socket) = peer.socket.as_mut() else {
                    continue;
                };
                match fetch_tail(socket, session, from, peer.next, end, self.cancel) {
                    Ok(Some(tail)) => {
                        commits.extend(tail);
                        from = peer.next;
                        advanced = true;
                        break;
                    }
                    Ok(None) => (),
                    Err(_) => peer.socket = None,
                }
            }
            if !advanced {
                return Err(false);
            }
        }
    }
}

pub(super) fn rejected(ahead: bool) -> String {
    if ahead {
        "Cannot resume: missing successor commits exceed every survivor's retained history."
    } else {
        "Cannot resume: missing commits exceed the successor's retained history."
    }
    .into()
}

/// Handshake frames use sequence zero and are never admitted to the transport's
/// application decoder. Read one bounded frame without consuming its successor.
fn read_message(
    socket: &mut TcpStream,
    session: [u8; 16],
    end: Instant,
    cancel: &AtomicBool,
) -> Result<Message, String> {
    let mut header = [0; codec::HEADER];
    read_until(socket, &mut header, end, cancel).map_err(|e| e.to_string())?;
    let length = u32::from_le_bytes(
        header[8..12]
            .try_into()
            .map_err(|_| "Invalid frame header")?,
    ) as usize;
    if length > codec::MAX_FRAME - codec::HEADER {
        return Err("Standby frame exceeds maximum size".into());
    }
    let mut bytes = header.to_vec();
    bytes.resize(codec::HEADER + length, 0);
    read_until(socket, &mut bytes[codec::HEADER..], end, cancel).map_err(|e| e.to_string())?;
    let frame = codec::decode(&bytes).map_err(|e| e.to_string())?;
    if frame.session != session || frame.sequence != 0 {
        return Err("Invalid standby session or sequence".into());
    }
    Ok(frame.message)
}
fn send_message(
    socket: &mut TcpStream,
    session: [u8; 16],
    message: Message,
    end: Instant,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let bytes = codec::encode(&Frame {
        session,
        sequence: 0,
        message,
    })
    .map_err(|e| e.to_string())?;
    write_until(socket, &bytes, end, cancel).map_err(|e| e.to_string())
}
fn fetch_tail(
    socket: &mut TcpStream,
    session: [u8; 16],
    from: u64,
    next: u64,
    end: Instant,
    cancel: &AtomicBool,
) -> Result<Option<Vec<Commit>>, String> {
    // A peer cannot retain more than HISTORY entries. Avoid asking it for an
    // unbounded stream, but allow another donor to bridge this gap first.
    if next.saturating_sub(from) > HISTORY as u64 {
        return Ok(None);
    }
    send_message(socket, session, Message::ResumeTail { from }, end, cancel)?;
    let mut tail = Vec::new();
    for order in from..next {
        match read_message(socket, session, end, cancel)? {
            Message::CommandCommit(commit) if commit.order == order => tail.push(commit),
            Message::ResumeRejected { ahead: false } if tail.is_empty() => return Ok(None),
            _ => return Err("Invalid standby commit tail".into()),
        }
    }
    Ok(Some(tail))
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
        pulse::beat();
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
            &mut [0; arrivals::RESUME],
            start + Duration::from_millis(40),
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(start.elapsed() >= Duration::from_millis(40));
    }
    #[test]
    fn wire_robustness_standby_lengths_sessions_and_sequences_are_bounded() {
        for (length, session, sequence) in [
            (u32::MAX, [7; 16], 0),
            ((codec::MAX_FRAME - codec::HEADER + 1) as u32, [7; 16], 0),
            (5, [7; 16], 0), // Incomplete body, sender remains connected.
            (0, [8; 16], 0),
            (0, [7; 16], u64::MAX),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            server.set_nonblocking(true).unwrap();
            client
                .set_write_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut bytes = codec::encode(&Frame {
                session,
                sequence,
                message: Message::LobbyDenied,
            })
            .unwrap();
            bytes[8..12].copy_from_slice(&length.to_le_bytes());
            client.write_all(&bytes).unwrap();
            assert!(
                read_message(
                    &mut server,
                    [7; 16],
                    Instant::now() + Duration::from_millis(20),
                    &AtomicBool::new(false),
                )
                .is_err()
            );
        }
    }

    #[test]
    fn wire_robustness_unbounded_tail_claim_never_reads_a_peer_sized_history() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        server.set_nonblocking(true).unwrap();
        assert_eq!(
            fetch_tail(
                &mut server,
                [7; 16],
                0,
                u64::MAX,
                Instant::now() + Duration::from_secs(1),
                &AtomicBool::new(false),
            )
            .unwrap(),
            None
        );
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

    /// A raw survivor's side of the exchange after its Resume.
    fn follow_when_offered(socket: &TcpStream, session: [u8; 16]) -> thread::JoinHandle<()> {
        let mut socket = socket.try_clone().unwrap();
        socket.set_nonblocking(true).unwrap();
        thread::spawn(move || {
            let end = Instant::now() + Duration::from_secs(30);
            let cancel = AtomicBool::new(false);
            let offer = read_message(&mut socket, session, end, &cancel).unwrap();
            assert!(matches!(offer, Message::Authority { .. }));
            let verdict = Message::ResumeVerdict { follow: true };
            send_message(&mut socket, session, verdict, end, &cancel).unwrap();
        })
    }

    #[test]
    fn failed_resume_admission_does_not_abort_collecting_the_other_peer() {
        let (_host, clients) = super::super::tests::playing_peers(3);
        let (successor, local_peer) = &clients[0];
        let binding = successor.bind_world(1).unwrap();
        let owner = successor.gameplay_owner();
        let (entries, session) = {
            let mut state = owner.lock().unwrap();
            // Occupy only the owner slot, forcing admit_resume to fail after
            // the standby reply without corrupting either survivor's socket.
            state
                .adopt_peer(binding.attempt(), clients[1].1, false)
                .unwrap();
            (state.directory.clone(), state.session.unwrap())
        };
        let address = entries.iter().find(|e| e.0 == *local_peer).unwrap().2;
        let mut sockets = Vec::new();
        for (_, slot) in &clients[1..] {
            let mut socket = TcpStream::connect(address).unwrap();
            send_message(
                &mut socket,
                session,
                Message::Resume {
                    slot: *slot,
                    next_enqueued: 0,
                    deadline: 25,
                },
                Instant::now() + Duration::from_secs(1),
                &AtomicBool::new(false),
            )
            .unwrap();
            sockets.push(socket);
        }
        let survivors: Vec<_> = sockets
            .iter()
            .map(|socket| follow_when_offered(socket, session))
            .collect();
        let mut peers = [None; SLOTS];
        let mut departed = [false; SLOTS];
        let (gameplay, ingress) = ingress::channel(GAMEPLAY_CAPACITY);
        Coordinator {
            owner,
            binding,
            local_peer: *local_peer,
            peers: &mut peers,
            departed: &mut departed,
            history: &mut History::default(),
            cancel: &AtomicBool::new(false),
            timeout: Duration::from_secs(1),
            gameplay: &gameplay,
        }
        .collect(&entries, session, None)
        .unwrap();
        assert!(peers[usize::from(clients[1].1)].is_none());
        assert!(departed[usize::from(clients[1].1)]);
        assert!(peers[usize::from(clients[2].1)].is_some());
        assert!(!departed[usize::from(clients[2].1)]);
        assert!(matches!(ingress.try_recv(), Ok(Gameplay::Ceiling { .. })));
        for survivor in survivors {
            survivor.join().unwrap();
        }
    }

    #[test]
    fn silent_standby_connections_do_not_keep_survivors_from_resuming() {
        let (_host, clients) = super::super::tests::playing_peers(3);
        let (successor, local_peer) = &clients[0];
        let binding = successor.bind_world(1).unwrap();
        let owner = successor.gameplay_owner();
        let (entries, session) = {
            let state = owner.lock().unwrap();
            (state.directory.clone(), state.session.unwrap())
        };
        let address = entries.iter().find(|e| e.0 == *local_peer).unwrap().2;
        // Queued ahead of the survivors, and more of them than are held at once.
        let silent: Vec<_> = (0..100)
            .map(|_| TcpStream::connect(address).unwrap())
            .collect();
        let resume = |slot| {
            codec::encode(&Frame {
                session,
                sequence: 0,
                message: Message::Resume {
                    slot,
                    next_enqueued: 0,
                    deadline: 25,
                },
            })
            .unwrap()
        };
        // One survivor on a slow link: its Resume arrives in two pieces.
        let mut slow = TcpStream::connect(address).unwrap();
        let bytes = resume(clients[1].1);
        slow.write_all(&bytes[..10]).unwrap();
        let slow = thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            slow.write_all(&bytes[10..]).unwrap();
            follow_when_offered(&slow, session).join().unwrap();
            slow
        });
        // One claims that survivor's neighbour and stops inside a second frame.
        let mut stuck = TcpStream::connect(address).unwrap();
        stuck.write_all(&resume(clients[2].1)).unwrap();
        stuck.write_all(b"O").unwrap();
        let mut socket = TcpStream::connect(address).unwrap();
        socket.write_all(&resume(clients[2].1)).unwrap();
        let prompt = follow_when_offered(&socket, session);
        let mut peers = [None; SLOTS];
        let mut departed = [false; SLOTS];
        let (gameplay, _ingress) = ingress::channel(GAMEPLAY_CAPACITY);
        let start = Instant::now();
        Coordinator {
            owner,
            binding,
            local_peer: *local_peer,
            peers: &mut peers,
            departed: &mut departed,
            history: &mut History::default(),
            cancel: &AtomicBool::new(false),
            // Longer than the whole resume window, as a patient setting is.
            timeout: Duration::from_secs(20),
            gameplay: &gameplay,
        }
        .collect(&entries, session, None)
        .unwrap();
        for (_, slot) in &clients[1..] {
            assert!(peers[usize::from(*slot)].is_some(), "slot {slot} split off");
        }
        assert!(start.elapsed() < RESUME_WINDOW / 2);
        slow.join().unwrap();
        prompt.join().unwrap();
        drop(silent);
    }

    #[test]
    fn failed_initial_application_send_uses_the_normal_transport_loss_path() {
        let (_host, clients) = super::super::tests::playing_peers(2);
        let (successor, local_peer) = &clients[0];
        let lost_peer = clients[1].1;
        let binding = successor.bind_world(1).unwrap();
        // Hold the real worker outside its pump so this test can inspect the
        // exact loss event before the worker consumes it.
        let (entered, waiting) = mpsc::channel();
        let (release, paused) = mpsc::channel();
        successor
            .stage(move || {
                entered.send(()).unwrap();
                let _ = paused.recv_timeout(Duration::from_secs(60));
                Err("test finished".into())
            })
            .unwrap();
        waiting.recv_timeout(Duration::from_secs(60)).unwrap();
        let owner = successor.gameplay_owner();
        let (entries, session) = {
            let state = owner.lock().unwrap();
            (state.directory.clone(), state.session.unwrap())
        };
        let address = entries.iter().find(|e| e.0 == *local_peer).unwrap().2;
        let mut socket = TcpStream::connect(address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let cancel = AtomicBool::new(false);
        send_message(
            &mut socket,
            session,
            Message::Resume {
                slot: lost_peer,
                next_enqueued: 0,
                deadline: 25,
            },
            Instant::now() + Duration::from_secs(1),
            &cancel,
        )
        .unwrap();
        let survivor = follow_when_offered(&socket, session);
        let mut history = History::default();
        // Inject an unencodable retained commit to force send_reliable to
        // reject a frame after socket admission, rather than during standby.
        let mut request = network::commands::Request::player_removal(0, 0);
        request.payload.clear();
        history
            .retain(&Message::CommandCommit(Commit {
                order: 0,
                due: 35,
                request,
            }))
            .unwrap();
        let mut peers = [None; SLOTS];
        let mut departed = [false; SLOTS];
        let (gameplay, _ingress) = ingress::channel(GAMEPLAY_CAPACITY);
        Coordinator {
            owner,
            binding,
            local_peer: *local_peer,
            peers: &mut peers,
            departed: &mut departed,
            history: &mut history,
            cancel: &cancel,
            timeout: Duration::from_secs(1),
            gameplay: &gameplay,
        }
        .collect(&entries, session, None)
        .unwrap();
        survivor.join().unwrap();
        let connection = peers[usize::from(lost_peer)].unwrap();
        let events = owner.pump(binding.attempt(), Some(binding)).unwrap();
        assert!(events.iter().any(|event| matches!(event,
            Event::Failed { connection: Some(lost), .. } if *lost == connection
        )));
        // Already admitted ingress keeps its captured identity after loss.
        assert_eq!(
            owner.validate_connection(binding, connection, false),
            Ok(())
        );
        assert!(owner.lock().unwrap().peers[usize::from(lost_peer)].is_none());
        release.send(()).unwrap();
    }

    #[test]
    fn shorter_survivor_bridges_expired_windows_for_successor_and_trailing_peer() {
        let (host, mut clients) = super::super::tests::playing_peers(4);
        let (trailing, _) = clients.pop().unwrap();
        let (longest, longest_slot) = clients.pop().unwrap();
        let (bridge, bridge_slot) = clients.pop().unwrap();
        let (successor, successor_slot) = clients.pop().unwrap();
        let hb = host.bind_world(1).unwrap();
        let sb = successor.bind_world(2).unwrap();
        bridge.bind_world(3).unwrap();
        longest.bind_world(4).unwrap();
        trailing.bind_world(5).unwrap();
        for (slot, next) in [(bridge_slot, 200), (longest_slot, 300)] {
            let state = host.owner.lock().unwrap();
            let target = Connection {
                attempt: hb.attempt(),
                slot,
                identity: state.peers[usize::from(slot)].as_ref().unwrap().identity,
            };
            drop(state);
            for order in 0..next {
                host.send_gameplay(
                    hb,
                    Some(target),
                    Message::CommandCommit(Commit {
                        order,
                        due: 35,
                        request: network::commands::Request::player_removal(order, 0),
                    }),
                )
                .unwrap();
            }
        }
        let end = Instant::now() + Duration::from_secs(60);
        let mut prefixes = [Vec::new(), Vec::new(), Vec::new()];
        for ((client, next), prefix) in [(&bridge, 200), (&longest, 300), (&trailing, 0)]
            .into_iter()
            .zip(&mut prefixes)
        {
            while prefix.len() < next {
                if let Some(Gameplay::Frame(ingress)) = client.poll_gameplay()
                    && let Message::CommandCommit(commit) = ingress.message
                {
                    prefix.push(commit.order);
                }
                assert!(Instant::now() < end);
                thread::sleep(Duration::from_millis(1));
            }
        }
        drop(host);
        let mut adopted = Vec::new();
        loop {
            match successor.poll_gameplay() {
                Some(Gameplay::Adopted { commit, .. }) => adopted.push(commit.order),
                Some(Gameplay::Promoted { .. }) => break,
                _ => (),
            }
            assert!(
                Instant::now() < end,
                "successor did not adopt the longest prefix"
            );
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(adopted, (0..300).collect::<Vec<_>>());
        successor.set_authority(sb, successor_slot).unwrap();
        // The next authority commit must follow the adopted prefix on every
        // survivor, including the bridging peer which needs another 100 entries.
        successor
            .send_gameplay(
                sb,
                None,
                Message::CommandCommit(Commit {
                    order: 300,
                    due: 40,
                    request: network::commands::Request::player_removal(300, 0),
                }),
            )
            .unwrap();
        for (client, mut commits) in [&bridge, &longest, &trailing].into_iter().zip(prefixes) {
            let mut authority = false;
            while commits.len() < 301 {
                match client.poll_gameplay() {
                    Some(Gameplay::Frame(ingress)) => {
                        if let Message::CommandCommit(commit) = ingress.message {
                            commits.push(commit.order);
                        }
                    }
                    Some(Gameplay::Authority { slot, .. }) => {
                        assert_eq!(slot, successor_slot);
                        authority = true;
                    }
                    _ => (),
                }
                assert!(
                    Instant::now() < end,
                    "survivor did not receive the merged tail"
                );
                thread::sleep(Duration::from_millis(1));
            }
            assert!(authority);
            assert_eq!(commits, (0..301).collect::<Vec<_>>());
        }
    }
}

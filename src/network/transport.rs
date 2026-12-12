//! Private direct-IP TCP between OpenMT peers, not retail DirectPlay or discovery.
//! Host/Connect/enumerate references: 0x4e13c0, 0x4e2240, 0x4e1e70.
//! #33 wires this owner API into the lobby. Call `Owner::pump` explicitly there
//! and later from the 5 Hz callback (0x450410); this module starts no thread.
//!
//! At most five peer streams plus one read-only probe (including unfinished handshakes) and five accepts per
//! pump. Each link has the framing limits in `stream`; handshakes expire after
//! ten seconds when pumped. Initially slot zero is the host; slots 1 through 5 are assigned.
//! Playing resume admission preserves peer slots, including a nonzero authority.
//! Hello/Welcome are admission frames, outside the application sequence. A
//! successful TCP connect alone is never a `Connection`. No authentication or
//! encryption is provided: use only on a trusted private network.
use super::{
    Attempt, Connection, Frame, Message, Owner, Phase, SLOTS, SessionBinding, State, codec,
    stream::Stream,
};
use std::{
    collections::VecDeque,
    io,
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

/// Reliable encoded bytes behind the 16-frame write window, per link. At
/// 6 players * 20 frames/s * 128 bytes/frame this retains over 72 minutes.
/// Producers never wait for a dead socket; exhausting this generous allowance
/// retires only that link on the next pump.
pub const MAX_PENDING_BYTES: usize = 64 * 1024 * 1024;

pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// An admitted link whose other end has not answered for this long has failed.
/// The retail game leaves dead players to DirectPlay (it sets no keep-alive of
/// its own), which was seen to drop a dead host after about a minute.
///
/// Only the answer counts: it shows that the peer both hears and is heard. The
/// answers come from the transport, not the game, so a paused, minimized or
/// waiting game keeps its place. A peer that stops reading on purpose (building
/// its world, taking over as host) answers unasked from `flush`.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(60);
/// How long an admitted peer can go unanswered before the UI shows a "waiting
/// for the other player" banner. Shorter than `SILENCE_LIMIT` so a frozen peer
/// does not look like a silent hang for a full minute, and long enough to stay
/// quiet during normal keepalive jitter.
pub const SILENCE_NOTICE_DELAY: Duration = Duration::from_secs(5);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(1);
/// The most one receive pass adds to a link's silence. Time in which this
/// process was not listening (stalled, suspended or not reading) says nothing
/// about the other end.
const SILENCE_STEP: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Protocol(super::Error),
    Io(io::ErrorKind),
    Closed,
    Truncated,
    QueueFull,
    Handshake,
    Timeout,
    Unavailable,
}
impl From<super::Error> for Error {
    fn from(error: super::Error) -> Self {
        Self::Protocol(error)
    }
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "multiplayer TCP: {self:?}")
    }
}
impl std::error::Error for Error {}

/// Returned in receive order, with all admitted messages before link failure
/// (0x4e2740). A later consumer must still revalidate its world/attempt binding.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Connected {
        connection: Connection,
        local_slot: u8,
    },
    Message {
        connection: Connection,
        message: Box<Message>,
    },
    Failed {
        connection: Option<Connection>,
        error: Error,
    },
}

#[derive(Clone, Copy)]
enum Admission {
    Hello,
    WelcomePending,
    ProbePending,
    HelloPending,
    Welcome,
    Connected(Connection),
}
struct Link {
    stream: Stream,
    admission: Admission,
    deadline: Instant,
    next_out: u64,
    /// Time spent listening since the other end last answered.
    silence: Duration,
    /// When this link was last read.
    listened: Instant,
    /// When the last keepalive was queued.
    kept_alive: Instant,
    /// A received ping waiting until the current buffered ingress drains.
    pong_pending: bool,
    /// A construction-time flush failure, reported after ingress on the next pump.
    write_failure: Option<Error>,
    /// Reliable application frames waiting behind the bounded write window.
    pending: VecDeque<Vec<u8>>,
    pending_bytes: usize,
}
impl Link {
    fn new(socket: TcpStream, admission: Admission) -> Result<Self, Error> {
        let now = Instant::now();
        Ok(Self {
            stream: Stream::new(socket)?,
            admission,
            deadline: now + HANDSHAKE_TIMEOUT,
            silence: Duration::ZERO,
            listened: now,
            kept_alive: now,
            pong_pending: false,
            next_out: 0,
            write_failure: None,
            pending: VecDeque::new(),
            pending_bytes: 0,
        })
    }
    fn flush(&mut self) -> Result<(), Error> {
        let mut calls = 0;
        loop {
            while let Some(bytes) = self.pending.front() {
                if !self.stream.can_enqueue(bytes.len()) {
                    break;
                }
                let bytes = self.pending.pop_front().unwrap();
                self.pending_bytes -= bytes.len();
                self.stream.enqueue(bytes)?;
            }
            self.stream.flush_with_budget(&mut calls)?;
            // Refill a drained window within the same write-call budget. The
            // worker produces up to 32 frames per pass; draining only the first
            // 16 would accumulate a backlog even on a healthy writable socket.
            if !self.stream.drained()
                || self.pending.is_empty()
                || calls == super::stream::MAX_IO_CALLS
            {
                return Ok(());
            }
        }
    }
    /// Account for one receive pass at `now`; true once the other end has
    /// been silent too long.
    fn silent(&mut self, now: Instant, limit: Duration) -> bool {
        let step = now.saturating_duration_since(self.listened);
        self.listened = now;
        self.silence += step.min(SILENCE_STEP);
        self.silence >= limit
    }
    /// Queue a keepalive behind everything already ordered for this link.
    fn keepalive(
        &mut self,
        session: [u8; 16],
        message: Message,
        now: Instant,
    ) -> Result<(), Error> {
        self.kept_alive = now;
        self.queue(session, message, true)
    }
    fn keepalive_due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.kept_alive) >= KEEPALIVE_INTERVAL
    }
    fn queue(&mut self, session: [u8; 16], message: Message, reliable: bool) -> Result<(), Error> {
        // Once a terminal write failure is captured, further broadcasts must
        // not grow this link while the worker waits for the next receive pass.
        if self.write_failure.is_some() {
            return Ok(());
        }
        let next = self
            .next_out
            .checked_add(1)
            .ok_or(super::Error::Exhausted)?;
        let bytes = codec::encode(&Frame {
            session,
            sequence: self.next_out,
            message,
        })?;
        if !self.pending.is_empty() || !self.stream.can_enqueue(bytes.len()) {
            if !reliable {
                return Err(Error::QueueFull);
            }
            if bytes.len() > MAX_PENDING_BYTES - self.pending_bytes {
                self.write_failure = Some(Error::QueueFull);
                return Ok(());
            }
            self.pending_bytes += bytes.len();
            self.pending.push_back(bytes);
        } else {
            self.stream.enqueue(bytes)?;
        }
        self.next_out = next;
        Ok(())
    }
    fn connection(&self) -> Option<Connection> {
        match self.admission {
            Admission::Connected(connection) => Some(connection),
            _ => None,
        }
    }
}

pub(super) struct Transport {
    attempt: Attempt,
    listener: Option<TcpListener>,
    standby: Option<TcpListener>,
    advertisement: Option<super::lobby::Snapshot>,
    links: [Option<Link>; SLOTS],
    pub(in crate::network) silence_limit: Duration,
    silence_notice_delay: Duration,
}
impl Transport {
    fn accept(&mut self, state: &State, events: &mut Vec<Event>) {
        if state.phase != Phase::Lobby {
            return;
        }
        let Some(listener) = &self.listener else {
            return;
        };
        for _ in 1..SLOTS {
            let Some(slot) = (1..SLOTS)
                .chain(std::iter::once(0))
                .find(|&slot| self.links[slot].is_none() && state.peers[slot].is_none())
            else {
                break;
            };
            match listener.accept() {
                Ok((socket, _)) => match Link::new(socket, Admission::Hello) {
                    Ok(link) => self.links[slot] = Some(link),
                    Err(error) => events.push(Event::Failed {
                        connection: None,
                        error,
                    }),
                },
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    events.push(Event::Failed {
                        connection: None,
                        error: error.into(),
                    });
                    break;
                }
            }
        }
    }
    fn pump(
        &mut self,
        state: &mut State,
        binding: Option<SessionBinding>,
        now: Instant,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        self.accept(state, &mut events);
        for slot in 0..SLOTS {
            let Some(mut link) = self.links[slot].take() else {
                continue;
            };
            if link.connection().is_none() && now >= link.deadline {
                events.push(Event::Failed {
                    connection: None,
                    error: Error::Timeout,
                });
                continue;
            }
            let batch = link.stream.read();
            let mut failure = link.write_failure.take().or_else(|| {
                if matches!(link.admission, Admission::WelcomePending) {
                    state.phase(Phase::Lobby).err().map(Error::from)
                } else {
                    None
                }
            });
            let mut pinged = false;
            let input_saturated = batch.frames.len() == super::stream::MAX_INPUT_FRAMES;
            for bytes in batch.frames {
                match self.receive(state, &mut link, slot as u8, binding, &bytes, &mut events) {
                    Ok(ping) => pinged |= ping,
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            link.pong_pending |= pinged;
            // Received complete frames are admitted before EOF/read/write errors.
            failure = failure.or(batch.terminal);
            if failure.is_none()
                && link.connection().is_some()
                && let Some(session) = state.session
            {
                // Count the silence only after this pass has read any answer.
                if link.silent(now, self.silence_limit) {
                    // Tell a silent client it was dropped before closing the
                    // socket, so it does not promote itself if it wakes or is
                    // still running. Only the authority sends this.
                    if state.peers[slot]
                        .as_ref()
                        .is_some_and(|peer| !peer.authority)
                    {
                        let _ = link.queue(session, Message::Dropped, true);
                        let _ = link.flush();
                    }
                    failure = Some(Error::Timeout);
                } else if !input_saturated {
                    // Wait until buffered ingress drains before writing
                    // keepalives, so a write into an already-closed peer cannot
                    // trigger a TCP RST that discards a trailing Dropped frame.
                    if std::mem::take(&mut link.pong_pending) {
                        failure = link.queue(session, Message::Pong, true).err();
                    }
                    if failure.is_none() && link.keepalive_due(now) {
                        failure = link.keepalive(session, Message::Ping, now).err();
                    }
                }
            }
            if failure.is_none() {
                failure = link.flush().err();
            }
            if failure.is_none()
                && matches!(link.admission, Admission::ProbePending)
                && link.stream.drained()
            {
                continue; // Metadata-only connection never adopts or occupies a human row.
            }
            if failure.is_none()
                && matches!(link.admission, Admission::HelloPending)
                && link.stream.drained()
            {
                link.admission = Admission::Welcome;
            }
            if failure.is_none()
                && matches!(link.admission, Admission::WelcomePending)
                && link.stream.drained()
            {
                match state.adopt(self.attempt, slot as u8, false) {
                    Ok(connection) => {
                        link.admission = Admission::Connected(connection);
                        events.push(Event::Connected {
                            connection,
                            local_slot: 0,
                        });
                    }
                    Err(error) => failure = Some(error.into()),
                }
            }
            if let Some(error) = failure {
                let connection = link.connection();
                if connection.is_some()
                    && let Some(peer) = state.peers[slot].take()
                {
                    state.departed[slot] = Some(super::Departed {
                        identity: peer.identity,
                        authority: peer.authority,
                    });
                }
                events.push(Event::Failed { connection, error });
                // Dropping only this captured link cannot close a later attempt.
            } else {
                self.links[slot] = Some(link);
            }
        }
        events
    }
    fn receive(
        &self,
        state: &mut State,
        link: &mut Link,
        slot: u8,
        binding: Option<SessionBinding>,
        bytes: &[u8],
        events: &mut Vec<Event>,
    ) -> Result<bool, Error> {
        match link.admission {
            Admission::Hello => {
                state.phase(Phase::Lobby)?;
                let hello = codec::decode(bytes)?;
                if hello.message == Message::Probe {
                    let snapshot = self.advertisement.clone().ok_or(Error::Unavailable)?;
                    link.stream.enqueue(codec::encode(&Frame {
                        session: state.session.ok_or(super::Error::Session)?,
                        sequence: 0,
                        message: Message::Lobby(snapshot),
                    })?)?;
                    link.admission = Admission::ProbePending;
                    return Ok(false);
                }
                if slot == 0 || hello.message != Message::Hello {
                    return Err(Error::Handshake);
                }
                link.stream.enqueue(codec::encode(&Frame {
                    session: state.session.ok_or(super::Error::Session)?,
                    sequence: 0,
                    message: Message::Welcome { slot },
                })?)?;
                link.admission = Admission::WelcomePending;
            }
            Admission::Welcome => {
                let welcome = codec::decode(bytes)?;
                let Message::Welcome { slot: local_slot } = welcome.message else {
                    return Err(Error::Handshake);
                };
                // The host's session and assignment are authoritative. The client
                // never supplies either a local slot or an authority flag.
                state.opened(self.attempt, welcome.session)?;
                let connection = state.adopt(self.attempt, 0, true)?;
                link.admission = Admission::Connected(connection);
                events.push(Event::Connected {
                    connection,
                    local_slot,
                });
            }
            Admission::Connected(connection) => match state.receive(connection, binding, bytes)? {
                Message::Ping => return Ok(true),
                Message::Pong => link.silence = Duration::ZERO,
                message => events.push(Event::Message {
                    connection,
                    message: Box::new(message),
                }),
            },
            Admission::WelcomePending | Admission::HelloPending | Admission::ProbePending => {
                return Err(Error::Handshake);
            }
        }
        Ok(false)
    }
    fn send(
        &mut self,
        connection: Connection,
        session: [u8; 16],
        message: Message,
        reliable: bool,
    ) -> Result<(), Error> {
        if matches!(
            message,
            Message::Hello | Message::Probe | Message::Welcome { .. } | Message::Resume { .. }
        ) {
            return Err(Error::Handshake);
        }
        let link = self
            .links
            .get_mut(usize::from(connection.slot))
            .and_then(Option::as_mut)
            .ok_or(super::Error::Peer)?;
        if link.connection() != Some(connection) {
            return Err(super::Error::Peer.into());
        }
        link.queue(session, message, reliable)
    }
}

impl Owner {
    /// Bind and enter the host lobby only after the non-blocking listener exists.
    /// A nonzero session identity is supplied by the trusted local coordinator.
    /// Port zero is supported; return the actual address for direct-IP joining.
    pub fn listen(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        session: [u8; 16],
    ) -> Result<SocketAddr, Error> {
        {
            let state = self.lock()?;
            state.attempt(attempt)?;
            state.phase(Phase::Opening)?;
            if state.transport.is_some() {
                return Err(super::Error::Phase.into());
            }
            if session == [0; 16] {
                return Err(super::Error::Session.into());
            }
        }
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        if state.transport.is_some() {
            return Err(super::Error::Phase.into());
        }
        state.opened(attempt, session)?;
        state.transport = Some(Transport {
            attempt,
            listener: Some(listener),
            standby: None,
            advertisement: None,
            links: std::array::from_fn(|_| None),
            silence_limit: SILENCE_LIMIT,
            silence_notice_delay: SILENCE_NOTICE_DELAY,
        });
        Ok(address)
    }
    /// std::net has no non-blocking connect constructor. Only this setup call
    /// waits, bounded by `timeout`; all subsequent I/O is non-blocking. No DNS is
    /// performed. Successful return means TCP setup, not handshake admission.
    pub fn connect(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        timeout: Duration,
    ) -> Result<(), Error> {
        {
            let state = self.lock()?;
            state.attempt(attempt)?;
            state.phase(Phase::Opening)?;
            if state.transport.is_some() {
                return Err(super::Error::Phase.into());
            }
        }
        #[cfg(test)]
        let socket = if self
            .small_socket_buffers
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let socket = socket2::Socket::new(
                socket2::Domain::for_address(address),
                socket2::Type::STREAM,
                Some(socket2::Protocol::TCP),
            )?;
            socket.set_send_buffer_size(8192)?;
            socket.set_recv_buffer_size(8192)?;
            socket.connect_timeout(&address.into(), timeout)?;
            TcpStream::from(socket)
        } else {
            TcpStream::connect_timeout(&address, timeout)?
        };
        #[cfg(not(test))]
        let socket = TcpStream::connect_timeout(&address, timeout)?;
        let mut link = Link::new(socket, Admission::HelloPending)?;
        link.stream.enqueue(codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::Hello,
        })?)?;
        self.install_client(attempt, link)
    }
    fn install_client(&self, attempt: Attempt, link: Link) -> Result<(), Error> {
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        state.phase(Phase::Opening)?;
        if state.transport.is_some() {
            return Err(super::Error::Phase.into());
        }
        let mut links = std::array::from_fn(|_| None);
        links[0] = Some(link);
        state.transport = Some(Transport {
            attempt,
            listener: None,
            standby: None,
            advertisement: None,
            links,
            silence_limit: SILENCE_LIMIT,
            silence_notice_delay: SILENCE_NOTICE_DELAY,
        });
        Ok(())
    }
    /// Bind once after the client has admitted Start, before reporting readiness.
    pub(crate) fn standby(&self, connection: Connection) -> Result<SocketAddr, Error> {
        let mut state = self.lock()?;
        state.attempt(connection.attempt)?;
        state.phase(Phase::Lobby)?;
        let transport = state.transport.as_mut().ok_or(Error::Unavailable)?;
        let link = transport.links[usize::from(connection.slot)]
            .as_ref()
            .ok_or(super::Error::Peer)?;
        if link.connection() != Some(connection) {
            return Err(super::Error::Peer.into());
        }
        if let Some(listener) = &transport.standby {
            return Ok(listener.local_addr()?);
        }
        let mut address = link.stream.local_addr()?;
        address.set_port(0);
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        transport.standby = Some(listener);
        Ok(address)
    }
    /// The accepted socket supplies the IP; clients may report only their port.
    pub(crate) fn standby_address(
        &self,
        connection: Connection,
        port: u16,
    ) -> Result<SocketAddr, Error> {
        let state = self.lock()?;
        state.attempt(connection.attempt)?;
        let transport = state.transport.as_ref().ok_or(Error::Unavailable)?;
        let link = transport.links[usize::from(connection.slot)]
            .as_ref()
            .ok_or(super::Error::Peer)?;
        if link.connection() != Some(connection) || port == 0 {
            return Err(super::Error::Peer.into());
        }
        let mut address = link.stream.peer_addr()?;
        address.set_port(port);
        Ok(address)
    }
    pub(crate) fn store_directory(
        &self,
        attempt: Attempt,
        entries: Vec<super::directory::Entry>,
    ) -> Result<(), Error> {
        super::directory::validate(&entries)?;
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        state.phase(Phase::Lobby)?;
        state.directory = entries;
        Ok(())
    }
    /// Accept a standby socket without admitting a peer. The migration coordinator
    /// must read its bounded resume handshake before calling `admit_resume`.
    /// Normal pumping never accepts standby sockets or changes authority.
    pub fn accept_standby(&self, binding: SessionBinding) -> Result<Option<TcpStream>, Error> {
        let state = self.lock()?;
        state.binding(binding)?;
        let listener = state
            .transport
            .as_ref()
            .and_then(|t| t.standby.as_ref())
            .ok_or(Error::Unavailable)?;
        match listener.accept() {
            Ok((socket, _)) => {
                socket.set_nonblocking(true)?;
                Ok(Some(socket))
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }
    /// Adopt a handshaken resume socket at the remote peer's own slot. On the
    /// successor `authority` is false; on a survivor it is true and `slot` names
    /// the successor, which need not be zero. Session/world/slot checks happen
    /// before replacing any state. Both application sequences restart at zero.
    /// Trusted private network only, as with the initial Hello/Welcome admission.
    pub fn admit_resume(
        &self,
        binding: SessionBinding,
        socket: TcpStream,
        session: [u8; 16],
        slot: u8,
        authority: bool,
    ) -> Result<Connection, Error> {
        let mut link = Link::new(socket, Admission::Hello)?;
        let mut state = self.lock()?;
        state.binding(binding)?;
        let transport = state.transport.as_ref().ok_or(Error::Unavailable)?;
        if transport
            .links
            .get(usize::from(slot))
            .is_none_or(Option::is_some)
        {
            return Err(super::Error::Peer.into());
        }
        let connection = state.adopt_resume(binding, session, slot, authority)?;
        link.admission = Admission::Connected(connection);
        state.transport.as_mut().ok_or(Error::Unavailable)?.links[usize::from(slot)] = Some(link);
        Ok(connection)
    }
    /// The process owner is the sole pumper. Its lock serializes lifecycle,
    /// adoption and bounded I/O; no callbacks run while it is held. Return values
    /// do not mutate a world. Old completions, sends, pumps and retirement are
    /// rejected before touching the replacement attempt's sockets or peers.
    pub fn pump(
        &self,
        attempt: Attempt,
        binding: Option<SessionBinding>,
    ) -> Result<Vec<Event>, Error> {
        self.pump_at(attempt, binding, Instant::now())
    }
    fn pump_at(
        &self,
        attempt: Attempt,
        binding: Option<SessionBinding>,
        now: Instant,
    ) -> Result<Vec<Event>, Error> {
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        let mut transport = state.transport.take().ok_or(Error::Unavailable)?;
        let events = transport.pump(&mut state, binding, now);
        state.transport = Some(transport);
        Ok(events)
    }
    /// Flush already ordered startup output without reading gameplay ingress
    /// while the actual world is still being constructed. In particular the
    /// final StartCommit must leave the host before clients can bind a world.
    pub(crate) fn flush(&self, attempt: Attempt) -> Result<(), Error> {
        self.flush_at(attempt, Instant::now())
    }
    fn flush_at(&self, attempt: Attempt, now: Instant) -> Result<(), Error> {
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        let session = state.session;
        let transport = state.transport.as_mut().ok_or(Error::Unavailable)?;
        for link in transport.links.iter_mut().flatten() {
            // This process is not reading, so it cannot answer pings: tell the
            // other end it is still here.
            if link.connection().is_some()
                && link.keepalive_due(now)
                && let Some(session) = session
                && let Err(error) = link.keepalive(session, Message::Pong, now)
            {
                link.write_failure.get_or_insert(error);
            }
            // Do not end the session, or block other peers' StartCommit, for
            // one failed write. Pump reports this link's loss after its unread
            // frames once the constructed world has a binding.
            if let Err(error) = link.flush() {
                link.write_failure.get_or_insert(error);
            }
        }
        Ok(())
    }
    /// Reject an application-level protocol violation on this captured link.
    /// Pump reports its loss after already received frames, as for write errors.
    pub(crate) fn reject(&self, connection: Connection) -> Result<(), Error> {
        let mut state = self.lock()?;
        state.attempt(connection.attempt)?;
        if let Some(link) = state
            .transport
            .as_mut()
            .and_then(|transport| transport.links.get_mut(usize::from(connection.slot)))
            .and_then(Option::as_mut)
            .filter(|link| link.connection() == Some(connection))
        {
            link.write_failure
                .get_or_insert(Error::Protocol(super::Error::Content));
        }
        Ok(())
    }
    /// Read-only probe metadata, updated only by the host coordinator.
    pub fn advertise(
        &self,
        attempt: Attempt,
        snapshot: super::lobby::Snapshot,
    ) -> Result<(), Error> {
        snapshot.validate()?;
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        state.phase(Phase::Lobby)?;
        let transport = state.transport.as_mut().ok_or(Error::Unavailable)?;
        if transport.listener.is_none() {
            return Err(Error::Unavailable);
        }
        transport.advertisement = Some(snapshot);
        Ok(())
    }
    /// Connected peer slot that has gone unanswered for at least
    /// `silence_notice_delay`, picking the longest-silent peer if several are
    /// quiet.
    pub(crate) fn waiting_peer(&self, attempt: Attempt) -> Option<u8> {
        let state = self.lock().ok()?;
        state.attempt(attempt).ok()?;
        let transport = state.transport.as_ref()?;
        transport
            .links
            .iter()
            .enumerate()
            .filter_map(|(slot, link)| {
                let link = link.as_ref()?;
                link.connection()?;
                (link.silence >= transport.silence_notice_delay)
                    .then_some((slot as u8, link.silence))
            })
            .max_by_key(|&(_, silence)| silence)
            .map(|(slot, _)| slot)
    }
    /// Queue one application frame for an admitted link. A full queue is an
    /// error; retry only after pumping. No sequence is consumed on rejection.
    pub fn send(&self, connection: Connection, message: Message) -> Result<(), Error> {
        self.send_application(connection, message, false)
    }
    /// Retain a reliable frame until the write window drains. Accepted frames
    /// consume their sequence immediately and cannot be overtaken by later sends.
    /// This is pending TCP output, not retransmission; link retirement drops it.
    /// Exhausting MAX_PENDING_BYTES captures a link failure for the next pump,
    /// as a failed socket write does; subsequent sends cannot grow that link.
    pub(crate) fn send_reliable(
        &self,
        connection: Connection,
        message: Message,
    ) -> Result<(), Error> {
        self.send_application(connection, message, true)
    }
    fn send_application(
        &self,
        connection: Connection,
        message: Message,
        reliable: bool,
    ) -> Result<(), Error> {
        let mut state = self.lock()?;
        state.attempt(connection.attempt)?;
        let session = state.session.ok_or(super::Error::Session)?;
        state
            .transport
            .as_mut()
            .ok_or(Error::Unavailable)?
            .send(connection, session, message, reliable)
    }
}

/// Read-only probe with bounded framing and an overall response deadline.
/// Connection setup blocks, so callers must run this on a worker.
pub fn probe(
    address: SocketAddr,
    timeout: Duration,
) -> Result<([u8; 16], super::lobby::Snapshot), Error> {
    let socket = TcpStream::connect_timeout(&address, timeout)?;
    let mut stream = Stream::new(socket)?;
    stream.enqueue(codec::encode(&Frame {
        session: [0; 16],
        sequence: 0,
        message: Message::Probe,
    })?)?;
    let deadline = Instant::now() + timeout;
    loop {
        stream.flush()?;
        let batch = stream.read();
        if let Some(bytes) = batch.frames.first() {
            let frame = codec::decode(bytes)?;
            if frame.sequence != 0 {
                return Err(super::Error::Sequence.into());
            }
            let Message::Lobby(snapshot) = frame.message else {
                return Err(Error::Handshake);
            };
            return Ok((frame.session, snapshot));
        }
        if let Some(error) = batch.terminal {
            return Err(error);
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
impl Owner {
    /// Observe arrival without draining a promotion-gated worker's input.
    pub(crate) fn has_unread_message(&self, slot: u8, message: &Message) -> bool {
        self.lock().unwrap().transport.as_ref().unwrap().links[usize::from(slot)]
            .as_ref()
            .unwrap()
            .stream
            .has_unread_message(message)
    }
    /// Shorten the silence limit so a live test need not wait a minute.
    pub(crate) fn silence_limit(&self, limit: Duration) {
        self.lock()
            .unwrap()
            .transport
            .as_mut()
            .unwrap()
            .silence_limit = limit;
    }
    /// Shorten the waiting-notice delay so a live test need not wait five seconds.
    pub(crate) fn silence_notice_delay(&self, delay: Duration) {
        self.lock()
            .unwrap()
            .transport
            .as_mut()
            .unwrap()
            .silence_notice_delay = delay;
    }
    /// How long the link in `slot` has been listened to without an answer.
    pub(crate) fn silence(&self, slot: u8) -> Duration {
        self.lock().unwrap().transport.as_ref().unwrap().links[usize::from(slot)]
            .as_ref()
            .unwrap()
            .silence
    }
    pub(crate) fn small_socket_buffers(&self) {
        let mut state = self.lock().unwrap();
        for link in state.transport.as_mut().unwrap().links.iter_mut().flatten() {
            link.stream.small_socket_buffers();
        }
    }
}

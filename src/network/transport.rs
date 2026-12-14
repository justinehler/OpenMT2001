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
    Attempt, Connection, Frame, MAX_SPECTATORS, Message, Owner, Phase, SLOTS, SessionBinding,
    State, codec, is_spectator_slot, snapshot_transfer::RejectReason, stream::Stream,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{VecDeque, hash_map::RandomState},
    hash::{BuildHasher, Hasher},
    io,
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Compute the salted password authentication digest `SHA-256(nonce || password)`.
/// Plaintext passwords never travel over the wire.
pub fn auth_digest(nonce: [u8; 16], password: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(nonce);
    hasher.update(password);
    hasher.finalize().into()
}

fn constant_time_eq<const N: usize>(a: &[u8; N], b: &[u8; N]) -> bool {
    let mut diff = 0u8;
    for i in 0..N {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn generate_auth_nonce() -> [u8; 16] {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let wall = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut hasher = Sha256::new();
    hasher.update(b"openmt2001-auth-nonce-v1");
    hasher.update(seq.to_le_bytes());
    hasher.update(wall.to_le_bytes());
    for _ in 0..2 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(seq);
        hasher.update(h.finish().to_le_bytes());
    }
    let digest = hasher.finalize();
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&digest[..16]);
    if nonce == [0; 16] {
        nonce[0] = 1;
    }
    nonce
}

fn normalize_password(password: Option<Vec<u8>>) -> Option<Vec<u8>> {
    password.filter(|p| !p.is_empty())
}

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
/// Maximum concurrent unauthenticated mid-game or overflow handshakes held.
const MAX_PENDING_HANDSHAKES: usize = 8;
/// How long an accepted lobby socket may hold its seat without claiming a
/// lobby row (handshake, `Welcome` and the first `Join` together). A client
/// joins within moments of connecting, so this only ever ends a socket that is
/// holding a seat for nothing.
pub const JOIN_DEADLINE: Duration = Duration::from_secs(10);
/// The most seats and handshake slots one remote address may hold before it
/// has claimed a lobby row, so a single address cannot starve the lobby.
const MAX_UNCLAIMED_PER_IP: usize = 3;
/// The most keepalive `Ping`s a link counts as waiting for an answer. Each
/// answering `Pong` consumes one; a `Pong` with none waiting proves nothing.
const MAX_PING_CREDIT: u8 = 4;
/// Reconnect attempts that fail (wrong token or name, or a seat that cannot be
/// taken) from one address for one seat within `RECONNECT_FAILURE_WINDOW`
/// before that address is turned away without its token being looked at.
const RECONNECT_FAILURE_LIMIT: u8 = 6;
const RECONNECT_FAILURE_WINDOW: Duration = Duration::from_secs(60);
/// Failure records kept at once; the oldest is forgotten first.
const MAX_RECONNECT_RECORDS: usize = 64;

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
    Rejected(RejectReason),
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
enum AuthKind {
    Player,
    Spectator {
        release: crate::executable::release::Release,
    },
}

#[derive(Clone, Copy)]
enum Admission {
    Hello,
    WelcomePending,
    ProbePending,
    HelloPending,
    Welcome,
    /// Host flushing an `AuthChallenge` to a password-gated peer.
    AuthChallengePending {
        nonce: [u8; 16],
        kind: AuthKind,
    },
    /// Host awaiting `AuthResponse` matching `nonce` before admitting `kind`.
    AuthWait {
        nonce: [u8; 16],
        kind: AuthKind,
    },
    /// Client flushing `AuthResponse` back to a password-protected host.
    AuthResponsePending {
        spectator: bool,
    },
    /// Player client awaiting `Welcome` or `ReconnectRejected` after auth.
    WelcomeAfterAuth,
    /// Spectator client awaiting `SpectatorWelcome` or `ReconnectRejected` after auth.
    SpectatorWelcomeAfterAuth,
    /// Mid-game or overflow incoming socket awaiting its first handshake frame.
    Incoming,
    /// Sending `Welcome` to a reconnecting player before adopting at `slot`.
    ReconnectWelcomePending {
        slot: u8,
    },
    /// Sending `SpectatorWelcome` before adopting at `slot` (`SLOTS..TOTAL_PEERS`).
    SpectatorWelcomePending {
        slot: u8,
    },
    /// Sending `ReconnectRejected` before closing the link cleanly.
    RejectPending,
    /// Reconnecting client flushing its `ReconnectRequest`.
    ReconnectPending {
        expected_slot: u8,
    },
    /// Reconnecting client awaiting `Welcome` or `ReconnectRejected`.
    ReconnectWelcome {
        expected_slot: u8,
    },
    /// Spectator client flushing its `SpectatorHello`.
    SpectatorHelloPending,
    /// Spectator client awaiting `SpectatorWelcome` or `ReconnectRejected`.
    SpectatorWelcome,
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
    /// Keepalive `Ping`s sent that no counted `Pong` has answered yet.
    pings: u8,
    /// The remote address, for per-address limits.
    ip: Option<IpAddr>,
    /// Whether the host has given this link a lobby row (or it needs none).
    /// An accepted lobby socket starts unclaimed and is ended at its deadline
    /// if it never claims one.
    claimed: bool,
    /// A construction-time flush failure, reported after ingress on the next pump.
    write_failure: Option<Error>,
    /// Reliable application frames waiting behind the bounded write window.
    pending: VecDeque<Vec<u8>>,
    pending_bytes: usize,
    /// Complete frames read in the same TCP burst behind a StartCommit or final
    /// SnapshotChunk before the local world binding is attached.
    deferred_rx: VecDeque<Vec<u8>>,
    deferred_terminal: Option<Error>,
}
impl Link {
    fn new(socket: TcpStream, admission: Admission) -> Result<Self, Error> {
        let now = Instant::now();
        let socket_ip = socket.peer_addr().ok().map(|a| a.ip().to_canonical());
        Ok(Self {
            stream: Stream::new(socket)?,
            admission,
            deadline: now + HANDSHAKE_TIMEOUT,
            silence: Duration::ZERO,
            listened: now,
            kept_alive: now,
            pong_pending: false,
            pings: 0,
            ip: socket_ip,
            claimed: true,
            next_out: 0,
            write_failure: None,
            pending: VecDeque::new(),
            pending_bytes: 0,
            deferred_rx: VecDeque::new(),
            deferred_terminal: None,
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
        let ping = message == Message::Ping;
        self.queue(session, message, true)?;
        if ping {
            self.pings = (self.pings + 1).min(MAX_PING_CREDIT);
        }
        Ok(())
    }
    /// A received `Pong` shows the other end is alive only when it answers a
    /// `Ping` this link sent: unasked ones are ignored, so a peer cannot hold a
    /// link open by sending them in bulk.
    fn answered(&mut self) {
        if self.pings > 0 {
            self.pings -= 1;
            self.silence = Duration::ZERO;
        }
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

/// What a `ReconnectRequest` frame claims: the session, the seat, the token
/// and the player name.
struct ReconnectClaim<'a> {
    session: [u8; 16],
    slot: u8,
    token: [u8; 16],
    name: &'a [u8],
}

pub(super) struct Transport {
    attempt: Attempt,
    listener: Option<TcpListener>,
    standby: Option<TcpListener>,
    advertisement: Option<super::lobby::Snapshot>,
    links: [Option<Link>; SLOTS],
    spectator_links: [Option<Link>; MAX_SPECTATORS],
    pending_handshakes: Vec<Link>,
    /// Optional password enforced by hosts or answered by joining clients.
    /// `None` means passwordless (100% identical to the unauthenticated wire flow).
    password: Option<Vec<u8>>,
    pub(in crate::network) silence_limit: Duration,
    silence_notice_delay: Duration,
    /// How long an accepted lobby socket may go without claiming a row.
    join_deadline: Duration,
    /// Unclaimed sockets one remote address may hold at once.
    unclaimed_per_ip: usize,
    /// Which addresses keep failing to take a reconnect seat.
    reconnect_limiter: ReconnectLimiter,
}
/// Failed reconnect attempts by one address against one seat.
struct ReconnectFailures {
    slot: u8,
    ip: Option<IpAddr>,
    count: u8,
    since: Instant,
}
/// Bounds how often one address may fail to take one reconnect seat. The
/// budget belongs to the pair of seat and address, so a stranger who spends it
/// cannot lock the seat's real player out from their own address.
#[derive(Default)]
struct ReconnectLimiter {
    records: Vec<ReconnectFailures>,
}
impl ReconnectLimiter {
    /// Whether `ip` may try `slot` again now, forgetting spent windows.
    fn allowed(&mut self, slot: u8, ip: Option<IpAddr>, now: Instant) -> bool {
        self.records.retain(|record| {
            now.saturating_duration_since(record.since) < RECONNECT_FAILURE_WINDOW
        });
        !self.records.iter().any(|record| {
            record.slot == slot && record.ip == ip && record.count >= RECONNECT_FAILURE_LIMIT
        })
    }
    fn failed(&mut self, slot: u8, ip: Option<IpAddr>, now: Instant) {
        if let Some(record) = self
            .records
            .iter_mut()
            .find(|record| record.slot == slot && record.ip == ip)
        {
            record.count = record.count.saturating_add(1);
            return;
        }
        if self.records.len() >= MAX_RECONNECT_RECORDS {
            self.records.remove(0);
        }
        self.records.push(ReconnectFailures {
            slot,
            ip,
            count: 1,
            since: now,
        });
    }
}
impl Transport {
    fn issue_auth_challenge(
        &self,
        state: &State,
        link: &mut Link,
        kind: AuthKind,
    ) -> Result<(), Error> {
        let session = state.session.ok_or(super::Error::Session)?;
        let nonce = generate_auth_nonce();
        link.stream.enqueue(codec::encode(&Frame {
            session,
            sequence: 0,
            message: Message::AuthChallenge { nonce },
        })?)?;
        link.admission = Admission::AuthChallengePending { nonce, kind };
        Ok(())
    }
    fn respond_auth_challenge(
        &self,
        link: &mut Link,
        session: [u8; 16],
        nonce: [u8; 16],
        spectator: bool,
    ) -> Result<(), Error> {
        let digest = auth_digest(nonce, self.password.as_deref().unwrap_or(&[]));
        link.stream.enqueue(codec::encode(&Frame {
            session,
            sequence: 0,
            message: Message::AuthResponse { digest },
        })?)?;
        link.admission = Admission::AuthResponsePending { spectator };
        Ok(())
    }
    fn verify_auth_response(
        &self,
        state: &State,
        frame: &Frame,
        nonce: [u8; 16],
    ) -> Result<bool, Error> {
        let Message::AuthResponse { digest } = frame.message else {
            return Err(Error::Handshake);
        };
        let host_session = state.session.ok_or(super::Error::Session)?;
        if frame.session != host_session {
            return Err(Error::Handshake);
        }
        let expected = auth_digest(nonce, self.password.as_deref().unwrap_or(&[]));
        Ok(constant_time_eq(&digest, &expected))
    }
    fn reject_link(
        &self,
        state: &State,
        link: &mut Link,
        reason: RejectReason,
    ) -> Result<(), Error> {
        let session = state.session.ok_or(super::Error::Session)?;
        link.stream.enqueue(codec::encode(&Frame {
            session,
            sequence: 0,
            message: Message::ReconnectRejected { reason },
        })?)?;
        link.admission = Admission::RejectPending;
        Ok(())
    }
    fn admit_spectator_handshake(
        &mut self,
        state: &State,
        link: &mut Link,
        release: crate::executable::release::Release,
    ) -> Result<Option<usize>, Error> {
        if !matches!(state.phase, Phase::Lobby | Phase::Playing) {
            self.reject_link(state, link, RejectReason::NotPlaying)?;
            return Ok(None);
        }
        if state.match_ended {
            self.reject_link(state, link, RejectReason::MatchEnded)?;
            return Ok(None);
        }
        if let Some(adv) = &self.advertisement
            && !adv.settings.release.plays_with(release)
        {
            self.reject_link(state, link, RejectReason::InvalidToken)?;
            return Ok(None);
        }
        let free = (0..state.max_spectators)
            .find(|&idx| self.spectator_links[idx].is_none() && state.spectators[idx].is_none());
        let Some(idx) = free else {
            self.reject_link(state, link, RejectReason::SpectatorsFull)?;
            return Ok(None);
        };
        let slot = (SLOTS + idx) as u8;
        let playing = state.phase == Phase::Playing;
        link.stream.enqueue(codec::encode(&Frame {
            session: state.session.ok_or(super::Error::Session)?,
            sequence: 0,
            message: Message::SpectatorWelcome { slot, playing },
        })?)?;
        link.admission = Admission::SpectatorWelcomePending { slot };
        Ok(Some(idx))
    }
    fn admit_reconnect_handshake(
        &mut self,
        state: &State,
        link: &mut Link,
        claim: ReconnectClaim<'_>,
        now: Instant,
    ) -> Result<Option<usize>, Error> {
        let ReconnectClaim {
            session: frame_session,
            slot,
            token,
            name,
        } = claim;
        if state.phase != Phase::Playing {
            self.reject_link(state, link, RejectReason::NotPlaying)?;
            return Ok(None);
        }
        if state.match_ended {
            self.reject_link(state, link, RejectReason::MatchEnded)?;
            return Ok(None);
        }
        let host_session = state.session.ok_or(super::Error::Session)?;
        if frame_session != host_session {
            self.reject_link(state, link, RejectReason::InvalidToken)?;
            return Ok(None);
        }
        let index = usize::from(slot);
        // An address that keeps failing against one seat is turned away
        // without the token being compared, so it learns nothing further.
        if !self.reconnect_limiter.allowed(slot, link.ip, now) {
            self.reject_link(state, link, RejectReason::InvalidToken)?;
            return Ok(None);
        }
        let Some(seat) = state.reconnect_seats.get(index).and_then(Option::as_ref) else {
            self.reconnect_limiter.failed(slot, link.ip, now);
            self.reject_link(state, link, RejectReason::InvalidToken)?;
            return Ok(None);
        };
        // Both comparisons always run, and the token comparison does not stop
        // at the first differing byte.
        let token_matches = constant_time_eq(&seat.token, &token);
        let name_matches = seat.name == name;
        if !(token_matches && name_matches) {
            self.reconnect_limiter.failed(slot, link.ip, now);
            self.reject_link(state, link, RejectReason::InvalidToken)?;
            return Ok(None);
        }
        if seat.eliminated {
            self.reject_link(state, link, RejectReason::SeatEliminated)?;
            return Ok(None);
        }
        if state.peers[index].is_some() || self.links[index].is_some() {
            // A seat that is still held answers exactly as a wrong token does,
            // so the answer never tells a stranger that a token was right.
            self.reconnect_limiter.failed(slot, link.ip, now);
            self.reject_link(state, link, RejectReason::InvalidToken)?;
            return Ok(None);
        }
        link.stream.enqueue(codec::encode(&Frame {
            session: host_session,
            sequence: 0,
            message: Message::Welcome { slot },
        })?)?;
        link.admission = Admission::ReconnectWelcomePending { slot };
        Ok(Some(index))
    }
    fn accept(&mut self, state: &State, events: &mut Vec<Event>) {
        if !matches!(state.phase, Phase::Lobby | Phase::Playing) {
            return;
        }
        let Some(listener) = &self.listener else {
            return;
        };
        for _ in 1..SLOTS {
            let lobby_slot = if state.phase == Phase::Lobby {
                (1..SLOTS)
                    .chain(std::iter::once(0))
                    .find(|&slot| self.links[slot].is_none() && state.peers[slot].is_none())
            } else {
                None
            };
            if lobby_slot.is_none() && self.pending_handshakes.len() >= MAX_PENDING_HANDSHAKES {
                break;
            }
            match listener.accept() {
                Ok((socket, address)) => {
                    // One address cannot hold every seat and handshake slot:
                    // sockets that have not claimed a lobby row count against
                    // it. Surplus ones are closed at once, unanswered.
                    let ip = address.ip().to_canonical();
                    let held = self
                        .links
                        .iter()
                        .flatten()
                        .filter(|link| !link.claimed && link.ip == Some(ip))
                        .count()
                        + self
                            .pending_handshakes
                            .iter()
                            .filter(|link| link.ip == Some(ip))
                            .count();
                    if held >= self.unclaimed_per_ip {
                        continue;
                    }
                    let admission = if lobby_slot.is_some() {
                        Admission::Hello
                    } else {
                        Admission::Incoming
                    };
                    match Link::new(socket, admission) {
                        Ok(mut link) => {
                            if let Some(slot) = lobby_slot {
                                link.claimed = false;
                                link.deadline = Instant::now() + self.join_deadline;
                                self.links[slot] = Some(link);
                            } else {
                                self.pending_handshakes.push(link);
                            }
                        }
                        Err(error) => events.push(Event::Failed {
                            connection: None,
                            error,
                        }),
                    }
                }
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
    fn pump_pending(&mut self, state: &State, now: Instant) {
        let mut remaining = Vec::new();
        for mut link in std::mem::take(&mut self.pending_handshakes) {
            if now >= link.deadline {
                continue;
            }
            let batch = link.stream.read();
            let mut failure = link.write_failure.take();
            let mut moved_player = None;
            let mut moved_spectator = None;
            for bytes in batch.frames {
                match link.admission {
                    Admission::Incoming => match codec::decode(&bytes) {
                        Ok(frame) => match frame.message {
                            Message::ReconnectRequest { slot, token, name } => {
                                let claim = ReconnectClaim {
                                    session: frame.session,
                                    slot,
                                    token,
                                    name: &name,
                                };
                                match self.admit_reconnect_handshake(state, &mut link, claim, now) {
                                    Ok(Some(index)) => {
                                        moved_player = Some(index);
                                        break;
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        failure = Some(error);
                                        break;
                                    }
                                }
                            }
                            Message::SpectatorHello { release, .. } => {
                                if self.password.is_some() {
                                    if let Err(error) = self.issue_auth_challenge(
                                        state,
                                        &mut link,
                                        AuthKind::Spectator { release },
                                    ) {
                                        failure = Some(error);
                                        break;
                                    }
                                } else {
                                    match self.admit_spectator_handshake(state, &mut link, release)
                                    {
                                        Ok(Some(idx)) => {
                                            moved_spectator = Some(idx);
                                            break;
                                        }
                                        Ok(None) => {}
                                        Err(error) => {
                                            failure = Some(error);
                                            break;
                                        }
                                    }
                                }
                            }
                            Message::Probe if state.phase == Phase::Lobby => {
                                if let Some(snapshot) = self.advertisement.clone()
                                    && let Some(session) = state.session
                                    && let Ok(encoded) = codec::encode(&Frame {
                                        session,
                                        sequence: 0,
                                        message: Message::Lobby(snapshot),
                                    })
                                    && link.stream.enqueue(encoded).is_ok()
                                {
                                    link.admission = Admission::ProbePending;
                                } else {
                                    failure = Some(Error::Unavailable);
                                    break;
                                }
                            }
                            Message::Hello => {
                                if let Err(error) =
                                    self.reject_link(state, &mut link, RejectReason::NotPlaying)
                                {
                                    failure = Some(error);
                                    break;
                                }
                            }
                            _ => {
                                failure = Some(Error::Handshake);
                                break;
                            }
                        },
                        Err(error) => {
                            failure = Some(error.into());
                            break;
                        }
                    },
                    Admission::AuthWait {
                        nonce,
                        kind: AuthKind::Spectator { release },
                    } => match codec::decode(&bytes)
                        .map_err(Error::from)
                        .and_then(|frame| self.verify_auth_response(state, &frame, nonce))
                    {
                        Ok(true) => {
                            match self.admit_spectator_handshake(state, &mut link, release) {
                                Ok(Some(idx)) => {
                                    moved_spectator = Some(idx);
                                    break;
                                }
                                Ok(None) => {}
                                Err(error) => {
                                    failure = Some(error);
                                    break;
                                }
                            }
                        }
                        Ok(false) => {
                            if let Err(error) =
                                self.reject_link(state, &mut link, RejectReason::WrongPassword)
                            {
                                failure = Some(error);
                                break;
                            }
                        }
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    },
                    Admission::RejectPending | Admission::ProbePending => {
                        failure = Some(Error::Handshake);
                        break;
                    }
                    _ => {
                        failure = Some(Error::Handshake);
                        break;
                    }
                }
            }
            if let Some(index) = moved_player {
                self.links[index] = Some(link);
                continue;
            }
            if let Some(idx) = moved_spectator {
                self.spectator_links[idx] = Some(link);
                continue;
            }
            failure = failure.or(batch.terminal);
            if failure.is_none() {
                failure = link.flush().err();
            }
            if failure.is_none()
                && let Admission::AuthChallengePending { nonce, kind } = link.admission
                && link.stream.drained()
            {
                link.admission = Admission::AuthWait { nonce, kind };
            }
            if failure.is_some()
                || (matches!(
                    link.admission,
                    Admission::RejectPending | Admission::ProbePending
                ) && link.stream.drained())
            {
                continue;
            }
            remaining.push(link);
        }
        self.pending_handshakes = remaining;
    }
    fn pump_spectators(
        &mut self,
        state: &mut State,
        binding: Option<SessionBinding>,
        now: Instant,
        events: &mut Vec<Event>,
    ) {
        for idx in 0..MAX_SPECTATORS {
            let Some(mut link) = self.spectator_links[idx].take() else {
                continue;
            };
            let slot = (SLOTS + idx) as u8;
            if link.connection().is_none() && now >= link.deadline {
                continue;
            }
            let batch = link.stream.read();
            let mut failure = link.write_failure.take();
            let mut pinged = false;
            let input_saturated = batch.frames.len() == super::stream::MAX_INPUT_FRAMES;
            for bytes in batch.frames {
                match link.admission {
                    Admission::Connected(connection) => {
                        match state.receive(connection, binding, &bytes) {
                            Ok(Message::Ping) => pinged = true,
                            Ok(Message::Pong) => link.answered(),
                            Ok(message) => events.push(Event::Message {
                                connection,
                                message: Box::new(message),
                            }),
                            Err(error) => {
                                failure = Some(error.into());
                                break;
                            }
                        }
                    }
                    _ => {
                        failure = Some(Error::Handshake);
                        break;
                    }
                }
            }
            link.pong_pending |= pinged;
            failure = failure.or(batch.terminal);
            if failure.is_none()
                && link.connection().is_some()
                && let Some(session) = state.session
            {
                if link.silent(now, self.silence_limit) {
                    failure = Some(Error::Timeout);
                } else if !input_saturated {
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
                && let Admission::SpectatorWelcomePending { slot: target_slot } = link.admission
                && link.stream.drained()
            {
                match state.adopt_spectator(self.attempt, target_slot) {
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
                if connection.is_some() {
                    let _ = state.spectators[usize::from(slot) - SLOTS].take();
                }
                if connection.is_some() {
                    events.push(Event::Failed { connection, error });
                }
            } else {
                self.spectator_links[idx] = Some(link);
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
        self.pump_pending(state, now);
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
            // An admitted socket that never claimed a lobby row is not
            // holding a seat for a player: end it as a lost link.
            let unclaimed_expired =
                link.connection().is_some() && !link.claimed && now >= link.deadline;
            let (mut frames, mut terminal) = if !link.deferred_rx.is_empty() {
                (
                    std::mem::take(&mut link.deferred_rx),
                    link.deferred_terminal.take(),
                )
            } else {
                let batch = link.stream.read();
                (
                    VecDeque::from(batch.frames),
                    link.deferred_terminal.take().or(batch.terminal),
                )
            };
            let mut failure = link.write_failure.take().or_else(|| {
                if unclaimed_expired {
                    Some(Error::Timeout)
                } else if matches!(link.admission, Admission::WelcomePending) {
                    state.phase(Phase::Lobby).err().map(Error::from)
                } else if matches!(link.admission, Admission::ReconnectWelcomePending { .. }) {
                    state.phase(Phase::Playing).err().map(Error::from)
                } else {
                    None
                }
            });
            let mut pinged = false;
            let mut moved_to_spectator = None;
            let mut input_saturated = frames.len() == super::stream::MAX_INPUT_FRAMES;
            while let Some(bytes) = frames.pop_front() {
                if matches!(link.admission, Admission::Hello)
                    && let Ok(frame) = codec::decode(&bytes)
                {
                    if let Message::SpectatorHello { release, .. } = frame.message {
                        if self.password.is_some() {
                            if let Err(error) = self.issue_auth_challenge(
                                state,
                                &mut link,
                                AuthKind::Spectator { release },
                            ) {
                                failure = Some(error);
                            }
                            break;
                        }
                        match self.admit_spectator_handshake(state, &mut link, release) {
                            Ok(Some(idx)) => {
                                moved_to_spectator = Some(idx);
                                break;
                            }
                            Ok(None) => break,
                            Err(error) => {
                                failure = Some(error);
                                break;
                            }
                        }
                    } else if let Message::ReconnectRequest { .. } = frame.message {
                        if let Err(error) =
                            self.reject_link(state, &mut link, RejectReason::NotPlaying)
                        {
                            failure = Some(error);
                        }
                        break;
                    }
                }
                if let Admission::AuthWait {
                    nonce,
                    kind: AuthKind::Spectator { release },
                } = link.admission
                {
                    match codec::decode(&bytes)
                        .map_err(Error::from)
                        .and_then(|frame| self.verify_auth_response(state, &frame, nonce))
                    {
                        Ok(true) => {
                            match self.admit_spectator_handshake(state, &mut link, release) {
                                Ok(Some(idx)) => {
                                    moved_to_spectator = Some(idx);
                                    break;
                                }
                                Ok(None) => break,
                                Err(error) => {
                                    failure = Some(error);
                                    break;
                                }
                            }
                        }
                        Ok(false) => {
                            if let Err(error) =
                                self.reject_link(state, &mut link, RejectReason::WrongPassword)
                            {
                                failure = Some(error);
                            }
                            break;
                        }
                        Err(error) => {
                            failure = Some(error);
                            break;
                        }
                    }
                }
                match self.receive(state, &mut link, slot as u8, binding, &bytes, &mut events) {
                    Ok(ping) => {
                        pinged |= ping;
                        if binding.is_none()
                            && !frames.is_empty()
                            && matches!(
                                events.last(),
                                Some(Event::Message { message, .. })
                                    if matches!(
                                        message.as_ref(),
                                        Message::StartCommit
                                            | Message::SnapshotChunk(
                                                super::snapshot_transfer::Chunk { last: true, .. }
                                            )
                                    )
                            )
                        {
                            link.deferred_rx = frames;
                            link.deferred_terminal = terminal.take();
                            input_saturated = true;
                            break;
                        }
                    }
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            if let Some(idx) = moved_to_spectator {
                self.spectator_links[idx] = Some(link);
                continue;
            }
            link.pong_pending |= pinged;
            // Received complete frames are admitted before EOF/read/write errors.
            failure = failure.or(terminal);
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
                && matches!(
                    link.admission,
                    Admission::ProbePending | Admission::RejectPending
                )
                && link.stream.drained()
            {
                continue; // Metadata-only or rejected connection never adopts a player row.
            }
            if failure.is_none()
                && matches!(link.admission, Admission::HelloPending)
                && link.stream.drained()
            {
                link.admission = Admission::Welcome;
            }
            if failure.is_none()
                && let Admission::ReconnectPending { expected_slot } = link.admission
                && link.stream.drained()
            {
                link.admission = Admission::ReconnectWelcome { expected_slot };
            }
            if failure.is_none()
                && matches!(link.admission, Admission::SpectatorHelloPending)
                && link.stream.drained()
            {
                link.admission = Admission::SpectatorWelcome;
            }
            if failure.is_none()
                && let Admission::AuthChallengePending { nonce, kind } = link.admission
                && link.stream.drained()
            {
                link.admission = Admission::AuthWait { nonce, kind };
            }
            if failure.is_none()
                && let Admission::AuthResponsePending { spectator } = link.admission
                && link.stream.drained()
            {
                link.admission = if spectator {
                    Admission::SpectatorWelcomeAfterAuth
                } else {
                    Admission::WelcomeAfterAuth
                };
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
            if failure.is_none()
                && let Admission::ReconnectWelcomePending { slot: target_slot } = link.admission
                && link.stream.drained()
            {
                match binding
                    .ok_or(super::Error::World)
                    .and_then(|binding| state.adopt_reconnect(binding, target_slot))
                {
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
        self.pump_spectators(state, binding, now, &mut events);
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
                if self.password.is_some() {
                    self.issue_auth_challenge(state, link, AuthKind::Player)?;
                } else {
                    link.stream.enqueue(codec::encode(&Frame {
                        session: state.session.ok_or(super::Error::Session)?,
                        sequence: 0,
                        message: Message::Welcome { slot },
                    })?)?;
                    link.admission = Admission::WelcomePending;
                }
            }
            Admission::AuthWait {
                nonce,
                kind: AuthKind::Player,
            } => {
                let frame = codec::decode(bytes)?;
                if !self.verify_auth_response(state, &frame, nonce)? {
                    self.reject_link(state, link, RejectReason::WrongPassword)?;
                } else if state.phase != Phase::Lobby {
                    self.reject_link(state, link, RejectReason::NotPlaying)?;
                } else if slot == 0 {
                    return Err(Error::Handshake);
                } else {
                    link.stream.enqueue(codec::encode(&Frame {
                        session: state.session.ok_or(super::Error::Session)?,
                        sequence: 0,
                        message: Message::Welcome { slot },
                    })?)?;
                    link.admission = Admission::WelcomePending;
                }
            }
            Admission::Welcome => {
                let reply = codec::decode(bytes)?;
                match reply.message {
                    Message::Welcome { slot: local_slot } => {
                        // The host's session and assignment are authoritative. The client
                        // never supplies either a local slot or an authority flag.
                        state.opened(self.attempt, reply.session)?;
                        let connection = state.adopt(self.attempt, 0, true)?;
                        link.admission = Admission::Connected(connection);
                        events.push(Event::Connected {
                            connection,
                            local_slot,
                        });
                    }
                    Message::AuthChallenge { nonce } => {
                        self.respond_auth_challenge(link, reply.session, nonce, false)?;
                    }
                    Message::ReconnectRejected { reason } => {
                        return Err(Error::Rejected(reason));
                    }
                    _ => return Err(Error::Handshake),
                }
            }
            Admission::WelcomeAfterAuth => {
                let reply = codec::decode(bytes)?;
                match reply.message {
                    Message::Welcome { slot: local_slot } => {
                        state.opened(self.attempt, reply.session)?;
                        let connection = state.adopt(self.attempt, 0, true)?;
                        link.admission = Admission::Connected(connection);
                        events.push(Event::Connected {
                            connection,
                            local_slot,
                        });
                    }
                    Message::ReconnectRejected { reason } => {
                        return Err(Error::Rejected(reason));
                    }
                    _ => return Err(Error::Handshake),
                }
            }
            Admission::ReconnectWelcome { expected_slot } => {
                let reply = codec::decode(bytes)?;
                match reply.message {
                    Message::Welcome { slot: local_slot } if local_slot == expected_slot => {
                        state.opened(self.attempt, reply.session)?;
                        let connection = state.adopt(self.attempt, 0, true)?;
                        link.admission = Admission::Connected(connection);
                        events.push(Event::Connected {
                            connection,
                            local_slot,
                        });
                    }
                    Message::ReconnectRejected { reason } => {
                        return Err(Error::Rejected(reason));
                    }
                    _ => return Err(Error::Handshake),
                }
            }
            Admission::SpectatorWelcome => {
                let reply = codec::decode(bytes)?;
                match reply.message {
                    Message::SpectatorWelcome {
                        slot: local_slot, ..
                    } => {
                        state.opened(self.attempt, reply.session)?;
                        let connection = state.adopt(self.attempt, 0, true)?;
                        link.admission = Admission::Connected(connection);
                        events.push(Event::Connected {
                            connection,
                            local_slot,
                        });
                    }
                    Message::AuthChallenge { nonce } => {
                        self.respond_auth_challenge(link, reply.session, nonce, true)?;
                    }
                    Message::ReconnectRejected { reason } => {
                        return Err(Error::Rejected(reason));
                    }
                    _ => return Err(Error::Handshake),
                }
            }
            Admission::SpectatorWelcomeAfterAuth => {
                let reply = codec::decode(bytes)?;
                match reply.message {
                    Message::SpectatorWelcome {
                        slot: local_slot, ..
                    } => {
                        state.opened(self.attempt, reply.session)?;
                        let connection = state.adopt(self.attempt, 0, true)?;
                        link.admission = Admission::Connected(connection);
                        events.push(Event::Connected {
                            connection,
                            local_slot,
                        });
                    }
                    Message::ReconnectRejected { reason } => {
                        return Err(Error::Rejected(reason));
                    }
                    _ => return Err(Error::Handshake),
                }
            }
            Admission::Connected(connection) => match state.receive(connection, binding, bytes)? {
                Message::Ping => return Ok(true),
                Message::Pong => link.answered(),
                message => events.push(Event::Message {
                    connection,
                    message: Box::new(message),
                }),
            },
            Admission::WelcomePending
            | Admission::HelloPending
            | Admission::ProbePending
            | Admission::Incoming
            | Admission::AuthChallengePending { .. }
            | Admission::AuthWait { .. }
            | Admission::AuthResponsePending { .. }
            | Admission::ReconnectWelcomePending { .. }
            | Admission::SpectatorWelcomePending { .. }
            | Admission::RejectPending
            | Admission::ReconnectPending { .. }
            | Admission::SpectatorHelloPending => {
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
            Message::Hello
                | Message::Probe
                | Message::Welcome { .. }
                | Message::Resume { .. }
                | Message::ReconnectRequest { .. }
                | Message::ReconnectRejected { .. }
                | Message::SpectatorHello { .. }
                | Message::SpectatorWelcome { .. }
                | Message::AuthChallenge { .. }
                | Message::AuthResponse { .. }
        ) {
            return Err(Error::Handshake);
        }
        let link = if is_spectator_slot(connection.slot) {
            self.spectator_links
                .get_mut(usize::from(connection.slot) - SLOTS)
                .and_then(Option::as_mut)
        } else {
            self.links
                .get_mut(usize::from(connection.slot))
                .and_then(Option::as_mut)
        }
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
        self.listen_with_password(attempt, address, session, None)
    }
    /// Bind and enter the host lobby with an optional join password.
    /// When `password` is `None` or empty, the handshake is 100% passwordless.
    pub fn listen_with_password(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        session: [u8; 16],
        password: Option<Vec<u8>>,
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
            spectator_links: std::array::from_fn(|_| None),
            pending_handshakes: Vec::new(),
            password: normalize_password(password),
            silence_limit: SILENCE_LIMIT,
            silence_notice_delay: SILENCE_NOTICE_DELAY,
            join_deadline: JOIN_DEADLINE,
            unclaimed_per_ip: MAX_UNCLAIMED_PER_IP,
            reconnect_limiter: ReconnectLimiter::default(),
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
        self.connect_with_password(attempt, address, timeout, None)
    }
    /// Connect to a host lobby, optionally answering a salted SHA-256 challenge
    /// with `password` if the host requires one.
    pub fn connect_with_password(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        timeout: Duration,
        password: Option<Vec<u8>>,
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
        self.install_client(attempt, link, password)
    }
    /// Connect to an active host to reconnect a disconnected human seat.
    #[allow(clippy::too_many_arguments)]
    pub fn connect_reconnect(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        session: [u8; 16],
        slot: u8,
        token: [u8; 16],
        name: Vec<u8>,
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
        let encoded = codec::encode(&Frame {
            session,
            sequence: 0,
            message: Message::ReconnectRequest { slot, token, name },
        })?;
        let socket = TcpStream::connect_timeout(&address, timeout)?;
        let mut link = Link::new(
            socket,
            Admission::ReconnectPending {
                expected_slot: slot,
            },
        )?;
        link.stream.enqueue(encoded)?;
        self.install_client(attempt, link, None)
    }
    /// Connect to an open lobby or in-progress match as a read-only spectator.
    pub fn connect_spectator(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        name: Vec<u8>,
        release: crate::executable::release::Release,
        timeout: Duration,
    ) -> Result<(), Error> {
        self.connect_spectator_with_password(attempt, address, name, release, timeout, None)
    }
    /// Connect as a read-only spectator, answering a salted SHA-256 password
    /// challenge with `password` if the host requires one.
    pub fn connect_spectator_with_password(
        &self,
        attempt: Attempt,
        address: SocketAddr,
        name: Vec<u8>,
        release: crate::executable::release::Release,
        timeout: Duration,
        password: Option<Vec<u8>>,
    ) -> Result<(), Error> {
        {
            let state = self.lock()?;
            state.attempt(attempt)?;
            state.phase(Phase::Opening)?;
            if state.transport.is_some() {
                return Err(super::Error::Phase.into());
            }
        }
        let encoded = codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::SpectatorHello { name, release },
        })?;
        let socket = TcpStream::connect_timeout(&address, timeout)?;
        let mut link = Link::new(socket, Admission::SpectatorHelloPending)?;
        link.stream.enqueue(encoded)?;
        self.install_client(attempt, link, password)
    }
    fn install_client(
        &self,
        attempt: Attempt,
        link: Link,
        password: Option<Vec<u8>>,
    ) -> Result<(), Error> {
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
            spectator_links: std::array::from_fn(|_| None),
            pending_handshakes: Vec::new(),
            password: normalize_password(password),
            silence_limit: SILENCE_LIMIT,
            silence_notice_delay: SILENCE_NOTICE_DELAY,
            join_deadline: JOIN_DEADLINE,
            unclaimed_per_ip: MAX_UNCLAIMED_PER_IP,
            reconnect_limiter: ReconnectLimiter::default(),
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
        for link in transport
            .links
            .iter_mut()
            .chain(transport.spectator_links.iter_mut())
            .flatten()
        {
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
    /// The host has given this connection a lobby row: it no longer needs to
    /// claim one before its join deadline.
    pub(crate) fn claim(&self, connection: Connection) -> Result<(), Error> {
        let mut state = self.lock()?;
        state.attempt(connection.attempt)?;
        if let Some(link) = state
            .transport
            .as_mut()
            .and_then(|transport| transport.links.get_mut(usize::from(connection.slot)))
            .and_then(Option::as_mut)
            .filter(|link| link.connection() == Some(connection))
        {
            link.claimed = true;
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
            .and_then(|transport| {
                if is_spectator_slot(connection.slot) {
                    transport
                        .spectator_links
                        .get_mut(usize::from(connection.slot) - SLOTS)
                } else {
                    transport.links.get_mut(usize::from(connection.slot))
                }
            })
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
    /// Shorten how long an accepted socket may go without claiming a row.
    pub(crate) fn join_deadline(&self, deadline: Duration) {
        self.lock()
            .unwrap()
            .transport
            .as_mut()
            .unwrap()
            .join_deadline = deadline;
    }
    /// Change how many unclaimed sockets one address may hold.
    pub(crate) fn unclaimed_per_ip(&self, limit: usize) {
        self.lock()
            .unwrap()
            .transport
            .as_mut()
            .unwrap()
            .unclaimed_per_ip = limit;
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

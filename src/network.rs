//! Process multiplayer owner and modern OpenMT peer protocol, independent of Lua.
//! LAN discovery and direct-IP TCP transport are pumped by the lobby worker
//! through this owner, including map transfer and host migration.
//! The lobby worker validates staged startup content before binding an actual
//! city. Connected sessions retain maintenance/barriers and diagnostic samples.
//! Qualified gameplay command families and their admission rules are documented
//! in `commands`; unqualified kinds/schemas remain explicitly rejected.
//! Ownership references: 0x4e1020, 0x4e2740, 0x451fe0; peer creation: 0x4e1360.
use std::sync::{
    Mutex, MutexGuard, OnceLock,
    atomic::{AtomicU64, Ordering},
};

pub mod chat;
pub mod chat_ring;
pub mod codec;
pub mod commands;
pub mod dedicated;
pub mod directory;
pub mod discovery;
pub(crate) mod entropy;
pub mod lobby;
pub mod map_transfer;
#[cfg(feature = "online-services")]
pub mod online;
pub mod snapshot_transfer;
pub mod stream;
pub mod synchronization;
#[cfg(test)]
mod tests;
pub mod transport;

pub use lobby::JoinRole;

pub const SLOTS: usize = 6;
/// Default configurable maximum number of simultaneous read-only spectators.
pub const DEFAULT_MAX_SPECTATORS: usize = 4;
/// Hard protocol upper bound on simultaneous spectators per session.
pub const MAX_SPECTATORS: usize = 8;
/// Player slots (`0..SLOTS`) plus spectator slots (`SLOTS..TOTAL_PEERS`).
pub const TOTAL_PEERS: usize = SLOTS + MAX_SPECTATORS;
pub const DEFAULT_PORT: u16 = 2310;
/// Engine LAN discovery; independent of the TCP wire protocol.
pub const DISCOVERY_PORT: u16 = 2311;

pub const fn is_spectator_slot(slot: u8) -> bool {
    (slot as usize) >= SLOTS && (slot as usize) < TOTAL_PEERS
}
/// A connected city's peer binding and the lobby worker that carries it.
pub struct SessionLink {
    pub binding: SessionBinding,
    pub worker: lobby::worker::Handle,
    pub commands: commands::Adapter,
    pub synchronization: synchronization::Synchronization,
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Phase,
    StaleAttempt,
    World,
    Peer,
    Poisoned,
    Exhausted,
    Truncated,
    TrailingBytes,
    Oversized,
    Magic,
    Version,
    Tag,
    Session,
    Sequence,
    Row,
    Content,
    Unsupported,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "multiplayer: {self:?}")
    }
}
impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Offline,
    Opening,
    Lobby,
    Starting,
    Playing,
    Stopped,
}

/// Local capability, never a remote-provided identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    owner: u64,
    number: u64,
}

/// Store on the actual Session. Even identical wire session IDs cannot make an
/// earlier attempt's binding valid for another owner, attempt or loaded world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionBinding {
    attempt: Attempt,
    world: u64,
}
impl SessionBinding {
    pub fn attempt(self) -> Attempt {
        self.attempt
    }
    pub fn world(self) -> u64 {
        self.world
    }
}

/// Minted by trusted connection adoption, never decoded from a payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connection {
    attempt: Attempt,
    slot: u8,
    identity: u64,
}
impl Connection {
    pub fn slot(self) -> u8 {
        self.slot
    }
    pub fn is_spectator(self) -> bool {
        is_spectator_slot(self.slot)
    }
}

struct Peer {
    identity: u64,
    authority: bool,
    decoder: codec::Decoder,
}
/// A connection whose link ended in this attempt. Its complete frames received
/// before the loss are still delivered in order (0x4e2740 drains the receive
/// FIFO before the disconnect table), so they keep validating against it.
#[derive(Clone, Copy)]
struct Departed {
    identity: u64,
    authority: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReconnectSeat {
    pub name: Vec<u8>,
    pub token: [u8; 16],
    pub eliminated: bool,
}
struct State {
    phase: Phase,
    attempt: Attempt,
    session: Option<[u8; 16]>,
    binding: Option<SessionBinding>,
    peers: [Option<Peer>; SLOTS],
    spectators: [Option<Peer>; MAX_SPECTATORS],
    departed: [Option<Departed>; SLOTS],
    reconnect_seats: [Option<ReconnectSeat>; SLOTS],
    max_spectators: usize,
    match_ended: bool,
    directory: Vec<directory::Entry>,
    next_connection: u64,
    transport: Option<transport::Transport>,
}
impl State {
    fn attempt(&self, attempt: Attempt) -> Result<()> {
        if self.attempt != attempt {
            return Err(Error::StaleAttempt);
        }
        Ok(())
    }
    fn phase(&self, phase: Phase) -> Result<()> {
        if self.phase != phase {
            return Err(Error::Phase);
        }
        Ok(())
    }
    fn binding(&self, binding: SessionBinding) -> Result<()> {
        self.attempt(binding.attempt)?;
        self.phase(Phase::Playing)?;
        if self.binding != Some(binding) {
            return Err(Error::World);
        }
        Ok(())
    }
    fn opened(&mut self, attempt: Attempt, session: [u8; 16]) -> Result<()> {
        self.attempt(attempt)?;
        self.phase(Phase::Opening)?;
        if session == [0; 16] {
            return Err(Error::Session);
        }
        self.session = Some(session);
        self.phase = Phase::Lobby;
        Ok(())
    }
    fn adopt(&mut self, attempt: Attempt, slot: u8, authority: bool) -> Result<Connection> {
        self.attempt(attempt)?;
        self.phase(Phase::Lobby)?;
        self.adopt_peer(attempt, slot, authority)
    }
    fn adopt_resume(
        &mut self,
        binding: SessionBinding,
        session: [u8; 16],
        slot: u8,
        authority: bool,
    ) -> Result<Connection> {
        self.binding(binding)?;
        if self.session != Some(session) {
            return Err(Error::Session);
        }
        if !self.directory.iter().any(|entry| entry.0 == slot) {
            return Err(Error::Peer);
        }
        self.adopt_peer(binding.attempt, slot, authority)
    }
    fn adopt_reconnect(&mut self, binding: SessionBinding, slot: u8) -> Result<Connection> {
        self.binding(binding)?;
        if self.match_ended {
            return Err(Error::Phase);
        }
        let index = usize::from(slot);
        if !(1..SLOTS).contains(&index) {
            return Err(Error::Peer);
        }
        let seat = self.reconnect_seats[index].as_ref().ok_or(Error::Peer)?;
        if seat.eliminated {
            return Err(Error::Peer);
        }
        self.adopt_peer(binding.attempt, slot, false)
    }
    fn adopt_spectator(&mut self, attempt: Attempt, slot: u8) -> Result<Connection> {
        self.attempt(attempt)?;
        if !matches!(self.phase, Phase::Lobby | Phase::Playing) || self.match_ended {
            return Err(Error::Phase);
        }
        if !is_spectator_slot(slot) {
            return Err(Error::Peer);
        }
        let index = usize::from(slot) - SLOTS;
        if index >= self.max_spectators || self.spectators[index].is_some() {
            return Err(Error::Peer);
        }
        let decoder = codec::Decoder::new(self.session.ok_or(Error::Session)?)?;
        let identity = self.next_connection;
        self.next_connection = identity.checked_add(1).ok_or(Error::Exhausted)?;
        self.spectators[index] = Some(Peer {
            identity,
            authority: false,
            decoder,
        });
        Ok(Connection {
            attempt,
            slot,
            identity,
        })
    }
    fn adopt_peer(&mut self, attempt: Attempt, slot: u8, authority: bool) -> Result<Connection> {
        let index = usize::from(slot);
        if index >= SLOTS
            || self.peers[index].is_some()
            || (authority && self.peers.iter().flatten().any(|peer| peer.authority))
        {
            return Err(Error::Peer);
        }
        let decoder = codec::Decoder::new(self.session.ok_or(Error::Session)?)?;
        let identity = self.next_connection;
        self.next_connection = identity.checked_add(1).ok_or(Error::Exhausted)?;
        self.peers[index] = Some(Peer {
            identity,
            authority,
            decoder,
        });
        self.departed[index] = None;
        Ok(Connection {
            attempt,
            slot,
            identity,
        })
    }
    fn receive(
        &mut self,
        connection: Connection,
        binding: Option<SessionBinding>,
        bytes: &[u8],
    ) -> Result<Message> {
        let frame = codec::decode(bytes)?;
        self.attempt(connection.attempt)?;
        match &frame.message {
            Message::Roster { .. }
            | Message::Start(_)
            | Message::Lobby(_)
            | Message::LobbyRequest(_)
            | Message::LobbyDenied
            | Message::LobbyRemoved
            | Message::MapRequest(_)
            | Message::MapChunk(_) => self.phase(Phase::Lobby)?,
            Message::Directory { .. }
            | Message::StartReady { .. }
            | Message::StartCommit
            | Message::StartFailure => {
                if !matches!(self.phase, Phase::Lobby | Phase::Starting | Phase::Playing) {
                    return Err(Error::Phase);
                }
            }
            Message::Authority { .. }
            | Message::ResumeRejected { .. }
            | Message::Transfer(_)
            | Message::CommandRequest(_)
            | Message::CommandCommit(_)
            | Message::CommandDeadline { .. }
            | Message::CommandRejected { .. }
            | Message::CommandDropped(_)
            | Message::PlayerMessage(_)
            | Message::Barrier { .. }
            | Message::StateSample(_) => self.binding(binding.ok_or(Error::World)?)?,
            Message::Chat(_)
            | Message::Ping
            | Message::Pong
            | Message::Dropped
            | Message::ReconnectToken { .. }
            | Message::ReconnectSnapshot(_)
            | Message::SnapshotChunk(_) => {
                if !matches!(self.phase, Phase::Lobby | Phase::Starting | Phase::Playing) {
                    return Err(Error::Phase);
                }
            }
            Message::Resume { .. }
            | Message::ResumeTail { .. }
            | Message::ResumeVerdict { .. }
            | Message::Hello
            | Message::Probe
            | Message::Welcome { .. }
            | Message::ReconnectRequest { .. }
            | Message::ReconnectRejected { .. }
            | Message::SpectatorHello { .. }
            | Message::SpectatorWelcome { .. }
            | Message::AuthChallenge { .. }
            | Message::AuthResponse { .. } => {
                return Err(Error::Tag);
            }
        }
        if is_spectator_slot(connection.slot) {
            let peer = self.spectators[usize::from(connection.slot) - SLOTS]
                .as_mut()
                .ok_or(Error::Peer)?;
            // Spectators are strictly read-only: only keepalives are accepted
            // from a spectator peer; any gameplay, lobby, or sync frame fails closed.
            if peer.identity != connection.identity
                || !matches!(frame.message, Message::Ping | Message::Pong)
            {
                return Err(Error::Peer);
            }
            peer.decoder.accept(&frame)?;
            return Ok(frame.message);
        }
        let peer = self.peers[usize::from(connection.slot)]
            .as_mut()
            .ok_or(Error::Peer)?;
        // Player messages, like synchronization, travel in both directions.
        let synchronization = matches!(
            frame.message,
            Message::Barrier { .. }
                | Message::StateSample(_)
                | Message::PlayerMessage(_)
                | Message::Ping
                | Message::Pong
        );
        let request = matches!(
            frame.message,
            Message::LobbyRequest(_)
                | Message::StartReady { .. }
                | Message::CommandRequest(_)
                | Message::MapRequest(_)
        ) || (matches!(frame.message, Message::StartFailure) && !peer.authority);
        if peer.identity != connection.identity
            || (!synchronization
                && !matches!(frame.message, Message::Chat(_))
                && peer.authority == request)
        {
            return Err(Error::Peer);
        }
        peer.decoder.accept(&frame)?;
        Ok(frame.message)
    }
}

/// The process singleton is obtained through `process()`. No guard or callback
/// escapes this API: adapters and simulation callbacks run after methods return.
/// Returned data is admission, not an applied simulation or transport effect.
pub struct Owner {
    #[cfg(test)]
    small_socket_buffers: std::sync::atomic::AtomicBool,
    state: Mutex<State>,
}
static OWNER_IDS: AtomicU64 = AtomicU64::new(1);
static PROCESS: OnceLock<Owner> = OnceLock::new();

pub fn process() -> &'static Owner {
    PROCESS.get_or_init(|| Owner::new().expect("multiplayer owner identity exhausted"))
}

impl Owner {
    /// A retained process owner for multi-peer, multi-city integration tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn isolated_for_test() -> Result<&'static Self> {
        Ok(Box::leak(Box::new(Self::new()?)))
    }

    fn new() -> Result<Self> {
        let owner = OWNER_IDS
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| Error::Exhausted)?;
        Ok(Self {
            #[cfg(test)]
            small_socket_buffers: std::sync::atomic::AtomicBool::new(false),
            state: Mutex::new(State {
                phase: Phase::Offline,
                attempt: Attempt { owner, number: 0 },
                session: None,
                binding: None,
                peers: std::array::from_fn(|_| None),
                spectators: std::array::from_fn(|_| None),
                departed: [None; SLOTS],
                reconnect_seats: std::array::from_fn(|_| None),
                max_spectators: DEFAULT_MAX_SPECTATORS,
                match_ended: false,
                directory: Vec::new(),
                next_connection: 0,
                transport: None,
            }),
        })
    }
    fn lock(&self) -> Result<MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| Error::Poisoned)
    }
    pub fn phase(&self) -> Result<Phase> {
        Ok(self.lock()?.phase)
    }

    /// Opening is a request. Only the adapter's later `opened` completion can
    /// enter Lobby. There is no network switch that skips these transitions.
    pub fn begin(&self) -> Result<Attempt> {
        let mut state = self.lock()?;
        if !matches!(state.phase, Phase::Offline | Phase::Stopped) {
            return Err(Error::Phase);
        }
        let number = state
            .attempt
            .number
            .checked_add(1)
            .ok_or(Error::Exhausted)?;
        state.attempt.number = number;
        state.phase = Phase::Opening;
        state.session = None;
        state.binding = None;
        state.peers = std::array::from_fn(|_| None);
        state.spectators = std::array::from_fn(|_| None);
        state.departed = [None; SLOTS];
        state.reconnect_seats = std::array::from_fn(|_| None);
        state.max_spectators = DEFAULT_MAX_SPECTATORS;
        state.match_ended = false;
        state.directory.clear();
        state.next_connection = 0;
        state.transport = None;
        Ok(state.attempt)
    }
    pub fn opened(&self, attempt: Attempt, session: [u8; 16]) -> Result<()> {
        self.lock()?.opened(attempt, session)
    }
    /// Called by the trusted adapter with its assigned slot and role. A roster
    /// row is descriptive data and cannot modify these adopted identities.
    pub fn adopt(&self, attempt: Attempt, slot: u8, authority: bool) -> Result<Connection> {
        self.lock()?.adopt(attempt, slot, authority)
    }
    /// Coordinator calls after setup validation. This does not construct a world.
    pub fn begin_start(&self, attempt: Attempt) -> Result<()> {
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        state.phase(Phase::Lobby)?;
        state.phase = Phase::Starting;
        Ok(())
    }
    /// Bind the loader's nonzero identity of the completed actual Session.
    /// Startup/content qualification belongs to the connected-startup slice.
    pub fn bind_world(&self, attempt: Attempt, world: u64) -> Result<SessionBinding> {
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        state.phase(Phase::Starting)?;
        if world == 0 {
            return Err(Error::World);
        }
        let binding = SessionBinding { attempt, world };
        state.binding = Some(binding);
        state.phase = Phase::Playing;
        Ok(binding)
    }
    pub fn set_max_spectators(&self, attempt: Attempt, max: usize) -> Result<()> {
        if max > MAX_SPECTATORS {
            return Err(Error::Oversized);
        }
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        if matches!(state.phase, Phase::Offline | Phase::Stopped) {
            return Err(Error::Phase);
        }
        state.max_spectators = max;
        Ok(())
    }
    pub fn spectator_count(&self, attempt: Attempt) -> Result<usize> {
        let state = self.lock()?;
        state.attempt(attempt)?;
        Ok(state.spectators.iter().filter(|s| s.is_some()).count())
    }
    pub(crate) fn register_reconnect_seat(
        &self,
        attempt: Attempt,
        slot: u8,
        name: Vec<u8>,
        token: [u8; 16],
    ) -> Result<()> {
        let index = usize::from(slot);
        if !(1..SLOTS).contains(&index) || token == [0; 16] {
            return Err(Error::Peer);
        }
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        if !matches!(state.phase, Phase::Lobby | Phase::Starting | Phase::Playing) {
            return Err(Error::Phase);
        }
        state.reconnect_seats[index] = Some(ReconnectSeat {
            name,
            token,
            eliminated: false,
        });
        Ok(())
    }
    pub(crate) fn clear_reconnect_seat(&self, attempt: Attempt, slot: u8) -> Result<()> {
        let index = usize::from(slot);
        if !(1..SLOTS).contains(&index) {
            return Err(Error::Peer);
        }
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        state.reconnect_seats[index] = None;
        Ok(())
    }
    pub fn mark_seat_eliminated(&self, binding: SessionBinding, slot: u8) -> Result<()> {
        let index = usize::from(slot);
        if !(1..SLOTS).contains(&index) {
            return Err(Error::Peer);
        }
        let mut state = self.lock()?;
        state.binding(binding)?;
        if let Some(seat) = &mut state.reconnect_seats[index] {
            seat.eliminated = true;
        }
        Ok(())
    }
    pub fn mark_match_ended(&self, binding: SessionBinding) -> Result<()> {
        let mut state = self.lock()?;
        state.binding(binding)?;
        state.match_ended = true;
        Ok(())
    }
    pub(crate) fn validate_connection(
        &self,
        binding: SessionBinding,
        connection: Connection,
        authority: bool,
    ) -> Result<()> {
        let state = self.lock()?;
        state.binding(binding)?;
        state.attempt(connection.attempt)?;
        if is_spectator_slot(connection.slot) {
            let peer = state.spectators[usize::from(connection.slot) - SLOTS]
                .as_ref()
                .ok_or(Error::Peer)?;
            if peer.identity != connection.identity || authority {
                return Err(Error::Peer);
            }
            return Ok(());
        }
        let slot = usize::from(connection.slot);
        let (identity, role) = match state.peers.get(slot).and_then(Option::as_ref) {
            Some(peer) => (peer.identity, peer.authority),
            // Frames admitted before this connection ended remain its own.
            None => state
                .departed
                .get(slot)
                .copied()
                .flatten()
                .map(|departed| (departed.identity, departed.authority))
                .ok_or(Error::Peer)?,
        };
        if identity != connection.identity || role != authority {
            return Err(Error::Peer);
        }
        Ok(())
    }
    pub fn validate_binding(&self, binding: SessionBinding) -> Result<()> {
        self.lock()?.binding(binding)
    }
    /// Observe transport EOF without waiting for the simulation command gate.
    /// A paused result can keep that gate closed after every remote has left.
    pub fn connections_ended(&self, binding: SessionBinding) -> Result<bool> {
        let state = self.lock()?;
        state.binding(binding)?;
        Ok(state.peers.iter().all(Option::is_none))
    }
    /// Retire only the captured attempt. The adapter must close resources for
    /// that same attempt after return, never whichever connection is current.
    pub fn retire(&self, attempt: Attempt) -> Result<()> {
        let mut state = self.lock()?;
        state.attempt(attempt)?;
        if matches!(state.phase, Phase::Offline | Phase::Stopped) {
            return Err(Error::Phase);
        }
        state.phase = Phase::Stopped;
        state.binding = None;
        state.session = None;
        state.peers = std::array::from_fn(|_| None);
        state.spectators = std::array::from_fn(|_| None);
        state.departed = [None; SLOTS];
        state.reconnect_seats = std::array::from_fn(|_| None);
        state.match_ended = false;
        state.transport = None;
        state.directory.clear();
        Ok(())
    }
    /// Admit authority commits or client lobby requests from adopted connections. Rejected input
    /// changes neither sequence nor lifecycle. No simulation callback runs here.
    /// A deferred consumer must revalidate its Session binding before applying.
    pub fn receive(
        &self,
        connection: Connection,
        binding: Option<SessionBinding>,
        bytes: &[u8],
    ) -> Result<Message> {
        self.lock()?.receive(connection, binding, bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    pub level: u32,
    pub parameter_bits: u32,
    pub difficulty: u8,
    /// Additive byte checksum of the selected map, as the advertisement
    /// publishes it (0x48d8e0). A joining player compares it with its own
    /// copy before validating the rest (0x450a30 kind 4).
    pub map_checksum: u32,
    /// Identity of locally verified scripts/map/parameters, not a file path.
    pub fingerprint: [u8; 32],
}
impl Content {
    fn validate(self) -> Result<()> {
        if self.level == 0
            || self.difficulty > 2
            || self.fingerprint == [0; 32]
            || !f32::from_bits(self.parameter_bits).is_finite()
        {
            return Err(Error::Content);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Human,
    Ai,
    Open,
    Closed,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: RowKind,
    pub token: i8,
    pub ready: bool,
    /// At most 31 non-NUL bytes; preserves the game's localized byte strings.
    pub name: Vec<u8>,
}
impl Row {
    fn validate(&self) -> Result<()> {
        if self.name.len() > 31 || self.name.contains(&0) {
            return Err(Error::Row);
        }
        match self.kind {
            RowKind::Human | RowKind::Ai => {
                // Lobby edits may erase a name; Start checks populated names
                // separately after re-reading the displayed fields.
                if !(0..10).contains(&self.token) {
                    return Err(Error::Row);
                }
            }
            RowKind::Open | RowKind::Closed => {
                if self.token != -1 || self.ready {
                    return Err(Error::Row);
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub content: Content,
    pub seed: u32,
}
/// Authority-committed property transfer, not a client request. `due` is the
/// already stamped Total deadline; consumers must not add the delay again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub category: u8,
    pub owner: u8,
    pub amount: i32,
    pub due: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Chat(chat::Packet),
    /// Admission only: zero session, zero sequence, no payload or chosen role.
    Hello,
    /// Read-only admission: returns metadata without allocating a player peer.
    Probe,
    /// Admission only: the host's nonzero session and assigned client slot.
    /// The authority is always slot zero. Application sequences restart at zero.
    Welcome {
        slot: u8,
    },
    Roster {
        content: Content,
        rows: [Row; SLOTS],
    },
    /// Host metadata and six-row revision; distinct from verified startup content.
    Lobby(lobby::Snapshot),
    LobbyDenied,
    /// Authority-directed lobby removal; the recipient leaves silently after
    /// its current receive pass, as with original immediate command kind 11.
    LobbyRemoved,
    /// Only the adopted client connection identifies the requester.
    LobbyRequest(lobby::Request),
    Start(Start),
    StartReady {
        content: Content,
        standby_port: u16,
    },
    /// Client standby addresses in lobby admission order; never world state.
    Directory {
        entries: Vec<directory::Entry>,
    },
    /// Playing-phase handshake; application sequences restart after admission.
    Resume {
        slot: u8,
        next_enqueued: u64,
        deadline: u32,
    },
    /// Standby handshake: request the old authority's commits from this order.
    ResumeTail {
        from: u64,
    },
    /// Catch-up is complete; requests now target this authority.
    Authority {
        slot: u8,
        deadline: u32,
    },
    /// Link keepalive: ask the other end to answer. The transport consumes
    /// both keepalive messages; they never reach the lobby or the game.
    Ping,
    /// The answer to a ping, or sent unasked while a peer is not reading.
    Pong,
    /// Authority only: sent before closing a client link that stopped
    /// answering, so a dropped client treats its session as lost instead of
    /// promoting itself into a second authority.
    Dropped,
    /// Standby handshake. A survivor says whether it follows this candidate or
    /// has given up on it; a successor sends `follow: false` when its session
    /// is lost.
    ResumeVerdict {
        follow: bool,
    },
    /// The retained prefix cannot repair this survivor (ahead or too far behind).
    ResumeRejected {
        ahead: bool,
    },
    StartCommit,
    StartFailure,
    Transfer(Transfer),
    Barrier {
        sender: u8,
        complete: u8,
    },
    StateSample(synchronization::Sample),
    CommandRequest(commands::Request),
    CommandCommit(commands::Commit),
    /// Original kind8 deadline, following `after` shared commits.
    CommandDeadline {
        after: u64,
        tick: u32,
    },
    /// The authority refused a request no honest peer produces (a row it
    /// does not own, a malformed payload, a serial out of order). The client
    /// leaves the game.
    CommandRejected {
        serial: u64,
        unsupported: bool,
    },
    /// The authority dropped the requester's own request because its target
    /// changed while it was in flight (an ownership or building change in the
    /// 25-tick window). Nothing is applied on any peer; only the requester
    /// hears of it, to release the pending flag its producer set.
    CommandDropped(commands::Request),
    /// One 48-byte player inbox descriptor (size leaf 0x48a350). A client sends
    /// it to the authority (0x450490); the authority forwards it only to the
    /// recipient's peer (0x4e2590). It is not a timed world command.
    PlayerMessage(crate::player_messages::Packet),
    /// Original kind 13 (0x4509c0): a joining player asks the authority for
    /// the named multiplayer map. The adopted connection names the requester.
    MapRequest(Vec<u8>),
    /// Original kind 14 (0x450870): one piece of the requested map file.
    MapChunk(map_transfer::Chunk),
    /// Authority -> client: session-scoped token enabling mid-game reconnect.
    ReconnectToken {
        slot: u8,
        token: [u8; 16],
    },
    /// Admission handshake: disconnected player asks to rejoin an active match.
    ReconnectRequest {
        slot: u8,
        token: [u8; 16],
        name: Vec<u8>,
    },
    /// Admission refusal for a reconnect or spectator join attempt.
    ReconnectRejected {
        reason: snapshot_transfer::RejectReason,
    },
    /// Admission handshake: read-only spectator joins a lobby or active match.
    SpectatorHello {
        name: Vec<u8>,
        release: crate::executable::release::Release,
    },
    /// Admission handshake: host admits spectator at `slot` (`SLOTS..TOTAL_PEERS`).
    SpectatorWelcome {
        slot: u8,
        playing: bool,
    },
    /// Authority -> reconnecting player or spectator: world snapshot metadata.
    ReconnectSnapshot(Box<snapshot_transfer::SnapshotHeader>),
    /// Authority -> reconnecting player or spectator: one chunk of snapshot bytes.
    SnapshotChunk(snapshot_transfer::Chunk),
    /// Admission handshake: host -> client per-connection 16-byte random salt
    /// for password-protected lobbies. Never sent when the host has no password.
    AuthChallenge {
        nonce: [u8; 16],
    },
    /// Admission handshake: client -> host `SHA-256(nonce || password)`.
    AuthResponse {
        digest: [u8; 32],
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub session: [u8; 16],
    pub sequence: u64,
    pub message: Message,
}

#[cfg(any(test, feature = "test-support"))]
pub mod peer_text_test;

#[cfg(test)]
mod wire_robustness_tests;

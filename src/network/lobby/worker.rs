//! UI adapter. The worker performs listen/connect/pump and command sends; the UI
//! uses bounded lobby channels and retains ordered gameplay until it is sent.
//! Synchronization queues directly on the same reliable transport output.
//! Drop retires the captured attempt immediately,
//! so a slow connect completion cannot install into or retire its replacement.
mod ingress;
mod migration;
mod pulse;

/// How long a startup may take. It outlasts the transport's silence limit, so a
/// peer that has gone quiet is dropped and the others start without it.
const START_TIMEOUT: Duration = network::transport::SILENCE_LIMIT.saturating_mul(2);

// Account retained objects and their payload allocations, rather than imposing
// a small frame count. A paused simulation must not hide TCP EOF from migration.
const GAMEPLAY_CAPACITY: usize = 128 * 1024 * 1024;
const SYNCHRONIZATION_CAPACITY: usize = 64 * 1024 * 1024;
use super::{Action, Request, Snapshot};
use crate::engine_wording;
use crate::executable::release::Release;
use crate::network::{self, Attempt, Connection, Message, Owner, SLOTS, transport::Event};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub address: SocketAddr,
    pub session: [u8; 16],
    pub snapshot: Snapshot,
}
#[derive(Clone, Debug)]
pub struct View {
    pub snapshot: Snapshot,
    pub local_peer: u8,
    pub host: bool,
    pub address: SocketAddr,
}
impl View {
    pub fn role(&self) -> super::JoinRole {
        if network::is_spectator_slot(self.local_peer) {
            super::JoinRole::Spectator
        } else {
            super::JoinRole::Player
        }
    }
}
/// Session-scoped credentials minted by the host when a human player joins the
/// lobby, enabling mid-game reconnect while their company/seat still exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconnectCredentials {
    pub address: SocketAddr,
    pub session: [u8; 16],
    pub slot: u8,
    pub token: [u8; 16],
    pub name: Vec<u8>,
}
#[derive(Clone, Debug)]
pub enum Update {
    Prepare(Ticket),
    Validated,
    Probed(Selection),
    Lobby(View),
    /// Normal lobby exit requested by the host, without an error or notice.
    Removed,
    Notice(String),
    /// A player-facing reason this session cannot go on or take a player (the
    /// game versions differ). The player is told in a notice; the host's lobby
    /// stays as it was and a joining player's worker has ended.
    Refused(String),
    /// A probed address could not be reached: the sentence to tell the player.
    /// The probe has ended.
    Unreachable(String),
    /// A step of the map download before a connected start (0x49f1e0).
    Map(MapStatus),
    Failed(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapStatus {
    /// The map was requested; the start waits for its final piece.
    Downloading,
    /// This player's copy differs from the authority's. Answer with
    /// `Handle::download_map`, or leave the session to keep the local copy.
    Overwrite,
    /// Authority only: the requested map is missing, so `empty.lua` was sent.
    AuthorityMissing,
    /// The received map could not be written into this player's map folder.
    WriteFailed,
}
/// The joining player's side of the map check at Start (0x450a30 kind 4).
enum MapState {
    Idle,
    Prompt,
    Downloading,
    Failed,
}
/// Frozen admitted lobby and the authority seed. Only the worker mints this.
#[derive(Clone, Debug)]
pub struct Ticket {
    pub view: View,
    pub seed: u32,
    pub expected: Option<network::Content>,
}
enum Command {
    #[cfg(test)]
    FlushGameplay(mpsc::Sender<()>),
    /// Hold the worker as a stopped process would.
    #[cfg(test)]
    Pause(Box<dyn FnOnce() + Send>),
    Chat(Vec<u8>, Option<network::chat::Recipients>),
    Gameplay(network::SessionBinding, Option<Connection>, Box<Message>),
    /// An authority player message for the peer that owns its recipient.
    GameplayPeer(network::SessionBinding, u8, Box<Message>),
    /// Authority only: send a deterministic world snapshot + chunks on the
    /// ordered gameplay stream before enabling live turn broadcasts to that peer.
    Snapshot(
        network::SessionBinding,
        Box<(
            Connection,
            network::snapshot_transfer::SnapshotHeader,
            Vec<u8>,
        )>,
    ),
    Authority(network::SessionBinding, u8),
    Stage(Box<dyn FnOnce() -> Result<network::Content, String> + Send>),
    Edit(Action),
    Name(Vec<u8>),
    Start(Option<Vec<u8>>),
    Prepared(std::result::Result<network::Content, String>),
    DownloadMap,
}
pub enum Open {
    Host {
        address: SocketAddr,
        snapshot: Snapshot,
        token_names: [Vec<u8>; 10],
    },
    Probe(SocketAddr),
    Join {
        selection: Selection,
        name: Vec<u8>,
        token: i8,
        /// The original release this player runs.
        release: Release,
    },
    /// Reconnect a previously admitted human player to an active match.
    Reconnect(ReconnectCredentials),
    /// Join an open lobby or in-progress match as a read-only spectator.
    Spectate {
        address: SocketAddr,
        name: Vec<u8>,
        release: Release,
    },
    /// Wrap any `Host`, `Join`, or `Spectate` request with an optional server
    /// password. Plaintext passwords never travel over the wire (salted SHA-256).
    Authenticated {
        open: Box<Open>,
        password: Vec<u8>,
    },
}
impl Open {
    /// Attach an optional server password to a `Host`, `Join`, or `Spectate`
    /// open request. An empty password leaves the request passwordless.
    pub fn with_password(self, password: impl Into<Vec<u8>>) -> Self {
        let password = password.into();
        if password.is_empty() {
            self
        } else {
            Self::Authenticated {
                open: Box::new(self),
                password,
            }
        }
    }
    /// Unwrap any `Authenticated` wrapper into `(inner, password)`.
    fn into_parts(self) -> (Self, Option<Vec<u8>>) {
        let mut current = self;
        let mut password = None;
        while let Self::Authenticated { open, password: pw } = current {
            if !pw.is_empty() && password.is_none() {
                password = Some(pw);
            }
            current = *open;
        }
        (current, password)
    }
    /// Role requested by this `Open` action.
    pub fn role(&self) -> super::JoinRole {
        match self {
            Self::Spectate { .. } => super::JoinRole::Spectator,
            Self::Authenticated { open, .. } => open.role(),
            _ => super::JoinRole::Player,
        }
    }
    /// Construct a join request for either `JoinRole::Player` or `JoinRole::Spectator`.
    pub fn join_with_role(
        selection: Selection,
        name: Vec<u8>,
        token: i8,
        release: Release,
        role: super::JoinRole,
    ) -> Self {
        match role {
            super::JoinRole::Player => Self::Join {
                selection,
                name,
                token,
                release,
            },
            super::JoinRole::Spectator => Self::Spectate {
                address: selection.address,
                name,
                release,
            },
        }
    }
}
pub struct Cancellation {
    owner: &'static Owner,
    attempt: Attempt,
    cancel: std::sync::Arc<AtomicBool>,
}
impl Cancellation {
    pub fn cancel(self) {
        self.cancel.store(true, Ordering::Relaxed);
        retire(self.owner, self.attempt);
    }
}
/// A peer that stopped answering: either still connected and waited on, or
/// dropped once the transport's silence limit elapsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SilentPeer {
    pub name: Vec<u8>,
    /// It was the host (the authority) of the shared game.
    pub was_host: bool,
}
/// Why this peer's own playing session was lost (as opposed to leaving
/// explicitly). Set alongside `host_lost` so the frontend can tell the player
/// what happened instead of returning silently to the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionLost {
    /// The authority gave up on this client after it stopped answering
    /// (`Message::Dropped`).
    Dropped,
    /// This peer's own clock stalled near the silence limit and its links to
    /// the other humans ended (a thawed host whose clients dropped it, or a
    /// thawed client whose link ended without surviving peers).
    Stalled,
    /// A host migration completed without this peer while it was not
    /// responding.
    Replaced,
}
pub struct Handle {
    chat: std::sync::Arc<std::sync::Mutex<network::chat::Display>>,
    owner: &'static Owner,
    attempt: Attempt,
    role: super::JoinRole,
    cancel: std::sync::Arc<AtomicBool>,
    commands: SyncSender<Command>,
    gameplay_commands: ingress::Sender<Command>,
    updates: Receiver<Update>,
    gameplay: ingress::Receiver<network::commands::Gameplay>,
    synchronization: ingress::Receiver<network::synchronization::Ingress>,
    snapshot_rx: Receiver<network::snapshot_transfer::CompletedSnapshot>,
    reconnect_credentials: std::sync::Arc<std::sync::Mutex<Option<ReconnectCredentials>>>,
    rejected: std::sync::Arc<std::sync::Mutex<Option<network::snapshot_transfer::RejectReason>>>,
    host_lost: std::sync::Arc<AtomicBool>,
    session_lost: std::sync::Arc<std::sync::Mutex<Option<SessionLost>>>,
    silent: std::sync::Arc<std::sync::Mutex<Option<SilentPeer>>>,
    waiting: std::sync::Arc<std::sync::Mutex<Option<SilentPeer>>>,
    failure: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}
impl Handle {
    pub fn open(open: Open) -> Result<Self, String> {
        Self::spawn(network::process(), open, None)
    }
    /// Open with this player's scripts folder, whose `MAPS` folder serves map
    /// requests as the authority and receives a missing map as a client.
    pub fn open_with_scripts(open: Open, scripts: PathBuf) -> Result<Self, String> {
        Self::spawn(network::process(), open, Some(scripts))
    }
    /// Open on a transport owner of its own rather than the process owner,
    /// so several peers can share one process (in-process soak tests). Each
    /// call leaks one small owner. LAN discovery is disabled so isolated hosts
    /// never bind the global discovery port or receive unsolicited LAN probes.
    pub fn open_isolated(open: Open, scripts: Option<PathBuf>) -> Result<Self, String> {
        let owner = Owner::new().map_err(|e| e.to_string())?;
        Self::spawn_configured(
            Box::leak(Box::new(owner)),
            open,
            Duration::from_secs(3),
            scripts,
            Discovery::Disabled,
        )
    }
    /// Keep a simulated process transport owner across successive test cities.
    #[cfg(any(test, feature = "test-support"))]
    pub fn open_on_owner(owner: &'static Owner, open: Open) -> Result<Self, String> {
        Self::spawn_configured(
            owner,
            open,
            Duration::from_secs(3),
            None,
            Discovery::Disabled,
        )
    }
    fn spawn(owner: &'static Owner, open: Open, scripts: Option<PathBuf>) -> Result<Self, String> {
        Self::spawn_configured(
            owner,
            open,
            Duration::from_secs(3),
            scripts,
            Discovery::Default,
        )
    }
    #[cfg(test)]
    fn spawn_with_timeout(
        owner: &'static Owner,
        open: Open,
        network_timeout: Duration,
        scripts: Option<PathBuf>,
    ) -> Result<Self, String> {
        Self::spawn_configured(owner, open, network_timeout, scripts, Discovery::Disabled)
    }
    /// An ephemeral loopback responder keeps parallel integration tests isolated.
    #[cfg(any(test, feature = "test-support"))]
    pub fn open_isolated_with_discovery(
        open: Open,
        responder: network::discovery::Responder,
    ) -> Result<Self, String> {
        let owner = Owner::new().map_err(|e| e.to_string())?;
        Self::spawn_configured(
            Box::leak(Box::new(owner)),
            open,
            Duration::from_secs(3),
            None,
            Discovery::Custom(responder),
        )
    }
    fn spawn_configured(
        owner: &'static Owner,
        open: Open,
        network_timeout: Duration,
        scripts: Option<PathBuf>,
        discovery: Discovery,
    ) -> Result<Self, String> {
        let role = open.role();
        let chat = std::sync::Arc::new(std::sync::Mutex::new(network::chat::Display::new()));
        let worker_chat = chat.clone();
        let attempt = owner.begin().map_err(|e| e.to_string())?;
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let reconnect_credentials = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_reconnect_credentials = reconnect_credentials.clone();
        let rejected = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_rejected = rejected.clone();
        let host_lost = std::sync::Arc::new(AtomicBool::new(false));
        let worker_host_lost = host_lost.clone();
        let session_lost = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_session_lost = session_lost.clone();
        let silent = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_silent = silent.clone();
        let waiting = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_waiting = waiting.clone();
        let failure = std::sync::Arc::new(std::sync::Mutex::new(None));
        let worker_failure = failure.clone();
        let (commands, actions) = mpsc::sync_channel(32);
        let (publish, updates) = mpsc::sync_channel(16);
        let (snapshot_tx, snapshot_rx) = mpsc::sync_channel(1);
        let (gameplay_commands, outgoing) = ingress::channel(GAMEPLAY_CAPACITY);
        let (gameplay_tx, gameplay) = ingress::channel(GAMEPLAY_CAPACITY);
        let (synchronization_tx, synchronization) = ingress::channel(SYNCHRONIZATION_CAPACITY);
        if let Err(error) = thread::Builder::new()
            .name("multiplayer lobby".into())
            .spawn(move || {
                let _retire = Retirement { owner, attempt };
                if let Err(error) = run(
                    owner,
                    attempt,
                    open,
                    Commands { actions, outgoing },
                    Publications {
                        lobby: &publish,
                        gameplay: &gameplay_tx,
                        synchronization: &synchronization_tx,
                        snapshot_tx: &snapshot_tx,
                        reconnect_credentials: &worker_reconnect_credentials,
                        rejected: &worker_rejected,
                        chat: &worker_chat,
                        host_lost: &worker_host_lost,
                        session_lost: &worker_session_lost,
                        silent: &worker_silent,
                        waiting: &worker_waiting,
                    },
                    &stopped,
                    Local {
                        network_timeout,
                        scripts: scripts.as_deref(),
                        discovery,
                    },
                ) {
                    if let Ok(mut failure) = worker_failure.lock() {
                        *failure = Some(error.clone());
                    }
                    // Bounded error delivery also remains off the UI thread.
                    while !stopped.load(Ordering::Relaxed) {
                        match publish.try_send(Update::Failed(error.clone())) {
                            Err(TrySendError::Full(_)) => thread::sleep(Duration::from_millis(10)),
                            _ => break,
                        }
                    }
                }
            })
        {
            retire(owner, attempt);
            return Err(error.to_string());
        }
        Ok(Self {
            chat,
            owner,
            attempt,
            role,
            cancel,
            commands,
            gameplay_commands,
            updates,
            gameplay,
            synchronization,
            snapshot_rx,
            reconnect_credentials,
            rejected,
            host_lost,
            session_lost,
            silent,
            waiting,
            failure,
        })
    }
    pub fn role(&self) -> super::JoinRole {
        self.role
    }
    /// Session-scoped credentials enabling mid-game reconnect after lobby admission.
    pub fn reconnect_credentials(&self) -> Option<ReconnectCredentials> {
        self.reconnect_credentials
            .lock()
            .ok()
            .and_then(|creds| creds.clone())
    }
    /// Structured rejection reason when a reconnect or spectator join was refused.
    pub fn rejected_reason(&self) -> Option<network::snapshot_transfer::RejectReason> {
        self.rejected.lock().ok().and_then(|reason| *reason)
    }
    /// Receive the assembled, SHA-256 verified world snapshot for a reconnecting
    /// player or spectator.
    pub fn poll_snapshot(&self) -> Option<network::snapshot_transfer::CompletedSnapshot> {
        self.snapshot_rx.try_recv().ok()
    }
    /// Configure the maximum number of simultaneous read-only spectators (0..=MAX_SPECTATORS).
    pub fn set_max_spectators(&self, max: usize) -> Result<(), String> {
        self.owner
            .set_max_spectators(self.attempt, max)
            .map_err(|e| e.to_string())
    }
    /// Number of currently connected read-only spectators on this host.
    pub fn spectator_count(&self) -> Result<usize, String> {
        self.owner
            .spectator_count(self.attempt)
            .map_err(|e| e.to_string())
    }
    /// Mark a player's seat as eliminated so later reconnect attempts fail closed.
    pub fn mark_seat_eliminated(
        &self,
        binding: network::SessionBinding,
        slot: u8,
    ) -> Result<(), String> {
        self.owner
            .mark_seat_eliminated(binding, slot)
            .map_err(|e| e.to_string())
    }
    /// Mark the active match as ended so later reconnect/spectate attempts fail closed.
    pub fn mark_match_ended(&self, binding: network::SessionBinding) -> Result<(), String> {
        self.owner
            .mark_match_ended(binding)
            .map_err(|e| e.to_string())
    }
    /// Reject and close one adopted connection on the next pump.
    pub fn reject_connection(&self, connection: Connection) -> Result<(), String> {
        self.owner.reject(connection).map_err(|e| e.to_string())
    }
    /// Authority only: queue a clean-tick world snapshot + chunks on the ordered
    /// gameplay stream ahead of subsequent commits and deadlines.
    pub fn send_snapshot(
        &self,
        binding: network::SessionBinding,
        connection: Connection,
        header: network::snapshot_transfer::SnapshotHeader,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        self.validate_binding(binding)?;
        self.gameplay_commands
            .send(Command::Snapshot(
                binding,
                Box::new((connection, header, bytes)),
            ))
            .map_err(|_| "Gameplay worker queue is full or closed".into())
    }
    /// The latest peer dropped for silence, if any: the player was not told by
    /// the game itself why they are gone.
    pub fn silent_peer(&self) -> Option<SilentPeer> {
        self.silent.lock().ok().and_then(|silent| silent.clone())
    }
    /// A currently connected peer that has gone unanswered past the waiting
    /// notice delay, cleared as soon as it answers again or disconnects.
    pub fn waiting_peer(&self) -> Option<SilentPeer> {
        self.waiting.lock().ok().and_then(|waiting| waiting.clone())
    }
    /// The playing transport ended through an explicit leave or unrecoverable
    /// authority loss. A successful promotion or resume keeps the city connected.
    pub fn host_lost(&self) -> bool {
        self.host_lost.load(Ordering::Relaxed)
    }
    /// Why this peer's own playing session ended without an explicit leave, if
    /// known (dropped by the authority, woke from a silence-length stall, or
    /// replaced during migration).
    pub fn session_lost(&self) -> Option<SessionLost> {
        self.session_lost.lock().ok().and_then(|lost| *lost)
    }
    /// The retained chat lines, named and coloured from the current admitted roster.
    /// `None` until this peer is admitted.
    pub fn chat_view(&self) -> Option<network::chat::View> {
        self.chat.lock().ok()?.view()
    }
    /// The latest admitted lobby snapshot known to this worker, if any.
    pub fn lobby_snapshot(&self) -> Option<Snapshot> {
        self.chat.lock().ok()?.snapshot.clone()
    }
    /// Submits one chat line: group delivery with `None` (lobby), or the selected
    /// recipients (in-game Chat panel). Returns false, sending and echoing nothing, for
    /// empty text or a selection with no recipient other than this player. Otherwise the
    /// worker sends it and appends the one local echo. A full command queue also
    /// returns false.
    pub fn submit_chat(
        &self,
        text: Vec<u8>,
        recipients: Option<network::chat::Recipients>,
    ) -> Result<bool, String> {
        self.validate()?;
        if self.role == super::JoinRole::Spectator {
            return Ok(false);
        }
        let view = self.chat_view().ok_or("Chat has no admitted lobby")?;
        let local = view
            .snapshot
            .local_row(view.local_peer)
            .ok_or("Chat sender absent")?;
        if text.is_empty() || recipients.is_some_and(|r| r.mask(local) == 0) {
            return Ok(false);
        }
        if text.len() > network::chat::Packet::MAX_TEXT || text.contains(&0) {
            return Err("Chat text is too long".into());
        }
        match self.commands.try_send(Command::Chat(text, recipients)) {
            Ok(()) => Ok(true),
            // A full queue drops the line; with no echo the sender sees it was not sent.
            Err(TrySendError::Full(_)) => Ok(false),
            Err(TrySendError::Disconnected(_)) => Err("Chat worker stopped".into()),
        }
    }
    /// One interface tick of the chat display countdown (0x452110).
    pub fn tick_chat(&self) {
        if let Ok(mut chat) = self.chat.lock() {
            chat.ring.tick452110();
        }
    }
    /// Answer the overwrite prompt with yes: request the authority's map
    /// and show the downloading status (0x49f130 answer 0).
    pub fn download_map(&self) -> Result<(), String> {
        self.commands
            .try_send(Command::DownloadMap)
            .map_err(|_| "Lobby is busy; try again.".into())
    }
    /// Publish a local name through the same owned-row request as a remote peer.
    pub fn rename(&self, name: Vec<u8>) -> Result<(), String> {
        Request::Name { name: name.clone() }
            .validate()
            .map_err(|e| e.to_string())?;
        self.commands
            .try_send(Command::Name(name))
            .map_err(|e| e.to_string())
    }
    /// Start re-reads the host's displayed name, including an unpublished
    /// draft. A refused Start retains that local value without broadcasting it.
    pub fn start_with_name(&self, name: Option<Vec<u8>>) -> Result<(), String> {
        if let Some(name) = &name {
            Request::Name { name: name.clone() }
                .validate()
                .map_err(|e| e.to_string())?;
        }
        self.commands
            .try_send(Command::Start(name))
            .map_err(|_| "Lobby is busy; try again.".into())
    }
    pub fn action(&self, action: Action) -> Result<(), String> {
        self.commands
            .try_send(Command::Edit(action))
            .map_err(|_| "Lobby is busy; try again.".into())
    }
    pub fn cancellation(&self) -> Cancellation {
        Cancellation {
            owner: self.owner,
            attempt: self.attempt,
            cancel: self.cancel.clone(),
        }
    }
    pub fn validate_binding(&self, binding: network::SessionBinding) -> Result<(), String> {
        if let Some(error) = self
            .failure
            .lock()
            .map_err(|_| "Gameplay failure lock poisoned")?
            .as_ref()
        {
            return Err(error.clone());
        }
        self.owner
            .validate_binding(binding)
            .map_err(|e| e.to_string())
    }
    /// Staging and all peer waits stay on this worker. UI only polls updates.
    pub fn stage(
        &self,
        stage: impl FnOnce() -> Result<network::Content, String> + Send + 'static,
    ) -> Result<(), String> {
        self.commands
            .try_send(Command::Stage(Box::new(stage)))
            .map_err(|_| "Startup worker is busy".into())
    }
    pub fn prepared(
        &self,
        content: std::result::Result<network::Content, String>,
    ) -> Result<(), String> {
        self.commands
            .try_send(Command::Prepared(content))
            .map_err(|_| "Startup worker is busy".into())
    }
    pub fn bind_world(&self, world: u64) -> Result<network::SessionBinding, String> {
        let mut chat = self.chat.lock().map_err(|_| "Chat lock poisoned")?;
        let binding = self
            .owner
            .bind_world(self.attempt, world)
            .map_err(|e| e.to_string())?;
        // The new-city reset (0x4b9d40 -> 0x452060) empties the retained
        // lobby display on every peer. Repaints and authority handoffs keep it.
        chat.ring.reset452060();
        Ok(binding)
    }
    pub fn validate(&self) -> Result<(), String> {
        self.owner
            .lock()
            .and_then(|s| {
                s.attempt(self.attempt)?;
                if matches!(s.phase, network::Phase::Offline | network::Phase::Stopped) {
                    return Err(network::Error::Phase);
                }
                Ok(())
            })
            .map_err(|e| e.to_string())
    }
    pub fn gameplay_owner(&self) -> &Owner {
        self.owner
    }
    /// Update routing after authority migration, ordered before subsequent
    /// gameplay sends on this channel. Transport reconnection is separate.
    pub fn set_authority(&self, binding: network::SessionBinding, peer: u8) -> Result<(), String> {
        self.validate_binding(binding)?;
        if usize::from(peer) >= SLOTS {
            return Err(network::Error::Peer.to_string());
        }
        self.gameplay_commands
            .send(Command::Authority(binding, peer))
            .map_err(|_| "Gameplay worker queue is full or closed".into())
    }
    pub fn poll_gameplay(&self) -> Option<network::commands::Gameplay> {
        self.gameplay.try_recv().ok()
    }
    /// Send on the same ordered worker channel as all prior commits. `None`
    /// broadcasts from the host, or sends to the authority on a client.
    pub fn send_gameplay(
        &self,
        binding: network::SessionBinding,
        target: Option<Connection>,
        message: Message,
    ) -> Result<(), String> {
        if self.try_send_gameplay(binding, target, message)? {
            Ok(())
        } else {
            Err("Gameplay worker queue is full or closed".into())
        }
    }
    /// A full outgoing queue can be retried without changing command order.
    /// A closed worker or invalid binding remains a fatal transport error.
    pub(crate) fn try_send_gameplay(
        &self,
        binding: network::SessionBinding,
        target: Option<Connection>,
        message: Message,
    ) -> Result<bool, String> {
        self.validate_binding(binding)?;
        if self.role == super::JoinRole::Spectator {
            return Err(network::Error::Peer.to_string());
        }
        if !matches!(
            message,
            Message::CommandRequest(_)
                | Message::CommandCommit(_)
                | Message::CommandDeadline { .. }
                | Message::CommandRejected { .. }
                | Message::CommandDropped(_)
                | Message::PlayerMessage(_)
        ) {
            return Err(network::Error::Unsupported.to_string());
        }
        match self
            .gameplay_commands
            .send(Command::Gameplay(binding, target, Box::new(message)))
        {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => Ok(false),
            Err(TrySendError::Disconnected(_)) => {
                Err("Gameplay worker queue is full or closed".into())
            }
        }
    }
    /// Authority only: send a player message to one admitted peer slot, on the
    /// same ordered channel as the commits (0x4e2590 directed forward).
    pub fn send_player_message_to_peer(
        &self,
        binding: network::SessionBinding,
        peer: u8,
        packet: crate::player_messages::Packet,
    ) -> Result<(), String> {
        self.validate_binding(binding)?;
        self.gameplay_commands
            .send(Command::GameplayPeer(
                binding,
                peer,
                Box::new(Message::PlayerMessage(packet)),
            ))
            .map_err(|_| "Gameplay worker queue is full or closed".into())
    }
    pub fn poll_synchronization(&self) -> Option<network::synchronization::Ingress> {
        self.synchronization.try_recv().ok()
    }
    /// Retain synchronization frames behind the transport write window.
    /// Owner::send_reliable only queues bytes under its lock;
    /// socket I/O and receive/loss maintenance remain on the worker thread.
    pub fn send_synchronization(
        &self,
        binding: network::SessionBinding,
        target: Option<u8>,
        message: Message,
    ) -> Result<bool, String> {
        if !matches!(message, Message::Barrier { .. } | Message::StateSample(_)) {
            return Err(network::Error::Tag.to_string());
        }
        let destinations = {
            let state = self.owner.lock().map_err(|e| e.to_string())?;
            state.binding(binding).map_err(|e| e.to_string())?;
            state
                .peers
                .iter()
                .enumerate()
                .filter_map(|(slot, peer)| {
                    let peer = peer.as_ref()?;
                    if target.is_some_and(|target| usize::from(target) != slot) {
                        return None;
                    }
                    Some(Connection {
                        attempt: self.attempt,
                        slot: slot as u8,
                        identity: peer.identity,
                    })
                })
                .collect::<Vec<_>>()
        };
        if target.is_some() && destinations.is_empty() {
            return Ok(false);
        }
        // A link can close between reading the peer table and sending. Like
        // 0x450210 ignoring a failed send to a departed player, that peer just
        // isn't sent to (and isn't waited for); it isn't a session failure.
        let mut sent = true;
        for connection in destinations {
            match self.owner.send_reliable(connection, message.clone()) {
                Ok(()) => (),
                Err(network::transport::Error::Protocol(network::Error::Peer)) => sent = false,
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(sent)
    }
    pub fn poll(&self) -> Option<Update> {
        self.updates.try_recv().ok()
    }
    /// A playing client leaves its authority: the worker ends this transport,
    /// so the authority sees the connection end and removes the client's
    /// players (0x450670), and the connected city returns to the menu through
    /// the same path as a lost host once it reaches its granted ceiling.
    pub fn leave(&self) {
        self.host_lost.store(true, Ordering::Relaxed);
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        retire(self.owner, self.attempt);
    }
}
/// Keep the attempt's transport valid until its Handle is dropped.
fn wait_for_drop(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(10));
    }
}
struct Retirement {
    owner: &'static Owner,
    attempt: Attempt,
}
impl Drop for Retirement {
    fn drop(&mut self) {
        retire(self.owner, self.attempt);
    }
}
// The handle, cancellation and worker guard can all retire the same attempt.
// Already stopped/replaced attempts need no action; other failures must remain
// visible even when Drop has no caller to receive a Result.
fn retire(owner: &Owner, attempt: Attempt) {
    match owner.retire(attempt) {
        Ok(()) | Err(network::Error::Phase | network::Error::StaleAttempt) => (),
        Err(error) => eprintln!("Cannot retire multiplayer attempt: {error}"),
    }
}
fn session(owner: &Owner, attempt: Attempt) -> Result<[u8; 16], String> {
    let state = owner.lock().map_err(|e| e.to_string())?;
    state.attempt(attempt).map_err(|e| e.to_string())?;
    state.session.ok_or_else(|| "Session has closed.".into())
}
struct ClearWaiting<'a>(&'a std::sync::Mutex<Option<SilentPeer>>);
impl Drop for ClearWaiting<'_> {
    fn drop(&mut self) {
        if let Ok(mut waiting) = self.0.lock() {
            *waiting = None;
        }
    }
}
/// Record why this peer lost the shared session, mark the session lost, clear
/// any waiting banner, and hold the attempt's transport open until the city
/// drops its Handle.
fn lose_session(
    host_lost: &AtomicBool,
    session_lost: &std::sync::Mutex<Option<SessionLost>>,
    waiting: &std::sync::Mutex<Option<SilentPeer>>,
    reason: SessionLost,
    cancel: &AtomicBool,
) {
    if let Ok(mut lost) = session_lost.lock() {
        *lost = Some(reason);
    }
    if let Ok(mut waiting) = waiting.lock() {
        *waiting = None;
    }
    host_lost.store(true, Ordering::Relaxed);
    wait_for_drop(cancel);
}
struct Publications<'a> {
    lobby: &'a SyncSender<Update>,
    gameplay: &'a ingress::Sender<network::commands::Gameplay>,
    synchronization: &'a ingress::Sender<network::synchronization::Ingress>,
    snapshot_tx: &'a SyncSender<network::snapshot_transfer::CompletedSnapshot>,
    reconnect_credentials: &'a std::sync::Mutex<Option<ReconnectCredentials>>,
    rejected: &'a std::sync::Mutex<Option<network::snapshot_transfer::RejectReason>>,
    chat: &'a std::sync::Mutex<network::chat::Display>,
    host_lost: &'a AtomicBool,
    session_lost: &'a std::sync::Mutex<Option<SessionLost>>,
    silent: &'a std::sync::Mutex<Option<SilentPeer>>,
    waiting: &'a std::sync::Mutex<Option<SilentPeer>>,
}
enum Discovery {
    /// Bind the default LAN discovery port (`0.0.0.0:DISCOVERY_PORT`).
    Default,
    /// Do not bind a LAN discovery responder (for isolated hosts).
    Disabled,
    /// Use an explicit responder (e.g. ephemeral loopback in discovery tests).
    #[cfg(any(test, feature = "test-support"))]
    Custom(network::discovery::Responder),
}
/// This peer's own limits and files.
struct Local<'a> {
    network_timeout: Duration,
    discovery: Discovery,
    /// The scripts folder whose `MAPS` serves or receives a map download.
    scripts: Option<&'a Path>,
}
struct Commands {
    actions: Receiver<Command>,
    outgoing: ingress::Receiver<Command>,
}
/// Shared by Open::Probe and LAN enumeration; UDP never supplies session data.
pub(crate) fn probe_selection(address: SocketAddr, timeout: Duration) -> Result<Selection, String> {
    let (session, snapshot) =
        network::transport::probe(address, timeout).map_err(|e| e.to_string())?;
    Ok(Selection {
        address,
        session,
        snapshot,
    })
}
fn run(
    owner: &Owner,
    attempt: Attempt,
    open: Open,
    commands: Commands,
    publications: Publications<'_>,
    cancel: &AtomicBool,
    local: Local<'_>,
) -> Result<(), String> {
    let Commands { actions, outgoing } = commands;
    let Publications {
        lobby: publish,
        gameplay,
        synchronization,
        snapshot_tx,
        reconnect_credentials,
        rejected,
        chat,
        host_lost,
        session_lost,
        silent,
        waiting,
    } = publications;
    let _clear_waiting = ClearWaiting(waiting);
    let mut published_waiting: Option<SilentPeer> = None;
    let Local {
        network_timeout,
        scripts,
        discovery,
    } = local;
    let (open, password) = open.into_parts();
    if let Open::Probe(address) = &open {
        match network::transport::probe(*address, network_timeout) {
            Ok((session, snapshot)) => {
                if !cancel.load(Ordering::Relaxed) {
                    publish
                        .try_send(Update::Probed(Selection {
                            address: *address,
                            session,
                            snapshot,
                        }))
                        .map_err(|_| "Probe receiver closed".to_string())?;
                }
            }
            Err(error) => {
                eprintln!("Probe of {address} failed: {error}");
                deliver(
                    publish,
                    cancel,
                    Update::Unreachable(engine_wording::unreachable_notice(
                        *address,
                        unreachable_reason(error),
                        network_timeout.as_secs(),
                    )),
                );
            }
        }
        return Ok(());
    }
    let (mut host, address) = match &open {
        Open::Host { address, .. } => (true, *address),
        Open::Probe(address) => (false, *address),
        Open::Join { selection, .. } => (false, selection.address),
        Open::Reconnect(creds) => (false, creds.address),
        Open::Spectate { address, .. } => (false, *address),
        Open::Authenticated { .. } => unreachable!("unwrapped by into_parts"),
    };
    let address = match &open {
        Open::Host { address, .. } => {
            let mut id = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
                .to_le_bytes();
            // Process-local attempt identity also separates rapid rehosting.
            for (i, b) in attempt.number.to_le_bytes().iter().enumerate() {
                id[i] ^= b;
            }
            owner
                .listen_with_password(attempt, *address, id, password)
                .map_err(|e| e.to_string())?
        }
        Open::Reconnect(creds) => {
            owner
                .connect_reconnect(
                    attempt,
                    creds.address,
                    creds.session,
                    creds.slot,
                    creds.token,
                    creds.name.clone(),
                    network_timeout,
                )
                .map_err(|e| e.to_string())?;
            creds.address
        }
        Open::Spectate {
            address,
            name,
            release,
        } => {
            owner
                .connect_spectator_with_password(
                    attempt,
                    *address,
                    name.clone(),
                    *release,
                    network_timeout,
                    password,
                )
                .map_err(|e| e.to_string())?;
            *address
        }
        _ => {
            // STRUCTURAL GUARANTEE: run is invoked only inside thread::spawn above.
            match password {
                Some(pw) => owner
                    .connect_with_password(attempt, address, network_timeout, Some(pw))
                    .map_err(|e| e.to_string())?,
                None => owner
                    .connect(attempt, address, network_timeout)
                    .map_err(|e| e.to_string())?,
            }
            address
        }
    };
    let mut snapshot = match &open {
        Open::Host { snapshot, .. } => {
            let mut snapshot = snapshot.clone();
            if let Some(scripts) = scripts {
                let name =
                    std::str::from_utf8(&snapshot.settings.map).map_err(|e| e.to_string())?;
                snapshot.settings.map_checksum =
                    crate::skirmish_maps::local_checksum(scripts, name)?.unwrap_or(0);
            }
            Some(snapshot)
        }
        _ => None,
    };
    if let Some(snapshot) = &snapshot {
        owner
            .advertise(attempt, snapshot.clone())
            .map_err(|e| e.to_string())?;
    }
    let discovery = if host {
        match discovery {
            Discovery::Default => match network::discovery::Responder::bind(
                (std::net::Ipv4Addr::UNSPECIFIED, network::DISCOVERY_PORT).into(),
            ) {
                Ok(responder) => Some(responder),
                Err(error) => {
                    eprintln!("LAN discovery unavailable: {error}");
                    None
                }
            },
            Discovery::Disabled => None,
            #[cfg(any(test, feature = "test-support"))]
            Discovery::Custom(responder) => Some(responder),
        }
    } else {
        None
    };
    let mut peers: [Option<Connection>; SLOTS] = [None; SLOTS];
    let mut spectators: [Option<Connection>; network::MAX_SPECTATORS] =
        [None; network::MAX_SPECTATORS];
    let mut spectator_synced = [false; network::MAX_SPECTATORS];
    let mut spectator_sent_revisions = [None; network::MAX_SPECTATORS];
    let mut synced_players = [false; SLOTS];
    let mut reconnect_tokens: [Option<[u8; 16]>; SLOTS] = [None; SLOTS];
    // Peers refused a seat. They are told why first, then disconnected on the
    // following pass, once the refusal has left on the wire.
    let mut refused: Vec<Connection> = Vec::new();
    let mut snapshot_receiver: Option<network::snapshot_transfer::Receiver> = None;
    let mut notified_lobby_spectators = false;
    // Admitted peers whose connection ended; sends to them are dropped, as
    // the original ignores a failed directed send.
    let mut departed = [false; SLOTS];
    // Startup has no world binding yet. Retain losses until construction binds
    // one, then use the ordinary play-time status/removal path (0x450670).
    let mut losses = Vec::new();
    let mut sent_revisions = [None; SLOTS];
    let mut local_peer = 0;
    let mut authority = 0;
    let mut requested_join = false;
    let mut admitted = host;
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut pending = snapshot.clone().map(|snapshot| {
        Update::Lobby(View {
            snapshot,
            local_peer,
            host,
            address,
        })
    });
    let mut starting: Option<Ticket> = None;
    let mut prepared = false;
    let mut ready = [false; SLOTS];
    let mut admission_ranks = [None; SLOTS];
    let mut next_rank = 0u64;
    let mut standby_addresses = [None; SLOTS];
    let mut directory_received = false;
    let mut stream = migration::History::default();
    let mut committed = false;
    // New-peer synchronization stays unread until the Session has drained
    // old-host synchronization as a client and acknowledged promotion.
    let mut promoting = false;
    let mut start_deadline = None;
    let mut map = MapState::Idle;
    let mut uploads: Vec<(Connection, network::map_transfer::Source)> = Vec::new();
    while !cancel.load(Ordering::Relaxed) {
        pulse::beat();
        if start_deadline.is_some_and(|d| !committed && Instant::now() > d) {
            return Err("Timed out validating connected startup content.".into());
        }
        if !admitted && snapshot_receiver.is_none() && Instant::now() > deadline {
            return Err("Timed out waiting for session information or lobby admission.".into());
        }
        if let Some(discovery) = &discovery {
            discovery.poll(owner.phase().map_err(|e| e.to_string())?, address.port());
        }
        let mut changed = false;
        let (binding, constructing, silence_limit) = {
            let state = owner.lock().map_err(|e| e.to_string())?;
            state.attempt(attempt).map_err(|e| e.to_string())?;
            (
                state.binding,
                committed && state.phase == network::Phase::Starting,
                state
                    .transport
                    .as_ref()
                    .map_or(network::transport::SILENCE_LIMIT, |t| t.silence_limit),
            )
        };
        let silence_stall = pulse::silence_threshold(silence_limit);
        let stall_recent = Duration::from_secs(15).min(silence_limit);
        if host
            && !notified_lobby_spectators
            && let Some(binding) = binding
        {
            notified_lobby_spectators = true;
            for (idx, connection) in spectators.iter().enumerate() {
                if let Some(connection) = *connection
                    && !spectator_synced[idx]
                {
                    gameplay
                        .send(network::commands::Gameplay::SnapshotNeeded {
                            binding,
                            connection,
                        })
                        .map_err(|_| "Gameplay ingress queue is closed".to_string())?;
                }
            }
        }
        // Preserve unread TCP ingress while this process constructs its world.
        // No committed gameplay message may be consumed with an absent binding.
        let events = if constructing || promoting {
            owner.flush(attempt).map_err(|e| e.to_string())?;
            Vec::new()
        } else {
            owner.pump(attempt, binding).map_err(|e| e.to_string())?
        };
        for connection in std::mem::take(&mut refused) {
            owner.reject(connection).map_err(|e| e.to_string())?;
        }
        let mut removed = false;
        for event in events {
            match event {
                Event::Connected {
                    connection,
                    local_slot,
                } => {
                    if host && connection.is_spectator() {
                        let idx = usize::from(connection.slot()) - SLOTS;
                        spectators[idx] = Some(connection);
                        spectator_synced[idx] = false;
                        spectator_sent_revisions[idx] = None;
                        if let Some(binding) = binding {
                            gameplay
                                .send(network::commands::Gameplay::SnapshotNeeded {
                                    binding,
                                    connection,
                                })
                                .map_err(|_| "Gameplay ingress queue is closed".to_string())?;
                        }
                    } else if host && committed {
                        // Mid-game reconnecting player: hold live broadcasts until
                        // its clean-tick-boundary world snapshot is queued.
                        let slot = usize::from(connection.slot());
                        peers[slot] = Some(connection);
                        synced_players[slot] = false;
                        if let Some(binding) = binding {
                            gameplay
                                .send(network::commands::Gameplay::SnapshotNeeded {
                                    binding,
                                    connection,
                                })
                                .map_err(|_| "Gameplay ingress queue is closed".to_string())?;
                        }
                    } else {
                        peers[connection.slot() as usize] = Some(connection);
                        departed[connection.slot() as usize] = false;
                        admission_ranks[connection.slot() as usize] = None;
                        if host {
                            sent_revisions[connection.slot() as usize] = None;
                        } else {
                            local_peer = local_slot;
                            if network::is_spectator_slot(local_slot) {
                                admitted = true;
                            }
                        }
                    }
                }
                // A removed peer may still have queued frames or EOF. Neither
                // can change the replacement computer or a later admission.
                Event::Message { connection, .. }
                    if removed
                        || if connection.is_spectator() {
                            spectators[usize::from(connection.slot()) - SLOTS] != Some(connection)
                        } else {
                            peers[usize::from(connection.slot())] != Some(connection)
                        } =>
                {
                    continue;
                }
                Event::Message {
                    connection,
                    message,
                } => match *message {
                    Message::LobbyRemoved
                        if !host
                            && admitted
                            && starting.is_none()
                            && connection.slot() == authority =>
                    {
                        // Service the request after the receive pass (0x4e2740),
                        // including any following EOF, rather than as a failure.
                        removed = true;
                    }
                    Message::Dropped if !host && connection.slot() == authority => {
                        if committed {
                            eprintln!(
                                "Multiplayer session lost: dropped by the host after stopping answering."
                            );
                            lose_session(
                                host_lost,
                                session_lost,
                                waiting,
                                SessionLost::Dropped,
                                cancel,
                            );
                            return Ok(());
                        }
                        return Err(engine_wording::session_lost_notice(
                            SessionLost::Dropped,
                            silence_limit.as_secs(),
                        ));
                    }
                    Message::Chat(mut packet) => {
                        // Chat before admission, or from a peer without a roster row, is
                        // ignored. The host attributes a line to the connection it arrived
                        // on; a client only hears the host, which stamped the sender.
                        let Some(roster) = snapshot.as_ref().filter(|_| admitted) else {
                            continue;
                        };
                        let origin = if host {
                            connection.slot()
                        } else {
                            match packet.sender_peer() {
                                Some(peer) if peer != local_peer => peer,
                                _ => continue,
                            }
                        };
                        let Some(row) = roster.local_row(origin) else {
                            continue;
                        };
                        if host {
                            packet.sender = u32::from(origin) + 1;
                            // TCP is a star: relay to the selected rows, never back to
                            // the sender, whose own echo is already in its ring.
                            send_chat(owner, &peers, authority, roster, &packet, Some(origin))?;
                        }
                        if network::is_spectator_slot(local_peer) {
                            if packet.recipients == 0 {
                                let mut display = chat.lock().map_err(|_| "Chat lock poisoned")?;
                                display.snapshot = Some(roster.clone());
                                display.local_peer = local_peer;
                                display
                                    .append(row, &packet.text)
                                    .map_err(|e| e.to_string())?;
                            }
                        } else {
                            let local = roster
                                .local_row(local_peer)
                                .ok_or("Chat local row absent")?;
                            if packet.reaches(local) {
                                let mut display = chat.lock().map_err(|_| "Chat lock poisoned")?;
                                display.snapshot = Some(roster.clone());
                                display.local_peer = local_peer;
                                display
                                    .append(row, &packet.text)
                                    .map_err(|e| e.to_string())?;
                            }
                        }
                    }
                    Message::ReconnectToken { slot, token }
                        if !host && slot == local_peer && connection.slot() == authority =>
                    {
                        let current_name = snapshot
                            .as_ref()
                            .and_then(|roster| {
                                let row = roster.local_row(local_peer)?;
                                Some(roster.rows[row].player.name.clone())
                            })
                            .or_else(|| match &open {
                                Open::Join { name, .. } => Some(name.clone()),
                                Open::Reconnect(creds) => Some(creds.name.clone()),
                                _ => None,
                            })
                            .unwrap_or_default();
                        let sess = session(owner, attempt)?;
                        if let Ok(mut guard) = reconnect_credentials.lock() {
                            *guard = Some(ReconnectCredentials {
                                address,
                                session: sess,
                                slot,
                                token,
                                name: current_name,
                            });
                        }
                    }
                    Message::ReconnectSnapshot(header)
                        if !host
                            && !committed
                            && connection.slot() == authority
                            && header.slot == local_peer =>
                    {
                        snapshot_receiver = Some(
                            network::snapshot_transfer::Receiver::new(*header)
                                .map_err(|e| e.to_string())?,
                        );
                    }
                    Message::SnapshotChunk(chunk)
                        if !host
                            && !committed
                            && connection.slot() == authority
                            && snapshot_receiver.is_some() =>
                    {
                        let receiver = snapshot_receiver.as_mut().unwrap();
                        if let Some(completed) = receiver.push(chunk).map_err(|e| e.to_string())? {
                            snapshot_receiver = None;
                            snapshot = Some(completed.header.lobby.clone());
                            admitted = true;
                            authority = completed.header.authority;
                            stream.reset(completed.header.next_commit, completed.header.deadline);
                            if let Open::Reconnect(creds) = &open
                                && let Ok(mut guard) = reconnect_credentials.lock()
                            {
                                *guard = Some(creds.clone());
                            }
                            owner.begin_start(attempt).map_err(|e| e.to_string())?;
                            committed = true;
                            let mut item = completed;
                            while !cancel.load(Ordering::Relaxed) {
                                match snapshot_tx.try_send(item) {
                                    Ok(()) => break,
                                    Err(TrySendError::Full(back)) => {
                                        item = back;
                                        thread::sleep(Duration::from_millis(5));
                                    }
                                    Err(TrySendError::Disconnected(_)) => break,
                                }
                            }
                        }
                    }
                    Message::Authority { slot, deadline }
                        if !host && slot == authority && connection.slot() == authority =>
                    {
                        stream.deadline = stream.deadline.max(deadline);
                        gameplay
                            .send(network::commands::Gameplay::Ceiling {
                                binding: binding.ok_or("Resume without a world")?,
                                tick: deadline,
                            })
                            .map_err(|_| "Gameplay ingress queue is closed")?;
                    }
                    Message::ResumeRejected { ahead } if !host => {
                        return Err(migration::rejected(ahead));
                    }
                    message @ (Message::Barrier { .. } | Message::StateSample(_)) => {
                        synchronization
                            .send(network::synchronization::Ingress {
                                binding: binding.ok_or("Synchronization without a world")?,
                                connection,
                                message,
                            })
                            .map_err(|_| {
                                "Synchronization ingress queue is full or closed".to_string()
                            })?;
                    }
                    message @ (Message::CommandRequest(_)
                    | Message::CommandCommit(_)
                    | Message::CommandDeadline { .. }
                    | Message::CommandRejected { .. }
                    | Message::CommandDropped(_)
                    | Message::PlayerMessage(_)) => {
                        if !host && connection.slot() == authority {
                            stream.retain(&message)?;
                        }
                        // A removal committed by the authority also retires that
                        // human's routing row on a client (the star has no direct
                        // connection whose EOF could report their departure).
                        if !host
                            && connection.slot() == authority
                            && let Message::CommandCommit(commit) = &message
                            && commit.request.kind == 0x0a
                            && let Ok(slot) = commit.request.player_removal_payload()
                            && let Some(peer) = snapshot.as_ref().and_then(|roster| {
                                roster
                                    .rows
                                    .iter()
                                    .filter(|row| {
                                        matches!(
                                            row.player.kind,
                                            network::RowKind::Human | network::RowKind::Ai
                                        )
                                    })
                                    .nth(slot)
                                    .and_then(|row| row.peer)
                            })
                        {
                            departed[usize::from(peer)] = true;
                        }
                        gameplay
                            .send(network::commands::Gameplay::Frame(Box::new(
                                network::commands::Ingress {
                                    binding: binding.ok_or("Gameplay without a world")?,
                                    connection,
                                    message,
                                },
                            )))
                            .map_err(|_| "Gameplay ingress queue is closed".to_string())?;
                    }
                    Message::LobbyRequest(request) if host => {
                        let roster = snapshot.as_mut().unwrap();
                        if let Request::Join { release, .. } = &request
                            && !roster.settings.release.plays_with(*release)
                        {
                            // Not admitted: no row, so Start never counts this peer.
                            // It is disconnected once told, so one peer cannot
                            // repeat the refusal for as long as it likes.
                            reply(owner, connection, Message::LobbyDenied)?;
                            refused.push(connection);
                            deliver(
                                publish,
                                cancel,
                                Update::Refused(engine_wording::version_mismatch_for_host(
                                    roster.settings.release,
                                    *release,
                                )),
                            );
                        } else if starting.is_none()
                            && roster.request(connection.slot(), request.clone()).is_ok()
                        {
                            let slot = usize::from(connection.slot());
                            if admission_ranks[slot].is_none() {
                                admission_ranks[slot] = Some(next_rank);
                                next_rank =
                                    next_rank.checked_add(1).ok_or("Admission rank exhausted")?;
                            }
                            if let Some(row_idx) = roster.local_row(connection.slot()) {
                                // The seat now belongs to a lobby row, so it no
                                // longer has a join deadline to meet.
                                owner.claim(connection).map_err(|e| e.to_string())?;
                                let assigned_name = roster.rows[row_idx].player.name.clone();
                                if let Some(token) = reconnect_tokens[slot] {
                                    owner
                                        .register_reconnect_seat(
                                            attempt,
                                            connection.slot(),
                                            assigned_name,
                                            token,
                                        )
                                        .map_err(|e| e.to_string())?;
                                } else if matches!(request, Request::Join { .. }) {
                                    // Without secure randomness no token is
                                    // issued: this player simply cannot rejoin
                                    // a running match.
                                    match mint_reconnect_token() {
                                        Ok(token) => {
                                            reconnect_tokens[slot] = Some(token);
                                            owner
                                                .register_reconnect_seat(
                                                    attempt,
                                                    connection.slot(),
                                                    assigned_name,
                                                    token,
                                                )
                                                .map_err(|e| e.to_string())?;
                                            reply(
                                                owner,
                                                connection,
                                                Message::ReconnectToken {
                                                    slot: connection.slot(),
                                                    token,
                                                },
                                            )?;
                                        }
                                        Err(error) => eprintln!(
                                            "No reconnect token for peer {}: {error}",
                                            connection.slot()
                                        ),
                                    }
                                }
                            }
                            changed = true;
                        } else {
                            reply(owner, connection, Message::LobbyDenied)?;
                        }
                    }
                    Message::Lobby(next) if !host => {
                        if let Open::Join {
                            selection,
                            name,
                            token,
                            release,
                        } = &open
                        {
                            if session(owner, attempt)? != selection.session
                                || next.settings != selection.snapshot.settings
                            {
                                return Err(
                                    "The selected session changed. Probe the address again.".into(),
                                );
                            }
                            if !release.plays_with(next.settings.release) {
                                // The request still goes out so the host can tell
                                // its player who tried to join, then this side ends.
                                let _ = owner.send(
                                    connection,
                                    Message::LobbyRequest(Request::Join {
                                        name: name.clone(),
                                        token: *token,
                                        release: *release,
                                    }),
                                );
                                let _ = owner.pump(attempt, None);
                                deliver(
                                    publish,
                                    cancel,
                                    Update::Refused(engine_wording::version_mismatch_for_guest(
                                        next.settings.release,
                                        *release,
                                    )),
                                );
                                return Ok(());
                            }
                            if !requested_join {
                                if next.capacity().0 >= next.capacity().1 {
                                    return Err(
                                        "The selected session has no open human slots.".into()
                                    );
                                }
                                owner
                                    .send(
                                        connection,
                                        Message::LobbyRequest(Request::Join {
                                            name: name.clone(),
                                            token: *token,
                                            release: *release,
                                        }),
                                    )
                                    .map_err(|e| e.to_string())?;
                                requested_join = true;
                            }
                        }
                        if let Some(old) = &snapshot {
                            if next == *old {
                                continue;
                            }
                            if next.revision <= old.revision {
                                return Err("Invalid lobby revision.".into());
                            }
                        }
                        if network::is_spectator_slot(local_peer) {
                            admitted = true;
                            snapshot = Some(next);
                            changed = true;
                        } else {
                            admitted = next.local_row(local_peer).is_some();
                            if admitted
                                && let Some(row_idx) = next.local_row(local_peer)
                                && let Ok(mut guard) = reconnect_credentials.lock()
                                && let Some(creds) = guard.as_mut()
                            {
                                creds.name = next.rows[row_idx].player.name.clone();
                            }
                            snapshot = Some(next);
                            changed = admitted;
                        }
                    }
                    Message::Start(start) if !host && admitted && starting.is_none() => {
                        let frozen = snapshot.clone().ok_or("Start without lobby")?;
                        if !frozen.start_enabled()
                            || start.content.level != frozen.settings.level
                            || start.content.parameter_bits != frozen.settings.parameter_bits
                            || start.content.difficulty != frozen.settings.difficulty
                        {
                            return Err(
                                "Connected startup parameters do not match the admitted lobby."
                                    .into(),
                            );
                        }
                        let ticket = Ticket {
                            view: View {
                                snapshot: frozen,
                                local_peer,
                                host,
                                address,
                            },
                            seed: start.seed,
                            expected: Some(start.content),
                        };
                        starting = Some(ticket.clone());
                        start_deadline = Some(Instant::now() + START_TIMEOUT);
                        // Compare this player's copy of the map before staging (0x450a30 kind 4).
                        let local = match scripts {
                            Some(scripts) => {
                                std::str::from_utf8(&ticket.view.snapshot.settings.map)
                                    .map_err(|_| {
                                        "unsafe or excluded Skirmish map basename".to_string()
                                    })
                                    .and_then(|name| {
                                        crate::skirmish_maps::local_checksum(scripts, name)
                                    })
                                    .map(Some)
                            }
                            None => Ok(None),
                        };
                        match local {
                            Err(error) => {
                                abandon_start(owner, attempt, &peers);
                                return Err(format!("Refused the connected map: {error}"));
                            }
                            Ok(Some(None)) => {
                                request_map(owner, &peers, authority, &ticket)?;
                                map = MapState::Downloading;
                                pending = Some(Update::Map(MapStatus::Downloading));
                            }
                            Ok(Some(Some(checksum))) if checksum != start.content.map_checksum => {
                                map = MapState::Prompt;
                                pending = Some(Update::Map(MapStatus::Overwrite));
                            }
                            // Equal, or no map folder to check: stage directly.
                            Ok(_) => pending = Some(Update::Prepare(ticket)),
                        }
                    }
                    // The write-failure notice already shows; later pieces have nowhere to go.
                    Message::MapChunk(_) if !host && matches!(map, MapState::Failed) => {}
                    Message::MapChunk(chunk) if !host && matches!(map, MapState::Downloading) => {
                        let ticket = starting.as_ref().ok_or("Map transfer without Start")?;
                        if chunk.name != ticket.view.snapshot.settings.map {
                            return Err("Unexpected map transfer.".into());
                        }
                        if let Err(error) = receive_map_piece(scripts, &chunk) {
                            eprintln!("Cannot accept the downloaded map: {error}");
                            map = MapState::Failed;
                            pending = Some(Update::Map(MapStatus::WriteFailed));
                        }
                    }
                    Message::MapRequest(name) if host && prepared && !committed => {
                        let ticket = starting.as_ref().ok_or("Map request without Start")?;
                        // Only the selected map is served, once per admitted peer.
                        if ticket.view.snapshot.local_row(connection.slot()).is_none()
                            || name != ticket.view.snapshot.settings.map
                            || uploads.iter().any(|(c, _)| *c == connection)
                        {
                            owner.reject(connection).map_err(|e| e.to_string())?;
                            continue;
                        }
                        let scripts = scripts.ok_or("Map request without a map folder")?;
                        let text = std::str::from_utf8(&name)
                            .map_err(|_| "unsafe or excluded Skirmish map basename")?;
                        let (bytes, fallback) =
                            crate::skirmish_maps::transfer_source(scripts, text)?;
                        if fallback {
                            pending = Some(Update::Map(MapStatus::AuthorityMissing));
                        }
                        uploads.push((
                            connection,
                            network::map_transfer::Source::new(name, bytes)
                                .map_err(|e| e.to_string())?,
                        ));
                    }
                    Message::StartReady {
                        content,
                        standby_port,
                    } if host && prepared && !committed => {
                        let ticket = starting.as_ref().ok_or("Unexpected startup readiness")?;
                        if ticket.view.snapshot.local_row(connection.slot()).is_none()
                            || ticket.expected != Some(content)
                        {
                            owner.reject(connection).map_err(|e| e.to_string())?;
                            continue;
                        }
                        match owner.standby_address(connection, standby_port) {
                            Ok(address) => {
                                standby_addresses[connection.slot() as usize] = Some(address);
                                ready[connection.slot() as usize] = true;
                            }
                            // The peer closed in the same receive pass as its
                            // StartReady (or reported an unusable port): that is
                            // the loss of this one peer, which the start commits
                            // without, never a failure of the host.
                            Err(
                                network::transport::Error::Protocol(network::Error::Peer)
                                | network::transport::Error::Io(_),
                            ) => {
                                owner.reject(connection).map_err(|e| e.to_string())?;
                                retain_loss(connection, &mut peers, &mut departed, &mut losses);
                            }
                            Err(error) => return Err(error.to_string()),
                        }
                    }
                    Message::Directory { entries }
                        if !host && prepared && !committed && !directory_received =>
                    {
                        let ticket = starting.as_ref().ok_or("Directory without Start")?;
                        // A human may leave after Start without ever reporting
                        // ready. Every listed peer must still belong to that
                        // frozen human roster, and our own address is required.
                        if !entries.iter().any(|entry| entry.0 == local_peer)
                            || entries.iter().any(|entry| {
                                entry.0 == authority
                                    || !ticket.view.snapshot.rows.iter().any(|row| {
                                        row.peer == Some(entry.0)
                                            && row.player.kind == network::RowKind::Human
                                    })
                            })
                        {
                            return Err(
                                "Standby directory does not match the admitted humans".into()
                            );
                        }
                        owner
                            .store_directory(attempt, entries)
                            .map_err(|e| e.to_string())?;
                        directory_received = true;
                    }
                    Message::StartCommit
                        if !host && prepared && !committed && directory_received =>
                    {
                        owner.begin_start(attempt).map_err(|e| e.to_string())?;
                        committed = true;
                        pending = Some(Update::Validated);
                    }
                    // A seated peer that cannot validate the startup content
                    // leaves the start alone: the others commit without it.
                    Message::StartFailure
                        if host
                            && prepared
                            && !committed
                            && starting.as_ref().is_some_and(|ticket| {
                                ticket.view.snapshot.local_row(connection.slot()).is_some()
                            }) =>
                    {
                        let name = starting
                            .as_ref()
                            .and_then(|ticket| {
                                let snapshot = &ticket.view.snapshot;
                                let row = snapshot.local_row(connection.slot())?;
                                Some(
                                    String::from_utf8_lossy(&snapshot.rows[row].player.name)
                                        .into_owned(),
                                )
                            })
                            .unwrap_or_default();
                        eprintln!(
                            "Multiplayer peer {} could not validate connected startup content; \
                             starting without it.",
                            connection.slot()
                        );
                        deliver(
                            publish,
                            cancel,
                            Update::Notice(format!(
                                "{name} was left out of the start: their game files differ from this host's."
                            )),
                        );
                        owner.reject(connection).map_err(|e| e.to_string())?;
                        retain_loss(connection, &mut peers, &mut departed, &mut losses);
                    }
                    // Anywhere else (lobby, content still staging, or play) a
                    // peer's StartFailure is a protocol violation that costs
                    // only that peer its link. Its loss follows from the link.
                    Message::StartFailure if host => {
                        owner.reject(connection).map_err(|e| e.to_string())?;
                    }
                    Message::StartFailure => {
                        return Err("A peer could not validate connected startup content.".into());
                    }
                    Message::LobbyDenied if !host => {
                        if !admitted {
                            return Err("Host refused the join request; probe again.".into());
                        }
                        // A late lobby edit cannot replace the Prepare update
                        // after the authority has frozen the launch roster.
                        if starting.is_none() {
                            pending = Some(Update::Notice(
                                "Host refused the change; the roster may have changed.".into(),
                            ));
                        }
                    }
                    _ if host => {
                        owner.reject(connection).map_err(|e| e.to_string())?;
                    }
                    _ => return Err("Unexpected message in lobby.".into()),
                },
                Event::Failed { connection, .. }
                    if removed
                        || connection.is_some_and(|c| {
                            if c.is_spectator() {
                                spectators[usize::from(c.slot()) - SLOTS] != Some(c)
                            } else {
                                peers[usize::from(c.slot())] != Some(c)
                            }
                        }) =>
                {
                    continue;
                }
                // A spectator disconnecting never disrupts active players, never
                // enters the disconnect table, and frees its spectator slot.
                Event::Failed {
                    connection: Some(connection),
                    ..
                } if host && connection.is_spectator() => {
                    let idx = usize::from(connection.slot()) - SLOTS;
                    spectators[idx] = None;
                    spectator_synced[idx] = false;
                    spectator_sent_revisions[idx] = None;
                }
                Event::Failed {
                    connection: None,
                    error: network::transport::Error::Rejected(reason),
                } if !host => {
                    if let Ok(mut guard) = rejected.lock() {
                        *guard = Some(reason);
                    }
                    deliver(publish, cancel, Update::Refused(reason.to_string()));
                    return Ok(());
                }
                Event::Failed { connection, error } if committed || host && starting.is_some() => {
                    // Migration/removal can recover this loss, but retain the
                    // transport's reason for diagnosis instead of discarding it.
                    eprintln!(
                        "Multiplayer peer {:?} disconnected: {error}",
                        connection.map(|peer| peer.slot())
                    );
                    if error == network::transport::Error::Timeout
                        && let Some(lost) = connection
                        && let Ok(mut silent) = silent.lock()
                    {
                        *silent = Some(SilentPeer {
                            name: snapshot
                                .as_ref()
                                .and_then(|roster| {
                                    let row = roster.local_row(lost.slot())?;
                                    Some(roster.rows[row].player.name.clone())
                                })
                                .unwrap_or_default(),
                            was_host: lost.slot() == authority,
                        });
                    }
                    // During play, 0x451ba0 precedes 0x450670: the sole remaining
                    // human becomes authority before handling the old host's loss.
                    // Before commit, only the host can enter this loss path.
                    if !host {
                        // A read-only spectator never runs host migration.
                        if network::is_spectator_slot(local_peer) {
                            host_lost.store(true, Ordering::Relaxed);
                            return Ok(());
                        }
                        let lost_authority = connection.is_some_and(|c| {
                            c.slot() == authority && peers[usize::from(authority)] == Some(c)
                        });
                        if departed[usize::from(local_peer)] {
                            // The removal is committed, not necessarily applied.
                            // Keep Playing and the admitted ingress valid until
                            // NetworkFinalize drops the Handle at its due tick.
                            // Returning now would retire the owner before the
                            // simulation can consume the removal and its grant.
                            if let Ok(mut waiting) = waiting.lock() {
                                *waiting = None;
                            }
                            wait_for_drop(cancel);
                            return Ok(());
                        }
                        if !lost_authority {
                            host_lost.store(true, Ordering::Relaxed);
                            return Ok(());
                        }
                        if pulse::stalled_for(silence_stall, stall_recent) {
                            eprintln!(
                                "Multiplayer session lost: this peer stalled past the silence \
                                 limit before its link to the host ended."
                            );
                            if let Ok(mut silent) = silent.lock() {
                                *silent = None;
                            }
                            lose_session(
                                host_lost,
                                session_lost,
                                waiting,
                                SessionLost::Stalled,
                                cancel,
                            );
                            return Ok(());
                        }
                        let old_authority = authority;
                        peers[usize::from(old_authority)] = None;
                        departed[usize::from(old_authority)] = true;
                        let world = binding.ok_or("Migration without a world")?;
                        let resumed = migration::Coordinator {
                            owner,
                            binding: world,
                            local_peer,
                            peers: &mut peers,
                            departed: &mut departed,
                            history: &mut stream,
                            cancel,
                            timeout: network_timeout,
                            gameplay,
                        }
                        .resume()?;
                        let Some(successor) = resumed else {
                            // The other players moved on without this peer:
                            // end it as a lost host rather than act alone.
                            eprintln!(
                                "Multiplayer session lost: this peer was not \
                                 responding while the host was replaced."
                            );
                            lose_session(
                                host_lost,
                                session_lost,
                                waiting,
                                SessionLost::Replaced,
                                cancel,
                            );
                            return Ok(());
                        };
                        authority = successor;
                        if authority != local_peer {
                            continue;
                        }
                        host = true;
                        promoting = true;
                        for (slot, peer) in peers.iter().enumerate() {
                            synced_players[slot] = peer.is_some() && !departed[slot];
                        }
                        gameplay
                            .send(network::commands::Gameplay::Promoted {
                                binding: world,
                                departed,
                            })
                            .map_err(|_| "Gameplay ingress queue is closed".to_string())?;
                    }
                    // The authority schedules the departed player's removal
                    // after every frame this connection delivered.
                    if let Some(connection) = connection {
                        let slot = usize::from(connection.slot());
                        peers[slot] = None;
                        synced_players[slot] = false;
                        departed[slot] = true;
                        losses.push(connection);
                    }
                }
                Event::Failed { connection, error } => {
                    if starting.as_ref().is_some_and(|ticket| {
                        !host
                            || connection
                                .is_some_and(|c| ticket.view.snapshot.local_row(c.slot()).is_some())
                    }) {
                        return Err("Peer connection ended during connected startup.".into());
                    }
                    if !host {
                        return Err(format!("Host connection ended: {error}."));
                    }
                    if let Some(connection) = connection {
                        let slot = connection.slot() as usize;
                        peers[slot] = None;
                        reconnect_tokens[slot] = None;
                        let _ = owner.clear_reconnect_seat(attempt, connection.slot());
                        let roster = snapshot.as_mut().unwrap();
                        let revision = roster.revision;
                        roster
                            .remove(connection.slot())
                            .map_err(|e| e.to_string())?;
                        changed |= roster.revision != revision;
                    }
                }
            }
        }
        let next_waiting = if committed && !promoting {
            owner
                .waiting_peer(attempt)
                .filter(|&slot| peers[usize::from(slot)].is_some())
                .map(|slot| SilentPeer {
                    name: snapshot
                        .as_ref()
                        .and_then(|roster| {
                            let row = roster.local_row(slot)?;
                            Some(roster.rows[row].player.name.clone())
                        })
                        .unwrap_or_default(),
                    was_host: slot == authority,
                })
        } else {
            None
        };
        if next_waiting != published_waiting {
            if let Ok(mut slot) = waiting.lock() {
                *slot = next_waiting.clone();
            }
            published_waiting = next_waiting;
        }
        if removed {
            owner.retire(attempt).map_err(|e| e.to_string())?;
            *chat.lock().map_err(|_| "Chat lock poisoned")? = network::chat::Display::new();
            while !cancel.load(Ordering::Relaxed) {
                match publish.try_send(Update::Removed) {
                    Err(TrySendError::Full(_)) => thread::sleep(Duration::from_millis(10)),
                    _ => break,
                }
            }
            return Ok(());
        }
        if host
            && !losses.is_empty()
            && peers.iter().all(Option::is_none)
            && pulse::stalled_for(silence_stall, stall_recent)
        {
            losses.clear();
            if let Ok(mut silent) = silent.lock() {
                *silent = None;
            }
            if committed {
                eprintln!(
                    "Multiplayer session lost: this host stalled past the silence limit \
                     and all client links ended."
                );
                lose_session(
                    host_lost,
                    session_lost,
                    waiting,
                    SessionLost::Stalled,
                    cancel,
                );
                return Ok(());
            }
            return Err(engine_wording::session_lost_notice(
                SessionLost::Stalled,
                silence_limit.as_secs(),
            ));
        }
        if let Some(binding) = binding {
            for connection in losses.drain(..) {
                gameplay
                    .send(network::commands::Gameplay::Lost {
                        binding,
                        connection,
                    })
                    .map_err(|_| "Gameplay ingress queue is closed".to_string())?;
            }
        }
        for command in actions.try_iter().chain(outgoing.try_iter()).take(32) {
            let command = match command {
                Command::Stage(stage) => Command::Prepared(stage_content(owner, attempt, stage)?),
                other => other,
            };
            let action = match command {
                #[cfg(test)]
                Command::Pause(pause) => {
                    pause();
                    continue;
                }
                #[cfg(test)]
                Command::FlushGameplay(done) => {
                    done.send(()).map_err(|_| "Gameplay test waiter closed")?;
                    continue;
                }
                Command::Authority(binding, peer) => {
                    owner.validate_binding(binding).map_err(|e| e.to_string())?;
                    if snapshot.as_ref().and_then(|s| s.local_row(peer)).is_none() {
                        return Err(network::Error::Peer.to_string());
                    }
                    authority = peer;
                    host = local_peer == authority;
                    promoting = false;
                    continue;
                }
                Command::Chat(text, recipients) => {
                    let roster = snapshot
                        .as_ref()
                        .filter(|_| admitted)
                        .ok_or("Chat without admitted roster")?;
                    let local = roster.local_row(local_peer).ok_or("Chat sender absent")?;
                    let mask = recipients.map_or(0, |r| r.mask(local));
                    if text.is_empty() || recipients.is_some() && mask == 0 {
                        continue;
                    }
                    let packet = network::chat::Packet {
                        sender: if host { u32::from(authority) + 1 } else { 0 },
                        recipients: mask,
                        text,
                    };
                    if host {
                        send_chat(owner, &peers, authority, roster, &packet, None)?;
                    } else {
                        let connection =
                            peers[usize::from(authority)].ok_or("Chat authority absent")?;
                        match owner.send(connection, Message::Chat(packet.clone())) {
                            Ok(()) | Err(network::transport::Error::QueueFull) => (),
                            Err(error) => return Err(error.to_string()),
                        }
                    }
                    // The sender's one echo; no copy comes back from the host.
                    let mut display = chat.lock().map_err(|_| "Chat lock poisoned")?;
                    display.snapshot = Some(roster.clone());
                    display.local_peer = local_peer;
                    display
                        .append(local, &packet.text)
                        .map_err(|e| e.to_string())?;
                    continue;
                }
                Command::Gameplay(binding, target, message) => {
                    let message = *message;
                    owner.validate_binding(binding).map_err(|e| e.to_string())?;
                    // Player messages travel both ways; requests only reach
                    // the authority and everything else only leaves it.
                    // Requests queued as a client before the handoff were
                    // addressed to the dead host. They stay lost, with their
                    // producers' pending flags unchanged (0x451ba0).
                    if host && authority != 0 && matches!(message, Message::CommandRequest(_)) {
                        continue;
                    }
                    let wrong_role = match message {
                        Message::PlayerMessage(_) => false,
                        Message::CommandRequest(_) => host,
                        _ => !host,
                    };
                    if wrong_role {
                        return Err("Gameplay message has wrong local role".into());
                    }
                    let destinations: Vec<_> = if let Some(target) = target {
                        if target.is_spectator() || departed[target.slot() as usize] {
                            continue;
                        }
                        owner
                            .validate_connection(binding, target, false)
                            .map_err(|e| e.to_string())?;
                        vec![target]
                    } else if host {
                        starting
                            .as_ref()
                            .ok_or("Gameplay without Start")?
                            .view
                            .snapshot
                            .rows
                            .iter()
                            .filter_map(|r| r.peer)
                            .filter(|&p| {
                                p != authority
                                    && !departed[p as usize]
                                    && synced_players[p as usize]
                            })
                            .map(|p| peers[p as usize].ok_or("Admitted gameplay peer missing"))
                            .collect::<Result<Vec<_>, _>>()?
                    } else {
                        if network::is_spectator_slot(local_peer) {
                            return Err("Spectator cannot submit gameplay commands".into());
                        }
                        vec![peers[usize::from(authority)].ok_or("Authority connection missing")?]
                    };
                    if host && target.is_none() {
                        stream.retain(&message)?;
                    }
                    for connection in destinations {
                        owner
                            .send_reliable(connection, message.clone())
                            .map_err(|e| e.to_string())?;
                    }
                    if host
                        && target.is_none()
                        && matches!(
                            message,
                            Message::CommandCommit(_) | Message::CommandDeadline { .. }
                        )
                    {
                        for (idx, connection) in spectators.iter().enumerate() {
                            if spectator_synced[idx]
                                && let Some(connection) = *connection
                            {
                                // A lagging or broken spectator must never disrupt players.
                                let _ = owner.send_reliable(connection, message.clone());
                            }
                        }
                    }
                    continue;
                }
                Command::Snapshot(binding, payload) => {
                    owner.validate_binding(binding).map_err(|e| e.to_string())?;
                    if !host {
                        return Err("Only the authority may send snapshots".into());
                    }
                    let (connection, header, bytes) = *payload;
                    let still_connected = if connection.is_spectator() {
                        spectators[usize::from(connection.slot()) - SLOTS] == Some(connection)
                    } else {
                        peers[usize::from(connection.slot())] == Some(connection)
                    };
                    if !still_connected {
                        continue;
                    }
                    let mut source = network::snapshot_transfer::Source::new(bytes)
                        .map_err(|e| e.to_string())?;
                    let mut ok = owner
                        .send_reliable(connection, Message::ReconnectSnapshot(Box::new(header)))
                        .is_ok();
                    while ok && let Some(chunk) = source.peek() {
                        source.advance();
                        ok = owner
                            .send_reliable(connection, Message::SnapshotChunk(chunk))
                            .is_ok();
                    }
                    if ok {
                        if connection.is_spectator() {
                            spectator_synced[usize::from(connection.slot()) - SLOTS] = true;
                        } else {
                            let slot = usize::from(connection.slot());
                            synced_players[slot] = true;
                            departed[slot] = false;
                        }
                    }
                    continue;
                }
                Command::GameplayPeer(binding, peer, message) => {
                    owner.validate_binding(binding).map_err(|e| e.to_string())?;
                    if !host || peer == authority {
                        return Err("Directed player message needs the authority".into());
                    }
                    if departed.get(usize::from(peer)).copied().unwrap_or(false) {
                        continue;
                    }
                    let connection = peers
                        .get(usize::from(peer))
                        .copied()
                        .flatten()
                        .ok_or("Player message recipient peer missing")?;
                    owner
                        .send_reliable(connection, *message)
                        .map_err(|e| e.to_string())?;
                    continue;
                }
                Command::Prepared(result) => {
                    let content = match result {
                        Ok(content) => content,
                        Err(error) => {
                            abandon_start(owner, attempt, &peers);
                            return Err(error);
                        }
                    };
                    let ticket = starting.as_mut().ok_or("Content without admitted Start")?;
                    if prepared {
                        return Err("Duplicate startup content".into());
                    }
                    if ticket.expected.is_some_and(|expected| expected != content) {
                        if let Some(connection) = peers[usize::from(authority)] {
                            let _ = owner.send(connection, Message::StartFailure);
                        }
                        let _ = owner.pump(attempt, None);
                        return Err("Connected startup version/content digest mismatch.".into());
                    }
                    ticket.expected = Some(content);
                    prepared = true;
                    if host {
                        for peer in ticket
                            .view
                            .snapshot
                            .rows
                            .iter()
                            .filter_map(|r| r.peer)
                            .filter(|&p| p != authority)
                        {
                            let Some(connection) = peers[peer as usize] else {
                                continue;
                            };
                            // Publish the exact final revision before Start on this ordered stream.
                            for message in [
                                Message::Lobby(ticket.view.snapshot.clone()),
                                Message::Start(network::Start {
                                    content,
                                    seed: ticket.seed,
                                }),
                            ] {
                                if !send_startup(owner, connection, message)? {
                                    retain_loss(connection, &mut peers, &mut departed, &mut losses);
                                    break;
                                }
                            }
                        }
                        ready[usize::from(authority)] = true;
                    } else {
                        let connection =
                            peers[usize::from(authority)].ok_or("Host connection missing")?;
                        let standby_port =
                            owner.standby(connection).map_err(|e| e.to_string())?.port();
                        owner
                            .send(
                                connection,
                                Message::StartReady {
                                    content,
                                    standby_port,
                                },
                            )
                            .map_err(|e| e.to_string())?;
                    }
                    continue;
                }
                Command::DownloadMap => {
                    if matches!(map, MapState::Prompt) {
                        request_map(
                            owner,
                            &peers,
                            authority,
                            starting.as_ref().ok_or("Map download without Start")?,
                        )?;
                        map = MapState::Downloading;
                        pending = Some(Update::Map(MapStatus::Downloading));
                    }
                    continue;
                }
                Command::Name(name) => {
                    if starting.is_none()
                        && !network::is_spectator_slot(local_peer)
                        && let Some(roster) = snapshot.as_mut().filter(|_| admitted)
                    {
                        let request = Request::Name { name };
                        if host {
                            if roster.request(local_peer, request).is_ok() {
                                changed = true;
                            }
                        } else {
                            owner
                                .send(
                                    peers[usize::from(authority)]
                                        .ok_or("Host connection missing")?,
                                    Message::LobbyRequest(request),
                                )
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    continue;
                }
                Command::Start(name) => {
                    if !host || starting.is_some() {
                        continue;
                    }
                    let Some(roster) = snapshot.as_mut().filter(|_| admitted) else {
                        continue;
                    };
                    if let Some(name) = name
                        && roster.request(local_peer, Request::Name { name }).is_err()
                    {
                        continue;
                    }
                    Action::Start
                }
                Command::Edit(action) => action,
                Command::Stage(_) => unreachable!(),
            };
            if starting.is_some() || network::is_spectator_slot(local_peer) {
                continue;
            }
            let Some(roster) = snapshot.as_mut().filter(|_| admitted) else {
                continue;
            };
            if host {
                if action == Action::Start {
                    if roster.start_enabled() {
                        let ticket = Ticket {
                            view: View {
                                snapshot: roster.clone(),
                                local_peer,
                                host,
                                address,
                            },
                            seed: SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map_err(|e| e.to_string())?
                                .as_secs() as u32,
                            expected: None,
                        };
                        starting = Some(ticket.clone());
                        start_deadline = Some(Instant::now() + START_TIMEOUT);
                        pending = Some(Update::Prepare(ticket));
                    } else {
                        // 0x4a1b40 reads the fields and silently refuses an
                        // occupied empty name. Keep it local until a row edit
                        // or a successful Start publishes the roster.
                        if roster.rows.iter().any(|row| {
                            matches!(
                                row.player.kind,
                                network::RowKind::Human | network::RowKind::Ai
                            ) && row.player.name.is_empty()
                        }) {
                            continue;
                        }
                        pending = Some(Update::Notice("At least two populated rows must have a character, name and readiness.".into()));
                    }
                } else if let Open::Host { token_names, .. } = &open {
                    let removed_peer = match action {
                        Action::Kind(row) => roster.rows.get(row).and_then(|r| r.peer),
                        _ => None,
                    };
                    match roster.action(action, token_names) {
                        Ok(()) => {
                            if let Some(peer) = removed_peer {
                                let slot = usize::from(peer);
                                if let Some(connection) = peers[slot].take() {
                                    match owner.send_reliable(connection, Message::LobbyRemoved) {
                                        Ok(())
                                        | Err(network::transport::Error::Protocol(
                                            network::Error::Peer,
                                        )) => (),
                                        Err(error) => return Err(error.to_string()),
                                    }
                                }
                                depart_reconnect_seat(owner, attempt, peer, &mut reconnect_tokens);
                                departed[slot] = true;
                                admission_ranks[slot] = None;
                                sent_revisions[slot] = None;
                            }
                            changed = true;
                        }
                        Err(error) => pending = Some(Update::Notice(error.to_string())),
                    }
                }
            } else {
                let request = match roster.client_edit(local_peer, action) {
                    Ok(request) => request,
                    Err(error) => {
                        pending = Some(Update::Notice(error.to_string()));
                        continue;
                    }
                };
                owner
                    .send(
                        peers[usize::from(authority)].ok_or("Host connection missing")?,
                        Message::LobbyRequest(request),
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        // The authority sends each requested map as fast as the link drains;
        // a full queue keeps the next piece for the following pass.
        uploads.retain(|(connection, _)| !departed[connection.slot() as usize]);
        for (connection, source) in &mut uploads {
            while let Some(chunk) = source.peek() {
                match owner.send(*connection, Message::MapChunk(chunk)) {
                    Ok(()) => source.advance(),
                    Err(network::transport::Error::QueueFull) => break,
                    Err(error) => return Err(error.to_string()),
                }
            }
        }
        uploads.retain(|(_, source)| !source.finished());
        if changed && starting.is_none() {
            let roster = snapshot.as_ref().unwrap();
            if host {
                owner
                    .advertise(attempt, roster.clone())
                    .map_err(|e| e.to_string())?;
            }
            pending = Some(Update::Lobby(View {
                snapshot: roster.clone(),
                local_peer,
                host,
                address,
            }));
        }
        if host
            && prepared
            && !committed
            && starting.as_ref().is_some_and(|t| {
                t.view
                    .snapshot
                    .rows
                    .iter()
                    .filter_map(|r| r.peer)
                    .filter(|&p| p == authority || peers[p as usize].is_some())
                    .all(|p| ready[p as usize])
            })
        {
            let ticket = starting.as_ref().ok_or("Commit without Start")?;
            let mut entries = Vec::new();
            // Keep departed humans in the frozen roster for world removal,
            // but only publish standby addresses for connected, ready peers.
            for peer in ticket
                .view
                .snapshot
                .rows
                .iter()
                .filter_map(|r| r.peer)
                .filter(|&p| p != authority && peers[p as usize].is_some())
            {
                entries.push((
                    peer,
                    admission_ranks[usize::from(peer)].ok_or("Human admission rank missing")?,
                    standby_addresses[usize::from(peer)].ok_or("Human standby address missing")?,
                ));
            }
            entries.sort_by_key(|entry| entry.1);
            owner
                .store_directory(attempt, entries.clone())
                .map_err(|e| e.to_string())?;
            for connection in ticket
                .view
                .snapshot
                .rows
                .iter()
                .filter_map(|r| r.peer)
                .filter(|&p| p != authority)
                .filter_map(|p| peers[p as usize])
                .collect::<Vec<_>>()
            {
                if !send_startup(
                    owner,
                    connection,
                    Message::Directory {
                        entries: entries.clone(),
                    },
                )? {
                    retain_loss(connection, &mut peers, &mut departed, &mut losses);
                }
            }
            for connection in starting
                .iter()
                .flat_map(|ticket| &ticket.view.snapshot.rows)
                .filter_map(|r| r.peer)
                .filter(|&p| p != authority)
                .filter_map(|p| peers[p as usize])
                .collect::<Vec<_>>()
            {
                if !send_startup(owner, connection, Message::StartCommit)? {
                    retain_loss(connection, &mut peers, &mut departed, &mut losses);
                }
            }
            for peer in starting
                .iter()
                .flat_map(|ticket| &ticket.view.snapshot.rows)
                .filter_map(|r| r.peer)
                .filter(|&p| p != authority && peers[p as usize].is_some())
            {
                synced_players[usize::from(peer)] = true;
            }
            owner.begin_start(attempt).map_err(|e| e.to_string())?;
            committed = true;
            pending = Some(Update::Validated);
        }
        if host && starting.is_none() {
            let roster = snapshot.as_ref().unwrap();
            for (slot, connection) in peers
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.map(|c| (i, c)))
            {
                if sent_revisions[slot] == Some(roster.revision) {
                    continue;
                }
                match owner.send(connection, Message::Lobby(roster.clone())) {
                    Ok(()) => sent_revisions[slot] = Some(roster.revision),
                    // Keep the latest revision pending until this peer drains;
                    // a slow receiver cannot retire all the other lobby peers.
                    Err(network::transport::Error::QueueFull) => (),
                    Err(error) => return Err(error.to_string()),
                }
            }
            for (idx, connection) in spectators
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.map(|c| (i, c)))
            {
                if spectator_sent_revisions[idx] == Some(roster.revision) {
                    continue;
                }
                if owner
                    .send(connection, Message::Lobby(roster.clone()))
                    .is_ok()
                {
                    spectator_sent_revisions[idx] = Some(roster.revision);
                }
            }
        }
        if admitted {
            // Chat lines take their name and colour from the current admitted roster.
            let mut display = chat.lock().map_err(|_| "Chat lock poisoned")?;
            if display.snapshot != snapshot {
                display.snapshot = snapshot.clone();
            }
            display.local_peer = local_peer;
        }
        if let Some(update) = pending.take() {
            match publish.try_send(update) {
                Ok(()) => (),
                Err(TrySendError::Full(update)) => pending = Some(update),
                Err(TrySendError::Disconnected(_)) => break,
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}
#[cfg(test)]
pub(crate) mod tests;

fn retain_loss(
    connection: Connection,
    peers: &mut [Option<Connection>; SLOTS],
    departed: &mut [bool; SLOTS],
    losses: &mut Vec<Connection>,
) {
    let slot = connection.slot() as usize;
    if peers[slot] == Some(connection) {
        peers[slot] = None;
        departed[slot] = true;
        losses.push(connection);
    }
}

/// Validate the startup content, which can be slow, while the links stay
/// alive. Nothing is read meanwhile.
fn stage_content(
    owner: &Owner,
    attempt: Attempt,
    stage: Box<dyn FnOnce() -> Result<network::Content, String> + Send>,
) -> Result<Result<network::Content, String>, String> {
    thread::scope(|scope| {
        let staging = scope.spawn(stage);
        while !staging.is_finished() {
            pulse::beat();
            owner.flush(attempt).map_err(|e| e.to_string())?;
            thread::sleep(Duration::from_millis(10));
        }
        staging
            .join()
            .map_err(|_| "Startup content validation failed.".to_string())
    })
}

/// Like the reason-2 barrier (0x450210), a departed recipient is no longer
/// waited for. Keep startup frames ordered even behind a full write window.
fn send_startup(owner: &Owner, connection: Connection, message: Message) -> Result<bool, String> {
    match owner.send_reliable(connection, message) {
        Ok(()) => Ok(true),
        Err(network::transport::Error::Protocol(network::Error::Peer)) => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

/// Tell every connected peer this player cannot start, and flush it.
fn abandon_start(owner: &Owner, attempt: Attempt, peers: &[Option<Connection>; SLOTS]) {
    for connection in peers.iter().flatten() {
        let _ = owner.send(*connection, Message::StartFailure);
    }
    let _ = owner.pump(attempt, None);
}
/// Kind 13 to the authority for the admitted lobby's map (0x4509c0).
fn request_map(
    owner: &Owner,
    peers: &[Option<Connection>; SLOTS],
    authority: u8,
    ticket: &Ticket,
) -> Result<(), String> {
    owner
        .send(
            peers[usize::from(authority)].ok_or("Host connection missing")?,
            Message::MapRequest(ticket.view.snapshot.settings.map.clone()),
        )
        .map_err(|e| e.to_string())
}
/// Supplied scripts are read-only, including maps that differ from a peer's.
/// Until downloads have an engine-owned overlay, refuse before opening a file.
fn receive_map_piece(
    scripts: Option<&Path>,
    chunk: &network::map_transfer::Chunk,
) -> Result<(), String> {
    scripts.ok_or("Map transfer without a map folder")?;
    let name =
        std::str::from_utf8(&chunk.name).map_err(|_| "unsafe or excluded Skirmish map basename")?;
    crate::skirmish_maps::check_name(name)?;
    Err(
        "Map download refused: supplied game data is read-only; a matching local map is required"
            .into(),
    )
}

/// Host relay: sends `packet` to the connected peer of every row it reaches, except the
/// host itself and `exclude` (the originating peer).
fn send_chat(
    owner: &Owner,
    peers: &[Option<Connection>; SLOTS],
    authority: u8,
    roster: &Snapshot,
    packet: &network::chat::Packet,
    exclude: Option<u8>,
) -> Result<(), String> {
    for (row, slot) in roster.rows.iter().enumerate() {
        let Some(peer) = slot.peer.filter(|&p| p != authority && Some(p) != exclude) else {
            continue;
        };
        // A peer whose connection already ended leaves the roster on its failure event.
        let Some(connection) = peers[usize::from(peer)].filter(|_| packet.reaches(row)) else {
            continue;
        };
        reply(owner, connection, Message::Chat(packet.clone()))?;
    }
    Ok(())
}

/// Send an optional answer or relay to one peer. A full queue drops it. A link
/// that the current receive pass already ended has no one left to hear it; its
/// own failure event handles the departure.
/// What a failed connection attempt means to the player.
fn unreachable_reason(error: network::transport::Error) -> engine_wording::Unreachable {
    use engine_wording::Unreachable;
    use network::transport::Error;
    use std::io::ErrorKind;
    match error {
        Error::Timeout | Error::Io(ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
            Unreachable::NoAnswer
        }
        Error::Io(ErrorKind::ConnectionRefused) => Unreachable::Refused,
        Error::Io(ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable) => {
            Unreachable::NoRoute
        }
        Error::Protocol(_) | Error::Handshake | Error::Truncated | Error::Closed => {
            Unreachable::NotThisGame
        }
        Error::Io(_) | Error::QueueFull | Error::Unavailable | Error::Rejected(_) => {
            Unreachable::Other
        }
    }
}

/// Hand one update to the UI, waiting briefly for room, unless cancelled.
fn deliver(publish: &SyncSender<Update>, cancel: &AtomicBool, update: Update) {
    let mut update = update;
    while !cancel.load(Ordering::Relaxed) {
        match publish.try_send(update) {
            Err(TrySendError::Full(back)) => {
                update = back;
                thread::sleep(Duration::from_millis(10));
            }
            _ => break,
        }
    }
}

/// A reconnect token: 128 bits from the operating system's secure random
/// source, never derived from anything another player could see or guess.
fn mint_reconnect_token() -> Result<[u8; 16], String> {
    let mut token = [0u8; 16];
    network::entropy::fill(&mut token)?;
    // The wire format reserves the all-zero token as invalid.
    if token == [0; 16] {
        network::entropy::fill(&mut token)?;
    }
    if token == [0; 16] {
        token[0] = 1;
    }
    Ok(token)
}

fn depart_reconnect_seat(
    owner: &Owner,
    attempt: Attempt,
    peer: u8,
    reconnect_tokens: &mut [Option<[u8; 16]>; SLOTS],
) {
    reconnect_tokens[usize::from(peer)] = None;
    let _ = owner.clear_reconnect_seat(attempt, peer);
}

fn reply(owner: &Owner, connection: Connection, message: Message) -> Result<(), String> {
    use network::transport::Error;
    match owner.send(connection, message) {
        Ok(()) | Err(Error::QueueFull | Error::Protocol(network::Error::Peer)) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod wire_robustness_tests;

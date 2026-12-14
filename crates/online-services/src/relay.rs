//! Zero-port-forwarding room-code TCP relay using the host-accept-channel model.
//!
//! 1. Host connects and sends `CreateRoom`, keeping 1 control TCP stream open.
//! 2. Relay replies `RoomCreated { room_code, host_token }`.
//! 3. Client connects and sends `JoinRoom { room_code }`.
//! 4. Relay sends `IncomingPeer { pair_id }` over the host's control stream.
//! 5. Host opens a fresh TCP connection to the relay with `AcceptPeer { pair_id, host_token }`.
//! 6. Relay sends `Paired` to both endpoints and transparently splices raw TCP bytes
//!    in both directions with clean half-close EOF propagation.

use crate::protocol::{
    HOST_TOKEN_LEN, ROOM_CODE_RAW_LEN, RelayErrorCode, RelayFrame, format_room_code_from_bytes,
    normalize_room_code, read_relay_frame, write_relay_frame,
};
use crate::random::{constant_time_eq, fill_random_bytes};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Configuration for [`RelayServer`].
#[derive(Clone, Debug)]
pub struct RelayConfig {
    pub bind_addr: SocketAddr,
    pub max_rooms: usize,
    pub max_peers_per_room: usize,
    pub idle_room_ttl: Duration,
    pub pair_timeout: Duration,
    pub handshake_timeout: Duration,
    pub max_pending_pairs_per_room: usize,
    pub max_concurrent_connections: usize,
    /// A paired connection that moves no bytes in either direction for this
    /// long is closed. Game links keep a one-second keepalive, so this only
    /// ever ends a link whose players are gone without closing their sockets.
    pub idle_splice_timeout: Duration,
}

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 2312)),
            max_rooms: 128,
            max_peers_per_room: 5,
            idle_room_ttl: Duration::from_secs(300),
            pair_timeout: Duration::from_secs(10),
            handshake_timeout: Duration::from_secs(5),
            max_pending_pairs_per_room: 8,
            max_concurrent_connections: 512,
            idle_splice_timeout: Duration::from_secs(120),
        }
    }
}

struct RoomEntry {
    host_token: [u8; HOST_TOKEN_LEN],
    host_tx: SyncSender<u64>,
    last_activity: Instant,
    active_peers: Arc<AtomicUsize>,
    max_peers: usize,
}

struct PendingPair {
    room_code: String,
    host_token: [u8; HOST_TOKEN_LEN],
    host_stream_tx: SyncSender<TcpStream>,
}

struct RelayState {
    config: RelayConfig,
    rooms: Mutex<HashMap<String, RoomEntry>>,
    pending_pairs: Mutex<HashMap<u64, PendingPair>>,
    next_pair_id: AtomicU64,
    active_connections: AtomicUsize,
}

impl RelayState {
    fn is_room_expired(&self, room: &RoomEntry, now: Instant) -> bool {
        room.active_peers.load(Ordering::Acquire) == 0
            && now.saturating_duration_since(room.last_activity) >= self.config.idle_room_ttl
    }

    fn cleanup_room(&self, room_code: &str) {
        if let Ok(mut rooms) = self.rooms.lock() {
            rooms.remove(room_code);
        }
        if let Ok(mut pending) = self.pending_pairs.lock() {
            pending.retain(|_, entry| entry.room_code != room_code);
        }
    }

    fn pending_for_room(&self, room_code: &str) -> usize {
        self.pending_pairs
            .lock()
            .map(|map| map.values().filter(|p| p.room_code == room_code).count())
            .unwrap_or(0)
    }
}

/// Bound room-code TCP relay server.
pub struct RelayServer {
    listener: TcpListener,
    local_addr: SocketAddr,
    state: Arc<RelayState>,
}

/// Running background handle returned by [`RelayServer::spawn`].
pub struct RelayHandle {
    local_addr: SocketAddr,
    state: Arc<RelayState>,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl RelayHandle {
    /// Local socket address the relay is listening on.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Number of currently registered rooms.
    pub fn active_rooms(&self) -> usize {
        self.state.rooms.lock().map(|m| m.len()).unwrap_or(0)
    }

    /// Stop accepting new connections and shut down active control loops.
    pub fn shutdown(&mut self) {
        if !self.shutdown.swap(true, Ordering::SeqCst) {
            let _ = TcpStream::connect_timeout(&self.local_addr, Duration::from_millis(200));
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RelayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl RelayServer {
    /// Bind the relay server to `config.bind_addr`.
    pub fn bind(config: RelayConfig) -> io::Result<Self> {
        let listener = TcpListener::bind(config.bind_addr)?;
        let local_addr = listener.local_addr()?;
        let state = Arc::new(RelayState {
            config,
            rooms: Mutex::new(HashMap::new()),
            pending_pairs: Mutex::new(HashMap::new()),
            next_pair_id: AtomicU64::new(1),
            active_connections: AtomicUsize::new(0),
        });
        Ok(Self {
            listener,
            local_addr,
            state,
        })
    }

    /// Actual bound socket address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Spawn the relay accept loop on a background thread.
    pub fn spawn(self) -> RelayHandle {
        let local_addr = self.local_addr;
        let state = Arc::clone(&self.state);
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let join = thread::spawn(move || {
            self.serve_until(flag);
        });
        RelayHandle {
            local_addr,
            state,
            shutdown,
            join: Some(join),
        }
    }

    /// Run the accept loop until `shutdown` becomes `true`.
    pub fn serve_until(self, shutdown: Arc<AtomicBool>) {
        for incoming in self.listener.incoming() {
            if shutdown.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut stream) = incoming else {
                continue;
            };
            let current = self.state.active_connections.fetch_add(1, Ordering::AcqRel);
            if current >= self.state.config.max_concurrent_connections {
                self.state.active_connections.fetch_sub(1, Ordering::AcqRel);
                let _ = write_relay_frame(
                    &mut stream,
                    &RelayFrame::Error {
                        code: RelayErrorCode::CapacityExceeded,
                    },
                );
                continue;
            }
            let state = Arc::clone(&self.state);
            let shutdown_flag = Arc::clone(&shutdown);
            thread::spawn(move || {
                struct ConnectionGuard(Arc<RelayState>);
                impl Drop for ConnectionGuard {
                    fn drop(&mut self) {
                        self.0.active_connections.fetch_sub(1, Ordering::AcqRel);
                    }
                }
                let _guard = ConnectionGuard(Arc::clone(&state));
                handle_client(stream, &state, &shutdown_flag);
            });
        }
    }
}

fn handle_client(mut stream: TcpStream, state: &Arc<RelayState>, shutdown: &Arc<AtomicBool>) {
    let _ = stream.set_read_timeout(Some(state.config.handshake_timeout));
    let _ = stream.set_write_timeout(Some(state.config.handshake_timeout));
    let _ = stream.set_nodelay(true);

    let frame = match read_relay_frame(&mut stream) {
        Ok(frame) => frame,
        Err(_) => return,
    };

    match frame {
        RelayFrame::CreateRoom { max_peers } => {
            handle_create_room(stream, max_peers, state, shutdown);
        }
        RelayFrame::JoinRoom { room_code } => {
            handle_join_room(stream, &room_code, state);
        }
        RelayFrame::AcceptPeer {
            pair_id,
            host_token,
        } => {
            handle_accept_peer(stream, pair_id, host_token, state);
        }
        _ => {
            let _ = write_relay_frame(
                &mut stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::BadRequest,
                },
            );
        }
    }
}

fn handle_create_room(
    mut stream: TcpStream,
    requested_max_peers: u8,
    state: &Arc<RelayState>,
    shutdown: &Arc<AtomicBool>,
) {
    let max_peers = if requested_max_peers == 0 {
        state.config.max_peers_per_room.max(1)
    } else {
        usize::from(requested_max_peers)
            .min(state.config.max_peers_per_room.max(1))
            .max(1)
    };

    let (host_tx, host_rx) =
        mpsc::sync_channel::<u64>(state.config.max_pending_pairs_per_room.max(1));
    let active_peers = Arc::new(AtomicUsize::new(0));
    let mut host_token = [0u8; HOST_TOKEN_LEN];
    fill_random_bytes(&mut host_token);

    let room_code = {
        let Ok(mut rooms) = state.rooms.lock() else {
            return;
        };
        let now = Instant::now();
        rooms.retain(|_, room| !state.is_room_expired(room, now));
        if rooms.len() >= state.config.max_rooms {
            drop(rooms);
            let _ = write_relay_frame(
                &mut stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::CapacityExceeded,
                },
            );
            return;
        }

        let mut generated = None;
        for _ in 0..32 {
            let mut raw = [0u8; ROOM_CODE_RAW_LEN];
            fill_random_bytes(&mut raw);
            let candidate = format_room_code_from_bytes(&raw);
            if !rooms.contains_key(&candidate) {
                generated = Some(candidate);
                break;
            }
        }
        let Some(code) = generated else {
            drop(rooms);
            let _ = write_relay_frame(
                &mut stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::CapacityExceeded,
                },
            );
            return;
        };

        rooms.insert(
            code.clone(),
            RoomEntry {
                host_token,
                host_tx,
                last_activity: now,
                active_peers: Arc::clone(&active_peers),
                max_peers,
            },
        );
        code
    };

    struct RoomGuard {
        state: Arc<RelayState>,
        room_code: String,
    }
    impl Drop for RoomGuard {
        fn drop(&mut self) {
            self.state.cleanup_room(&self.room_code);
        }
    }
    let _room_guard = RoomGuard {
        state: Arc::clone(state),
        room_code: room_code.clone(),
    };

    if write_relay_frame(
        &mut stream,
        &RelayFrame::RoomCreated {
            room_code: room_code.clone(),
            host_token,
        },
    )
    .is_err()
    {
        return;
    }

    if stream.set_nonblocking(true).is_err() {
        return;
    }

    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }

        match host_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(pair_id) => {
                if write_frame_blocking(
                    &mut stream,
                    &RelayFrame::IncomingPeer { pair_id },
                    state.config.handshake_timeout,
                )
                .is_err()
                {
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }

        // Check for host disconnect (EOF) or host Heartbeat frames.
        let mut probe = [0u8; 1];
        match stream.peek(&mut probe) {
            Ok(0) => break,
            Ok(_) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(state.config.handshake_timeout));
                match read_relay_frame(&mut stream) {
                    Ok(RelayFrame::Heartbeat) => {
                        if let Ok(mut rooms) = state.rooms.lock()
                            && let Some(room) = rooms.get_mut(&room_code)
                        {
                            room.last_activity = Instant::now();
                        }
                    }
                    _ => break,
                }
                if stream.set_nonblocking(true).is_err() {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }

        // Enforce idle TTL when no peers are actively spliced through this room.
        if active_peers.load(Ordering::Acquire) == 0 {
            let expired = state
                .rooms
                .lock()
                .map(|rooms| {
                    rooms
                        .get(&room_code)
                        .is_none_or(|room| state.is_room_expired(room, Instant::now()))
                })
                .unwrap_or(true);
            if expired {
                break;
            }
        }
    }
}

fn write_frame_blocking(
    stream: &mut TcpStream,
    frame: &RelayFrame,
    timeout: Duration,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(timeout))?;
    let result = write_relay_frame(stream, frame);
    let _ = stream.set_nonblocking(true);
    result
}

fn handle_join_room(mut client_stream: TcpStream, raw_code: &str, state: &Arc<RelayState>) {
    let Ok(room_code) = normalize_room_code(raw_code) else {
        let _ = write_relay_frame(
            &mut client_stream,
            &RelayFrame::Error {
                code: RelayErrorCode::BadRequest,
            },
        );
        return;
    };

    let pair_id = state.next_pair_id.fetch_add(1, Ordering::Relaxed);
    let (host_stream_tx, host_stream_rx) = mpsc::sync_channel::<TcpStream>(1);

    let (host_tx, active_peers) = {
        let Ok(mut rooms) = state.rooms.lock() else {
            return;
        };
        let now = Instant::now();
        let Some(room) = rooms.get_mut(&room_code) else {
            drop(rooms);
            let _ = write_relay_frame(
                &mut client_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::NotFound,
                },
            );
            return;
        };
        if state.is_room_expired(room, now) {
            rooms.remove(&room_code);
            drop(rooms);
            let _ = write_relay_frame(
                &mut client_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::NotFound,
                },
            );
            return;
        }
        let pending_count = state.pending_for_room(&room_code);
        let active_count = room.active_peers.load(Ordering::Acquire);
        if active_count + pending_count >= room.max_peers
            || pending_count >= state.config.max_pending_pairs_per_room
        {
            drop(rooms);
            let _ = write_relay_frame(
                &mut client_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::RoomFull,
                },
            );
            return;
        }

        room.last_activity = now;
        let host_token = room.host_token;
        let host_tx = room.host_tx.clone();
        let active_peers = Arc::clone(&room.active_peers);

        if let Ok(mut pending) = state.pending_pairs.lock() {
            pending.insert(
                pair_id,
                PendingPair {
                    room_code: room_code.clone(),
                    host_token,
                    host_stream_tx,
                },
            );
        }
        (host_tx, active_peers)
    };

    if host_tx.try_send(pair_id).is_err() {
        if let Ok(mut pending) = state.pending_pairs.lock() {
            pending.remove(&pair_id);
        }
        let _ = write_relay_frame(
            &mut client_stream,
            &RelayFrame::Error {
                code: RelayErrorCode::NotFound,
            },
        );
        return;
    }

    let mut host_stream = match host_stream_rx.recv_timeout(state.config.pair_timeout) {
        Ok(stream) => stream,
        Err(RecvTimeoutError::Timeout) => {
            if let Ok(mut pending) = state.pending_pairs.lock() {
                pending.remove(&pair_id);
            }
            let _ = write_relay_frame(
                &mut client_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::Timeout,
                },
            );
            return;
        }
        Err(RecvTimeoutError::Disconnected) => {
            if let Ok(mut pending) = state.pending_pairs.lock() {
                pending.remove(&pair_id);
            }
            let _ = write_relay_frame(
                &mut client_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::NotFound,
                },
            );
            return;
        }
    };

    let _ = client_stream.set_read_timeout(None);
    let _ = client_stream.set_write_timeout(None);
    let _ = client_stream.set_nodelay(true);
    let _ = host_stream.set_read_timeout(None);
    let _ = host_stream.set_write_timeout(None);
    let _ = host_stream.set_nodelay(true);

    if write_relay_frame(&mut host_stream, &RelayFrame::Paired).is_err()
        || write_relay_frame(&mut client_stream, &RelayFrame::Paired).is_err()
    {
        return;
    }

    active_peers.fetch_add(1, Ordering::AcqRel);
    struct ActivePeerGuard {
        active_peers: Arc<AtomicUsize>,
        state: Arc<RelayState>,
        room_code: String,
    }
    impl Drop for ActivePeerGuard {
        fn drop(&mut self) {
            self.active_peers.fetch_sub(1, Ordering::AcqRel);
            if let Ok(mut rooms) = self.state.rooms.lock()
                && let Some(room) = rooms.get_mut(&self.room_code)
            {
                room.last_activity = Instant::now();
            }
        }
    }
    let _peer_guard = ActivePeerGuard {
        active_peers,
        state: Arc::clone(state),
        room_code,
    };

    splice_with_idle_timeout(client_stream, host_stream, state.config.idle_splice_timeout);
}

fn handle_accept_peer(
    mut host_stream: TcpStream,
    pair_id: u64,
    host_token: [u8; HOST_TOKEN_LEN],
    state: &Arc<RelayState>,
) {
    let tx = {
        let Ok(mut pending) = state.pending_pairs.lock() else {
            return;
        };
        let Some(entry) = pending.get(&pair_id) else {
            drop(pending);
            let _ = write_relay_frame(
                &mut host_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::NotFound,
                },
            );
            return;
        };
        if !constant_time_eq(&entry.host_token, &host_token) {
            drop(pending);
            let _ = write_relay_frame(
                &mut host_stream,
                &RelayFrame::Error {
                    code: RelayErrorCode::Unauthorized,
                },
            );
            return;
        }
        pending.remove(&pair_id).map(|entry| entry.host_stream_tx)
    };

    if let Some(tx) = tx {
        let _ = tx.send(host_stream);
    }
}

/// Transparently splice bytes between two TCP streams with clean half-close EOF propagation.
///
/// There is no idle limit: use [`splice_with_idle_timeout`] where a pair of
/// sockets must not be held open forever by peers that went away silently.
pub fn splice_bidirectional(mut left: TcpStream, mut right: TcpStream) {
    let Ok(mut left_read) = left.try_clone() else {
        return;
    };
    let Ok(mut right_write) = right.try_clone() else {
        return;
    };

    let forward = thread::spawn(move || {
        let _ = io::copy(&mut left_read, &mut right_write);
        let _ = right_write.shutdown(Shutdown::Write);
    });

    let _ = io::copy(&mut right, &mut left);
    let _ = left.shutdown(Shutdown::Write);
    let _ = forward.join();
}

/// Like [`splice_bidirectional`], but both streams are closed once no byte has
/// moved in either direction for `idle`, and a write that makes no progress for
/// `idle` fails the splice, so a peer that stops reading cannot hold it either.
///
/// Half-close still propagates: one side finishing its stream ends only that
/// direction, and the other keeps running until it ends or goes idle.
pub fn splice_with_idle_timeout(left: TcpStream, right: TcpStream, idle: Duration) {
    let (Ok(left_read), Ok(right_write), Ok(right_read), Ok(left_write)) = (
        left.try_clone(),
        right.try_clone(),
        right.try_clone(),
        left.try_clone(),
    ) else {
        return;
    };
    // Read timeouts are how an idle direction notices the other one is idle too.
    let poll = (idle / 4).clamp(Duration::from_millis(5), Duration::from_secs(1));
    for stream in [&left, &right] {
        let _ = stream.set_read_timeout(Some(poll));
        let _ = stream.set_write_timeout(Some(idle));
    }

    let clock = Arc::new(SpliceClock::new());
    let forward = {
        let clock = Arc::clone(&clock);
        thread::spawn(move || splice_direction(left_read, right_write, &clock, idle))
    };
    splice_direction(right_read, left_write, &clock, idle);
    let _ = forward.join();
}

/// When bytes last moved through a splice, shared by its two directions.
struct SpliceClock {
    started: Instant,
    last_millis: AtomicU64,
}

impl SpliceClock {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            last_millis: AtomicU64::new(0),
        }
    }

    fn moved(&self) {
        let now = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.last_millis.fetch_max(now, Ordering::AcqRel);
    }

    fn idle_for(&self) -> Duration {
        let now = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Duration::from_millis(now.saturating_sub(self.last_millis.load(Ordering::Acquire)))
    }
}

/// Copy `from` into `to` until end of stream, an error or the shared idle limit.
fn splice_direction(mut from: TcpStream, mut to: TcpStream, clock: &SpliceClock, idle: Duration) {
    let mut buffer = [0u8; 8 * 1024];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => {
                // This side is done: pass the end of stream on and let the
                // other direction finish on its own.
                let _ = to.shutdown(Shutdown::Write);
                return;
            }
            Ok(read) => {
                clock.moved();
                if to.write_all(&buffer[..read]).is_err() {
                    break;
                }
                clock.moved();
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                if clock.idle_for() >= idle {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    // Idle or broken: close both ends so the other direction stops too.
    let _ = from.shutdown(Shutdown::Both);
    let _ = to.shutdown(Shutdown::Both);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_accept_channel_splices_bytes_and_propagates_eof() {
        let server = RelayServer::bind(RelayConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            ..RelayConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let relay_addr = handle.local_addr();

        // Host creates room.
        let mut host_ctrl = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(&mut host_ctrl, &RelayFrame::CreateRoom { max_peers: 2 }).unwrap();
        let RelayFrame::RoomCreated {
            room_code,
            host_token,
        } = read_relay_frame(&mut host_ctrl).unwrap()
        else {
            panic!("expected RoomCreated");
        };
        assert_eq!(handle.active_rooms(), 1);

        // Client joins room in another thread.
        let join_code = room_code.clone();
        let client_thread = thread::spawn(move || {
            let mut client = TcpStream::connect(relay_addr).unwrap();
            write_relay_frame(
                &mut client,
                &RelayFrame::JoinRoom {
                    room_code: join_code,
                },
            )
            .unwrap();
            assert_eq!(read_relay_frame(&mut client).unwrap(), RelayFrame::Paired);
            client.write_all(b"hello-from-client").unwrap();
            client.flush().unwrap();
            let mut reply = [0u8; 15];
            client.read_exact(&mut reply).unwrap();
            assert_eq!(&reply, b"hello-from-host");
            client.shutdown(Shutdown::Write).unwrap();
            let mut eof = [0u8; 8];
            assert_eq!(client.read(&mut eof).unwrap(), 0);
        });

        // Host receives IncomingPeer and opens AcceptPeer channel.
        let RelayFrame::IncomingPeer { pair_id } = read_relay_frame(&mut host_ctrl).unwrap() else {
            panic!("expected IncomingPeer");
        };
        let mut host_data = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(
            &mut host_data,
            &RelayFrame::AcceptPeer {
                pair_id,
                host_token,
            },
        )
        .unwrap();
        assert_eq!(
            read_relay_frame(&mut host_data).unwrap(),
            RelayFrame::Paired
        );

        let mut incoming = [0u8; 17];
        host_data.read_exact(&mut incoming).unwrap();
        assert_eq!(&incoming, b"hello-from-client");
        host_data.write_all(b"hello-from-host").unwrap();
        host_data.flush().unwrap();
        host_data.shutdown(Shutdown::Write).unwrap();
        let mut eof = [0u8; 8];
        assert_eq!(host_data.read(&mut eof).unwrap(), 0);

        client_thread.join().unwrap();
        drop(host_ctrl);
    }

    #[test]
    fn bad_room_code_and_idle_room_expiry_are_rejected() {
        let server = RelayServer::bind(RelayConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            idle_room_ttl: Duration::from_millis(120),
            ..RelayConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let relay_addr = handle.local_addr();

        // Unknown valid room code -> NotFound.
        let mut c1 = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(
            &mut c1,
            &RelayFrame::JoinRoom {
                room_code: "ZZZZ-99".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(
            read_relay_frame(&mut c1).unwrap(),
            RelayFrame::Error {
                code: RelayErrorCode::NotFound
            }
        );

        // Create room, then let it expire idle.
        let mut host_ctrl = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(&mut host_ctrl, &RelayFrame::CreateRoom { max_peers: 2 }).unwrap();
        let RelayFrame::RoomCreated { room_code, .. } = read_relay_frame(&mut host_ctrl).unwrap()
        else {
            panic!("expected RoomCreated");
        };
        assert_eq!(handle.active_rooms(), 1);

        thread::sleep(Duration::from_millis(200));
        assert_eq!(handle.active_rooms(), 0);

        let mut c2 = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(&mut c2, &RelayFrame::JoinRoom { room_code }).unwrap();
        assert_eq!(
            read_relay_frame(&mut c2).unwrap(),
            RelayFrame::Error {
                code: RelayErrorCode::NotFound
            }
        );
    }
    /// Two connected loopback sockets: (the end a test holds, the end handed to the splice).
    fn socket_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
        let held = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (spliced, _) = listener.accept().unwrap();
        (held, spliced)
    }

    #[test]
    fn splice_ends_a_link_that_goes_idle_but_not_one_that_keeps_moving_bytes() {
        let (mut left, left_spliced) = socket_pair();
        let (mut right, right_spliced) = socket_pair();
        let idle = Duration::from_millis(300);
        let splice =
            thread::spawn(move || splice_with_idle_timeout(left_spliced, right_spliced, idle));
        right
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        left.set_read_timeout(Some(Duration::from_secs(3))).unwrap();

        // Traffic spaced well inside the limit keeps the link open far past it.
        let started = Instant::now();
        let mut round = 0u8;
        while started.elapsed() < Duration::from_millis(1000) {
            let sender = if round.is_multiple_of(2) {
                &mut left
            } else {
                &mut right
            };
            sender.write_all(&[round]).unwrap();
            let mut byte = [0u8; 1];
            if round.is_multiple_of(2) {
                right.read_exact(&mut byte).unwrap();
            } else {
                left.read_exact(&mut byte).unwrap();
            }
            assert_eq!(byte[0], round);
            assert!(!splice.is_finished(), "an active link was ended");
            round = round.wrapping_add(1);
            thread::sleep(Duration::from_millis(80));
        }

        // Then silence: both ends see the stream end, and the splice returns.
        let silent_since = Instant::now();
        let mut scratch = [0u8; 8];
        assert_eq!(left.read(&mut scratch).unwrap_or(0), 0);
        assert_eq!(right.read(&mut scratch).unwrap_or(0), 0);
        assert!(
            silent_since.elapsed() < Duration::from_secs(3),
            "an idle link was held open"
        );
        splice.join().unwrap();
    }

    #[test]
    fn splice_with_an_idle_limit_still_propagates_a_half_close() {
        let (mut left, left_spliced) = socket_pair();
        let (mut right, right_spliced) = socket_pair();
        let splice = thread::spawn(move || {
            splice_with_idle_timeout(left_spliced, right_spliced, Duration::from_secs(30));
        });
        right
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        left.set_read_timeout(Some(Duration::from_secs(3))).unwrap();

        left.write_all(b"last words").unwrap();
        left.shutdown(Shutdown::Write).unwrap();
        let mut received = Vec::new();
        right.read_to_end(&mut received).unwrap();
        assert_eq!(received, b"last words");

        // The other direction is still open after the first one ended.
        right.write_all(b"reply").unwrap();
        let mut reply = [0u8; 5];
        left.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"reply");
        right.shutdown(Shutdown::Write).unwrap();
        let mut end = [0u8; 1];
        assert_eq!(left.read(&mut end).unwrap(), 0);
        splice.join().unwrap();
    }

    #[test]
    fn a_paired_relay_connection_that_goes_silent_is_closed_by_the_server() {
        let server = RelayServer::bind(RelayConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            idle_splice_timeout: Duration::from_millis(400),
            ..RelayConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let relay_addr = handle.local_addr();

        let mut host_ctrl = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(&mut host_ctrl, &RelayFrame::CreateRoom { max_peers: 2 }).unwrap();
        let RelayFrame::RoomCreated {
            room_code,
            host_token,
        } = read_relay_frame(&mut host_ctrl).unwrap()
        else {
            panic!("expected RoomCreated");
        };
        let mut client = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(&mut client, &RelayFrame::JoinRoom { room_code }).unwrap();
        let RelayFrame::IncomingPeer { pair_id } = read_relay_frame(&mut host_ctrl).unwrap() else {
            panic!("expected IncomingPeer");
        };
        let mut host_data = TcpStream::connect(relay_addr).unwrap();
        write_relay_frame(
            &mut host_data,
            &RelayFrame::AcceptPeer {
                pair_id,
                host_token,
            },
        )
        .unwrap();
        assert_eq!(
            read_relay_frame(&mut host_data).unwrap(),
            RelayFrame::Paired
        );
        assert_eq!(read_relay_frame(&mut client).unwrap(), RelayFrame::Paired);

        // Neither side says anything: the relay must let go of both sockets.
        let started = Instant::now();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        host_data
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut scratch = [0u8; 8];
        assert_eq!(client.read(&mut scratch).unwrap_or(0), 0);
        assert_eq!(host_data.read(&mut scratch).unwrap_or(0), 0);
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "the relay held a silent pair open for {:?}",
            started.elapsed()
        );
    }
}

//! Stateless bounded-memory HTTP/1.1 JSON public server directory.
//!
//! Endpoints:
//! - `POST /v1/lobbies` — register or heartbeat a lobby (bearer token auth for updates)
//! - `GET /v1/lobbies` — list active non-expired lobbies
//! - `DELETE /v1/lobbies/{id}` — clean deregistration with bearer token
//! - `GET /healthz` — health probe

use crate::protocol::{
    LobbyListResponse, LobbyListing, LobbyRegistration, RegisterResponse, validate_lobby_id,
    validate_secret_token,
};
use crate::random::{constant_time_eq, random_hex_token};
use serde_json::json;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Configuration for [`DirectoryServer`].
#[derive(Clone, Debug)]
pub struct DirectoryConfig {
    pub bind_addr: SocketAddr,
    pub lobby_ttl: Duration,
    pub max_lobbies: usize,
    pub max_body_bytes: usize,
    pub max_header_bytes: usize,
    /// Longest a single read or write may wait.
    pub io_timeout: Duration,
    pub max_concurrent_connections: usize,
    /// Total time one request (headers and body) may take to arrive, however
    /// slowly its bytes trickle in. `io_timeout` alone would let a client that
    /// sends one byte per interval hold a connection indefinitely.
    pub request_deadline: Duration,
    /// Connections one remote address may hold open at once.
    pub max_connections_per_ip: usize,
    /// `POST /v1/lobbies` requests one remote address may make per minute.
    pub max_posts_per_ip_per_minute: u32,
}

impl Default for DirectoryConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 8080)),
            lobby_ttl: Duration::from_secs(60),
            max_lobbies: 256,
            max_body_bytes: 4096,
            max_header_bytes: 8192,
            io_timeout: Duration::from_secs(5),
            max_concurrent_connections: 128,
            request_deadline: Duration::from_secs(10),
            max_connections_per_ip: 8,
            max_posts_per_ip_per_minute: 30,
        }
    }
}

struct StoredLobby {
    registration: LobbyRegistration,
    secret_token: String,
    updated_at: Instant,
}

/// One address's `POST /v1/lobbies` count in the current minute.
struct PostWindow {
    started: Instant,
    count: u32,
}

/// Addresses tracked for rate limiting at most; a full table forgets expired
/// windows first and refuses nobody for being unknown.
const MAX_TRACKED_ADDRESSES: usize = 4096;
const POST_WINDOW: Duration = Duration::from_secs(60);

struct DirectoryState {
    config: DirectoryConfig,
    lobbies: Mutex<HashMap<String, StoredLobby>>,
    active_connections: AtomicUsize,
    /// Open connections per remote address.
    connections_by_ip: Mutex<HashMap<IpAddr, usize>>,
    /// Lobby registrations per remote address in the current window.
    posts_by_ip: Mutex<HashMap<IpAddr, PostWindow>>,
}

impl DirectoryState {
    /// Count one more connection from `ip`, or refuse it at the per-address cap.
    fn admit_ip(&self, ip: IpAddr) -> bool {
        let Ok(mut connections) = self.connections_by_ip.lock() else {
            return false;
        };
        let held = connections.entry(ip).or_insert(0);
        if *held >= self.config.max_connections_per_ip {
            return false;
        }
        *held += 1;
        true
    }

    fn release_ip(&self, ip: IpAddr) {
        if let Ok(mut connections) = self.connections_by_ip.lock()
            && let Some(held) = connections.get_mut(&ip)
        {
            *held = held.saturating_sub(1);
            if *held == 0 {
                connections.remove(&ip);
            }
        }
    }

    /// Count one lobby registration from `ip` in its current window; false
    /// once it has used up its share. An unknown address is never refused for
    /// want of room in the table.
    fn allow_post(&self, ip: Option<IpAddr>, now: Instant) -> bool {
        let Some(ip) = ip else {
            return true;
        };
        let Ok(mut windows) = self.posts_by_ip.lock() else {
            return true;
        };
        if windows.len() >= MAX_TRACKED_ADDRESSES && !windows.contains_key(&ip) {
            windows.retain(|_, w| now.saturating_duration_since(w.started) < POST_WINDOW);
        }
        let window = windows.entry(ip).or_insert(PostWindow {
            started: now,
            count: 0,
        });
        if now.saturating_duration_since(window.started) >= POST_WINDOW {
            window.started = now;
            window.count = 0;
        }
        if window.count >= self.config.max_posts_per_ip_per_minute {
            return false;
        }
        window.count += 1;
        true
    }

    fn prune_expired(lobbies: &mut HashMap<String, StoredLobby>, ttl: Duration, now: Instant) {
        lobbies.retain(|_, entry| now.saturating_duration_since(entry.updated_at) <= ttl);
    }

    fn to_listing(entry: &StoredLobby, ttl: Duration, now: Instant) -> LobbyListing {
        let elapsed = now.saturating_duration_since(entry.updated_at);
        let remaining = ttl.saturating_sub(elapsed).as_secs();
        LobbyListing {
            id: entry.registration.id.clone(),
            name: entry.registration.name.clone(),
            map: entry.registration.map.clone(),
            players: entry.registration.players,
            max_players: entry.registration.max_players,
            engine_version: entry.registration.engine_version.clone(),
            join_mode: entry.registration.join_mode.clone(),
            has_password: entry.registration.has_password,
            ttl_remaining_secs: remaining,
        }
    }
}

/// Bound HTTP/1.1 directory server ready to serve requests.
pub struct DirectoryServer {
    listener: TcpListener,
    local_addr: SocketAddr,
    state: Arc<DirectoryState>,
}

/// Running background handle returned by [`DirectoryServer::spawn`].
pub struct DirectoryHandle {
    local_addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl DirectoryHandle {
    /// Local socket address the directory is listening on.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// HTTP base URL for loopback/local clients (e.g. `http://127.0.0.1:12345`).
    pub fn base_url(&self) -> String {
        format!("http://{}", self.local_addr)
    }

    /// Stop accepting new connections and wait for the accept loop to exit.
    pub fn shutdown(&mut self) {
        if !self.shutdown.swap(true, Ordering::SeqCst) {
            let _ = TcpStream::connect_timeout(&self.local_addr, Duration::from_millis(200));
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for DirectoryHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl DirectoryServer {
    /// Bind the directory server to `config.bind_addr`.
    pub fn bind(config: DirectoryConfig) -> io::Result<Self> {
        let listener = TcpListener::bind(config.bind_addr)?;
        let local_addr = listener.local_addr()?;
        let state = Arc::new(DirectoryState {
            config,
            lobbies: Mutex::new(HashMap::new()),
            active_connections: AtomicUsize::new(0),
            connections_by_ip: Mutex::new(HashMap::new()),
            posts_by_ip: Mutex::new(HashMap::new()),
        });
        Ok(Self {
            listener,
            local_addr,
            state,
        })
    }

    /// Actual bound socket address (useful when binding `:0`).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Run the server on a background thread and return a stoppable handle.
    pub fn spawn(self) -> DirectoryHandle {
        let local_addr = self.local_addr;
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let join = thread::spawn(move || {
            self.serve_until(flag);
        });
        DirectoryHandle {
            local_addr,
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
                let _ = write_json_response(
                    &mut stream,
                    503,
                    "Service Unavailable",
                    &json!({"error": "server busy"}),
                );
                continue;
            }
            let peer = stream.peer_addr().ok().map(|addr| addr.ip().to_canonical());
            if let Some(ip) = peer
                && !self.state.admit_ip(ip)
            {
                self.state.active_connections.fetch_sub(1, Ordering::AcqRel);
                let _ = write_json_response_with(
                    &mut stream,
                    429,
                    "Too Many Requests",
                    "Retry-After: 5\r\n",
                    &json!({"error": "too many connections from this address"}),
                );
                continue;
            }
            let state = Arc::clone(&self.state);
            thread::spawn(move || {
                struct ConnectionGuard(Arc<DirectoryState>, Option<IpAddr>);
                impl Drop for ConnectionGuard {
                    fn drop(&mut self) {
                        self.0.active_connections.fetch_sub(1, Ordering::AcqRel);
                        if let Some(ip) = self.1 {
                            self.0.release_ip(ip);
                        }
                    }
                }
                let _guard = ConnectionGuard(Arc::clone(&state), peer);
                handle_connection(stream, &state, peer);
            });
        }
    }
}

struct ParsedRequest {
    method: String,
    path: String,
    bearer_token: Option<String>,
    body: Vec<u8>,
}

enum ParseError {
    BadRequest(&'static str),
    PayloadTooLarge,
    HeadersTooLarge,
    NotImplemented(&'static str),
    /// The request did not arrive within the total request deadline.
    Timeout,
    Io,
}

fn handle_connection(mut stream: TcpStream, state: &DirectoryState, peer: Option<IpAddr>) {
    let _ = stream.set_read_timeout(Some(state.config.io_timeout));
    let _ = stream.set_write_timeout(Some(state.config.io_timeout));
    let _ = stream.set_nodelay(true);

    let request = match read_http_request(&mut stream, &state.config) {
        Ok(req) => req,
        Err(ParseError::Io) => return,
        Err(ParseError::BadRequest(msg)) => {
            let _ = write_json_response(&mut stream, 400, "Bad Request", &json!({"error": msg}));
            graceful_close(&mut stream);
            return;
        }
        Err(ParseError::PayloadTooLarge) => {
            let _ = write_json_response(
                &mut stream,
                413,
                "Payload Too Large",
                &json!({"error": "request body exceeds size limit"}),
            );
            graceful_close(&mut stream);
            return;
        }
        Err(ParseError::HeadersTooLarge) => {
            let _ = write_json_response(
                &mut stream,
                431,
                "Request Header Fields Too Large",
                &json!({"error": "request headers exceed size limit"}),
            );
            graceful_close(&mut stream);
            return;
        }
        Err(ParseError::NotImplemented(msg)) => {
            let _ =
                write_json_response(&mut stream, 501, "Not Implemented", &json!({"error": msg}));
            graceful_close(&mut stream);
            return;
        }
        Err(ParseError::Timeout) => {
            let _ = write_json_response(
                &mut stream,
                408,
                "Request Timeout",
                &json!({"error": "request not received in time"}),
            );
            graceful_close(&mut stream);
            return;
        }
    };

    route_request(&mut stream, request, state, peer);
}

/// Allow the next read to wait only for what is left of the request deadline.
fn arm_read(
    stream: &TcpStream,
    deadline: Instant,
    config: &DirectoryConfig,
) -> Result<(), ParseError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(ParseError::Timeout);
    }
    stream
        .set_read_timeout(Some(remaining.min(config.io_timeout)))
        .map_err(|_| ParseError::Io)
}

/// A failed read: waiting too long is a timeout, anything else a dead peer.
fn read_failure(err: &io::Error) -> ParseError {
    match err.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => ParseError::Timeout,
        _ => ParseError::Io,
    }
}

fn read_http_request(
    stream: &mut TcpStream,
    config: &DirectoryConfig,
) -> Result<ParsedRequest, ParseError> {
    let deadline = Instant::now() + config.request_deadline;
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if let Some(pos) = find_header_end(&buffer) {
            break pos;
        }
        if buffer.len() >= config.max_header_bytes {
            return Err(ParseError::HeadersTooLarge);
        }
        let max_read = (config.max_header_bytes - buffer.len()).min(chunk.len());
        arm_read(stream, deadline, config)?;
        match stream.read(&mut chunk[..max_read]) {
            Ok(0) => return Err(ParseError::Io),
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(read_failure(&err)),
        }
    };

    let header_bytes = &buffer[..header_end];
    let header_text =
        std::str::from_utf8(header_bytes).map_err(|_| ParseError::BadRequest("invalid UTF-8"))?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(ParseError::BadRequest("missing request line"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(ParseError::BadRequest("missing method"))?
        .to_owned();
    let raw_target = parts
        .next()
        .ok_or(ParseError::BadRequest("missing target"))?;
    let version = parts
        .next()
        .ok_or(ParseError::BadRequest("missing HTTP version"))?;
    if parts.next().is_some() || (version != "HTTP/1.1" && version != "HTTP/1.0") {
        return Err(ParseError::BadRequest("unsupported HTTP request line"));
    }

    let path = raw_target
        .split_once('?')
        .map_or(raw_target, |(p, _)| p)
        .to_owned();

    let mut content_length: Option<usize> = None;
    let mut bearer_token: Option<String> = None;

    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(ParseError::BadRequest("malformed header"));
        };
        let name_trimmed = name.trim();
        let value_trimmed = value.trim();
        if name_trimmed.eq_ignore_ascii_case("content-length") {
            let parsed: usize = value_trimmed
                .parse()
                .map_err(|_| ParseError::BadRequest("invalid content-length"))?;
            if let Some(prev) = content_length
                && prev != parsed
            {
                return Err(ParseError::BadRequest("conflicting content-length"));
            }
            if parsed > config.max_body_bytes {
                return Err(ParseError::PayloadTooLarge);
            }
            content_length = Some(parsed);
        } else if name_trimmed.eq_ignore_ascii_case("transfer-encoding") {
            return Err(ParseError::NotImplemented(
                "transfer-encoding is not supported",
            ));
        } else if name_trimmed.eq_ignore_ascii_case("authorization")
            && let Some((scheme, token)) = value_trimmed.split_once(' ')
            && scheme.eq_ignore_ascii_case("bearer")
        {
            bearer_token = Some(token.trim().to_owned());
        }
    }

    let expected_len = content_length.unwrap_or(0);
    let body_start = header_end + 4;
    let extra = &buffer[body_start..];
    if extra.len() > config.max_body_bytes || (content_length.is_none() && !extra.is_empty()) {
        if extra.len() > config.max_body_bytes {
            return Err(ParseError::PayloadTooLarge);
        }
        return Err(ParseError::BadRequest("body requires content-length"));
    }

    let mut body = Vec::with_capacity(expected_len);
    let take_initial = extra.len().min(expected_len);
    body.extend_from_slice(&extra[..take_initial]);
    while body.len() < expected_len {
        let remaining = expected_len - body.len();
        let to_read = remaining.min(chunk.len());
        arm_read(stream, deadline, config)?;
        match stream.read(&mut chunk[..to_read]) {
            Ok(0) => return Err(ParseError::BadRequest("truncated request body")),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(read_failure(&err)),
        }
    }

    Ok(ParsedRequest {
        method,
        path,
        bearer_token,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn route_request(
    stream: &mut TcpStream,
    req: ParsedRequest,
    state: &DirectoryState,
    peer: Option<IpAddr>,
) {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/healthz") => {
            let now = Instant::now();
            let active_lobbies = {
                let Ok(mut lobbies) = state.lobbies.lock() else {
                    let _ = write_json_response(
                        stream,
                        500,
                        "Internal Server Error",
                        &json!({"error": "state lock poisoned"}),
                    );
                    return;
                };
                DirectoryState::prune_expired(&mut lobbies, state.config.lobby_ttl, now);
                lobbies.len()
            };
            let _ = write_json_response(
                stream,
                200,
                "OK",
                &json!({"status": "ok", "active_lobbies": active_lobbies}),
            );
        }
        (_, "/healthz") => {
            let _ = write_json_response(
                stream,
                405,
                "Method Not Allowed",
                &json!({"error": "method not allowed"}),
            );
        }
        ("GET", "/v1/lobbies") => {
            let now = Instant::now();
            let listings = {
                let Ok(mut lobbies) = state.lobbies.lock() else {
                    let _ = write_json_response(
                        stream,
                        500,
                        "Internal Server Error",
                        &json!({"error": "state lock poisoned"}),
                    );
                    return;
                };
                DirectoryState::prune_expired(&mut lobbies, state.config.lobby_ttl, now);
                let mut entries: Vec<LobbyListing> = lobbies
                    .values()
                    .map(|entry| DirectoryState::to_listing(entry, state.config.lobby_ttl, now))
                    .collect();
                entries.sort_by(|a, b| a.id.cmp(&b.id));
                entries
            };
            let response = LobbyListResponse { lobbies: listings };
            let _ = write_json_response(stream, 200, "OK", &response);
        }
        ("POST", "/v1/lobbies") => {
            if !state.allow_post(peer, Instant::now()) {
                let _ = write_json_response_with(
                    stream,
                    429,
                    "Too Many Requests",
                    "Retry-After: 30\r\n",
                    &json!({"error": "too many registrations from this address"}),
                );
                return;
            }
            handle_post_lobby(stream, &req, state);
        }
        (_, "/v1/lobbies") => {
            let _ = write_json_response(
                stream,
                405,
                "Method Not Allowed",
                &json!({"error": "method not allowed"}),
            );
        }
        ("DELETE", path) if path.starts_with("/v1/lobbies/") => {
            let id = &path["/v1/lobbies/".len()..];
            handle_delete_lobby(stream, id, req.bearer_token.as_deref(), state);
        }
        (_, path) if path.starts_with("/v1/lobbies/") => {
            let _ = write_json_response(
                stream,
                405,
                "Method Not Allowed",
                &json!({"error": "method not allowed"}),
            );
        }
        _ => {
            let _ = write_json_response(stream, 404, "Not Found", &json!({"error": "not found"}));
        }
    }
}

fn handle_post_lobby(stream: &mut TcpStream, req: &ParsedRequest, state: &DirectoryState) {
    let parsed: LobbyRegistration = match serde_json::from_slice(&req.body) {
        Ok(reg) => reg,
        Err(_) => {
            let _ = write_json_response(
                stream,
                400,
                "Bad Request",
                &json!({"error": "invalid JSON lobby payload"}),
            );
            return;
        }
    };
    let registration = match parsed.validate_and_normalize() {
        Ok(valid) => valid,
        Err(err) => {
            let _ = write_json_response(
                stream,
                400,
                "Bad Request",
                &json!({"error": err.to_string()}),
            );
            return;
        }
    };

    let now = Instant::now();
    let Ok(mut lobbies) = state.lobbies.lock() else {
        let _ = write_json_response(
            stream,
            500,
            "Internal Server Error",
            &json!({"error": "state lock poisoned"}),
        );
        return;
    };
    DirectoryState::prune_expired(&mut lobbies, state.config.lobby_ttl, now);

    if let Some(existing) = lobbies.get_mut(&registration.id) {
        let Some(provided) = req.bearer_token.as_deref() else {
            let _ = write_json_response(
                stream,
                401,
                "Unauthorized",
                &json!({"error": "bearer token required to update existing lobby"}),
            );
            return;
        };
        if !constant_time_eq(existing.secret_token.as_bytes(), provided.as_bytes()) {
            let _ = write_json_response(
                stream,
                403,
                "Forbidden",
                &json!({"error": "invalid bearer token"}),
            );
            return;
        }
        existing.registration = registration;
        existing.updated_at = now;
        let listing = DirectoryState::to_listing(existing, state.config.lobby_ttl, now);
        let response = RegisterResponse {
            lobby: listing,
            secret_token: existing.secret_token.clone(),
        };
        let _ = write_json_response(stream, 200, "OK", &response);
        return;
    }

    if lobbies.len() >= state.config.max_lobbies {
        let _ = write_json_response(
            stream,
            503,
            "Service Unavailable",
            &json!({"error": "directory lobby capacity reached"}),
        );
        return;
    }

    let secret_token = match req.bearer_token.as_deref() {
        Some(token) => {
            if let Err(err) = validate_secret_token(token) {
                let _ = write_json_response(
                    stream,
                    400,
                    "Bad Request",
                    &json!({"error": err.to_string()}),
                );
                return;
            }
            token.to_owned()
        }
        None => random_hex_token(16),
    };

    let id = registration.id.clone();
    let stored = StoredLobby {
        registration,
        secret_token: secret_token.clone(),
        updated_at: now,
    };
    let listing = DirectoryState::to_listing(&stored, state.config.lobby_ttl, now);
    lobbies.insert(id, stored);

    let response = RegisterResponse {
        lobby: listing,
        secret_token,
    };
    let _ = write_json_response(stream, 201, "Created", &response);
}

fn handle_delete_lobby(
    stream: &mut TcpStream,
    id: &str,
    bearer_token: Option<&str>,
    state: &DirectoryState,
) {
    if let Err(err) = validate_lobby_id(id) {
        let _ = write_json_response(
            stream,
            400,
            "Bad Request",
            &json!({"error": err.to_string()}),
        );
        return;
    }

    let now = Instant::now();
    let Ok(mut lobbies) = state.lobbies.lock() else {
        let _ = write_json_response(
            stream,
            500,
            "Internal Server Error",
            &json!({"error": "state lock poisoned"}),
        );
        return;
    };
    DirectoryState::prune_expired(&mut lobbies, state.config.lobby_ttl, now);

    let Some(existing) = lobbies.get(id) else {
        let _ = write_json_response(
            stream,
            404,
            "Not Found",
            &json!({"error": "lobby not found"}),
        );
        return;
    };
    let Some(provided) = bearer_token else {
        let _ = write_json_response(
            stream,
            401,
            "Unauthorized",
            &json!({"error": "bearer token required"}),
        );
        return;
    };
    if !constant_time_eq(existing.secret_token.as_bytes(), provided.as_bytes()) {
        let _ = write_json_response(
            stream,
            403,
            "Forbidden",
            &json!({"error": "invalid bearer token"}),
        );
        return;
    }
    lobbies.remove(id);
    let _ = write_no_content_response(stream);
}

fn write_json_response<T: serde::Serialize>(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &T,
) -> io::Result<()> {
    write_json_response_with(stream, status, reason, "", body)
}

/// `extra_headers` is zero or more complete `Name: value\r\n` lines.
fn write_json_response_with<T: serde::Serialize>(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    extra_headers: &str,
    body: &T,
) -> io::Result<()> {
    let payload =
        serde_json::to_vec(body).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{extra_headers}Connection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&payload)?;
    stream.flush()
}

fn write_no_content_response(stream: &mut TcpStream) -> io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
    )?;
    stream.flush()
}

/// Half-close write side and drain a bounded prefix of unread client bytes so
/// the TCP stack sends a clean FIN instead of RST after an early 4xx/5xx error.
fn graceful_close(stream: &mut TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let mut discard = [0u8; 1024];
    let mut drained = 0usize;
    while drained < 8192 {
        match stream.read(&mut discard) {
            Ok(0) | Err(_) => break,
            Ok(n) => drained += n,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::JoinMode;

    fn raw_http(addr: SocketAddr, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        stream.flush().unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let status = response
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let body = response
            .split_once("\r\n\r\n")
            .map_or("", |(_, b)| b)
            .to_owned();
        (status, body)
    }

    fn sample_lobby(id: &str) -> LobbyRegistration {
        LobbyRegistration {
            id: id.to_owned(),
            name: "Metro Night".to_owned(),
            map: "downtown".to_owned(),
            players: 1,
            max_players: 4,
            engine_version: "0.1.0".to_owned(),
            join_mode: JoinMode::Relay {
                room_code: "abcd23".to_owned(),
            },
            has_password: false,
        }
    }

    #[test]
    fn register_list_heartbeat_delete_and_auth() {
        let server = DirectoryServer::bind(DirectoryConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            ..DirectoryConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let addr = handle.local_addr();

        let (status, body) = raw_http(addr, "GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, 200);
        assert!(body.contains("\"status\":\"ok\""));

        let payload = serde_json::to_string(&sample_lobby("room-1")).unwrap();
        let req = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let (status, body) = raw_http(addr, &req);
        assert_eq!(status, 201);
        let registered: RegisterResponse = serde_json::from_str(&body).unwrap();
        assert_eq!(registered.lobby.id, "room-1");
        assert_eq!(
            registered.lobby.join_mode,
            JoinMode::Relay {
                room_code: "ABCD-23".to_owned()
            }
        );

        let (status, body) = raw_http(addr, "GET /v1/lobbies HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, 200);
        assert!(!body.contains(&registered.secret_token));
        let listed: LobbyListResponse = serde_json::from_str(&body).unwrap();
        assert_eq!(listed.lobbies.len(), 1);
        assert_eq!(listed.lobbies[0].id, "room-1");

        // Heartbeat without token fails with 401.
        let (status, _) = raw_http(addr, &req);
        assert_eq!(status, 401);

        // Heartbeat with wrong token fails with 403.
        let wrong_req = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer wrongtoken0123456789\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let (status, _) = raw_http(addr, &wrong_req);
        assert_eq!(status, 403);

        // Heartbeat with valid token updates player count.
        let mut updated = sample_lobby("room-1");
        updated.players = 3;
        let updated_json = serde_json::to_string(&updated).unwrap();
        let ok_update = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{}",
            registered.secret_token,
            updated_json.len(),
            updated_json
        );
        let (status, body) = raw_http(addr, &ok_update);
        assert_eq!(status, 200);
        let updated_resp: RegisterResponse = serde_json::from_str(&body).unwrap();
        assert_eq!(updated_resp.lobby.players, 3);

        // Delete with wrong token fails.
        let bad_del = "DELETE /v1/lobbies/room-1 HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer nope\r\n\r\n";
        let (status, _) = raw_http(addr, bad_del);
        assert_eq!(status, 403);

        // Delete with right token succeeds.
        let good_del = format!(
            "DELETE /v1/lobbies/room-1 HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\n\r\n",
            registered.secret_token
        );
        let (status, _) = raw_http(addr, &good_del);
        assert_eq!(status, 204);

        let (status, body) = raw_http(addr, "GET /v1/lobbies HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, 200);
        let listed: LobbyListResponse = serde_json::from_str(&body).unwrap();
        assert!(listed.lobbies.is_empty());
    }

    #[test]
    fn rejects_oversized_body_and_invalid_payloads_and_expires_ttl() {
        let server = DirectoryServer::bind(DirectoryConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            lobby_ttl: Duration::from_millis(120),
            max_lobbies: 1,
            max_body_bytes: 512,
            ..DirectoryConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let addr = handle.local_addr();

        // Oversized body rejected with 413.
        let big = "a".repeat(1024);
        let big_req = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            big.len(),
            big
        );
        let (status, _) = raw_http(addr, &big_req);
        assert_eq!(status, 413);

        // Invalid players > max_players rejected with 400.
        let mut bad = sample_lobby("bad-1");
        bad.players = 5;
        bad.max_players = 4;
        let bad_json = serde_json::to_string(&bad).unwrap();
        let bad_req = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            bad_json.len(),
            bad_json
        );
        let (status, _) = raw_http(addr, &bad_req);
        assert_eq!(status, 400);

        // Register 1st lobby -> 201; 2nd exceeds max_lobbies -> 503.
        let p1 = serde_json::to_string(&sample_lobby("cap-1")).unwrap();
        let req1 = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            p1.len(),
            p1
        );
        assert_eq!(raw_http(addr, &req1).0, 201);

        let p2 = serde_json::to_string(&sample_lobby("cap-2")).unwrap();
        let req2 = format!(
            "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            p2.len(),
            p2
        );
        assert_eq!(raw_http(addr, &req2).0, 503);

        // Wait past TTL -> expired lobby pruned and 2nd lobby now succeeds.
        thread::sleep(Duration::from_millis(160));
        let (status, body) = raw_http(addr, "GET /v1/lobbies HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, 200);
        let listed: LobbyListResponse = serde_json::from_str(&body).unwrap();
        assert!(listed.lobbies.is_empty());
        assert_eq!(raw_http(addr, &req2).0, 201);
    }
    fn status_of(response: &str) -> u16 {
        response
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0)
    }

    #[test]
    fn a_request_that_trickles_in_is_cut_off_at_the_total_deadline() {
        let server = DirectoryServer::bind(DirectoryConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            request_deadline: Duration::from_millis(400),
            ..DirectoryConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let addr = handle.local_addr();

        // One header byte every 40 ms never trips the per-read timeout.
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(1)))
            .unwrap();
        stream
            .write_all(b"GET /healthz HTTP/1.1\r\nX-Slow: ")
            .unwrap();
        let started = Instant::now();
        let mut response = Vec::new();
        let mut scratch = [0u8; 512];
        let closed = loop {
            if started.elapsed() > Duration::from_secs(5) {
                break false;
            }
            if stream.write_all(b"a").is_err() {
                break true;
            }
            match stream.read(&mut scratch) {
                Ok(0) => break true,
                Ok(read) => response.extend_from_slice(&scratch[..read]),
                Err(_) => {}
            }
            thread::sleep(Duration::from_millis(40));
        };
        assert!(closed, "a trickling request was never cut off");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "took {:?}",
            started.elapsed()
        );
        let response = String::from_utf8_lossy(&response);
        assert!(
            response.is_empty() || status_of(&response) == 408,
            "{response}"
        );

        // The server is unharmed.
        let (status, _) = raw_http(addr, "GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, 200);
    }

    #[test]
    fn one_address_cannot_hold_more_than_its_share_of_connections() {
        let server = DirectoryServer::bind(DirectoryConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            max_connections_per_ip: 2,
            ..DirectoryConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let addr = handle.local_addr();

        let first = TcpStream::connect(addr).unwrap();
        let _second = TcpStream::connect(addr).unwrap();
        // Let the server take both before the third arrives.
        thread::sleep(Duration::from_millis(100));
        let mut third = TcpStream::connect(addr).unwrap();
        third
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut response = String::new();
        let _ = third.read_to_string(&mut response);
        assert_eq!(status_of(&response), 429, "{response}");
        assert!(response.contains("Retry-After"), "{response}");

        // Closing one frees its share.
        drop(first);
        let started = Instant::now();
        loop {
            let (status, _) = raw_http(addr, "GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n");
            if status == 200 {
                break;
            }
            assert_eq!(status, 429);
            assert!(started.elapsed() < Duration::from_secs(5), "never freed");
            thread::sleep(Duration::from_millis(25));
        }
    }

    #[test]
    fn lobby_registrations_are_rate_limited_per_address() {
        let server = DirectoryServer::bind(DirectoryConfig {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            max_posts_per_ip_per_minute: 3,
            ..DirectoryConfig::default()
        })
        .unwrap();
        let handle = server.spawn();
        let addr = handle.local_addr();

        let post = |id: &str| {
            let payload = serde_json::to_string(&sample_lobby(id)).unwrap();
            raw_http(
                addr,
                &format!(
                    "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
                    payload.len(),
                    payload
                ),
            )
            .0
        };
        for id in ["rate-1", "rate-2", "rate-3"] {
            assert_eq!(post(id), 201, "{id}");
        }
        assert_eq!(post("rate-4"), 429);
        // Reading the list is not limited, and the registered lobbies stay.
        let (status, body) = raw_http(addr, "GET /v1/lobbies HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert_eq!(status, 200);
        let listed: LobbyListResponse = serde_json::from_str(&body).unwrap();
        assert_eq!(listed.lobbies.len(), 3);
    }

    #[test]
    fn the_post_window_resets_and_untracked_addresses_are_never_refused() {
        let state = DirectoryState {
            config: DirectoryConfig {
                max_posts_per_ip_per_minute: 2,
                ..DirectoryConfig::default()
            },
            lobbies: Mutex::new(HashMap::new()),
            active_connections: AtomicUsize::new(0),
            connections_by_ip: Mutex::new(HashMap::new()),
            posts_by_ip: Mutex::new(HashMap::new()),
        };
        let ip: IpAddr = [192, 0, 2, 7].into();
        let start = Instant::now();
        assert!(state.allow_post(Some(ip), start));
        assert!(state.allow_post(Some(ip), start));
        assert!(!state.allow_post(Some(ip), start + Duration::from_secs(30)));
        assert!(state.allow_post(Some(ip), start + POST_WINDOW));
        assert!(state.allow_post(None, start));
    }
}

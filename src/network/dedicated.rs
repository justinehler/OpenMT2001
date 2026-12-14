//! Dedicated headless multiplayer server configuration, interactive admin
//! console, graceful shutdown handling, and lobby/match lifecycle controller.
//!
//! Built directly on top of [`crate::network::lobby::worker::Handle`] so any
//! headless or test runner can host OpenMT2001 multiplayer matches without a
//! window, GPU, or audio stack.
use crate::executable::release::Release;
use crate::network::{
    self, Message, RowKind, SLOTS, SessionBinding,
    lobby::{
        Action, Settings, Snapshot,
        worker::{Handle, MapStatus, Open, Ticket, Update},
    },
};
use std::{
    fmt::Write as _,
    fs,
    io::{self, BufRead, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

/// Default multiplayer map selected by a freshly generated `server.toml`.
pub const DEFAULT_MAP: &str = "goodspread.lua";
/// Default multiplayer objective / level directory (`300000`).
pub const DEFAULT_OBJECTIVE: &str = "net0";
/// Default session name advertised in the lobby browser.
pub const DEFAULT_SESSION_NAME: &str = "OpenMT2001 Server";

/// Dedicated server configuration loaded from `server.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    /// Local TCP bind address and port (default `0.0.0.0:2310`).
    pub bind: SocketAddr,
    /// Advertised session name (1..=31 printable ASCII/Windows-1252 bytes).
    pub session_name: String,
    /// Optional join password enforced via a per-connection salted SHA-256
    /// challenge/response handshake (`SHA-256(nonce || password)`). Plaintext
    /// passwords never travel over the wire; empty disables authentication.
    pub password: String,
    /// Multiplayer map filename under `scripts/MAPS/` (e.g. `goodspread.lua`).
    pub map: String,
    /// Multiplayer level directory (`net0`..`net6`) or numeric ID (`300000`..`300006`).
    pub objective: String,
    /// Optional objective target override (`None` uses the objective's default initial target).
    pub target: Option<u32>,
    /// Number of AI players (`0..=5`).
    pub ai_players: usize,
    /// AI and scenario difficulty (`0` = easy, `1` = normal, `2` = hard).
    pub ai_difficulty: u8,
    /// Maximum human slots in the 6-slot match (`1..=6`, `max_humans + ai_players <= 6`).
    pub max_humans: usize,
    /// Minimum connected remote human players required before auto-starting.
    pub min_humans_to_start: usize,
    /// Automatically start the match once `min_humans_to_start` remote humans
    /// have joined and every connected player is ready.
    pub auto_start_when_ready: bool,
    /// Automatically reopen a fresh lobby after a match finishes.
    pub auto_restart: bool,
    /// Advertise the server to UDP 2311 LAN discovery probes.
    pub lan_discovery: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), network::DEFAULT_PORT),
            session_name: DEFAULT_SESSION_NAME.to_owned(),
            password: String::new(),
            map: DEFAULT_MAP.to_owned(),
            objective: DEFAULT_OBJECTIVE.to_owned(),
            target: None,
            ai_players: 2,
            ai_difficulty: 1,
            max_humans: 4,
            min_humans_to_start: 1,
            auto_start_when_ready: true,
            auto_restart: true,
            lan_discovery: true,
        }
    }
}

impl ServerConfig {
    /// Number of open lobby slots available to remote human clients.
    ///
    /// OpenMT2001 lobbies have 6 total rows (`SLOTS = 6`). Row 0 is always the
    /// server authority, leaving 5 slots shared between remote humans and AI.
    pub fn remote_human_slots(&self) -> usize {
        self.max_humans
            .min(SLOTS.saturating_sub(1).saturating_sub(self.ai_players))
    }

    /// Resolve `objective` into its multiplayer level ID (`300000..=300006`).
    pub fn objective_level_id(&self) -> Result<u32, String> {
        parse_objective_id(&self.objective)
    }

    /// Returns `true` when this server enforces a non-empty join password via
    /// the salted SHA-256 handshake.
    pub fn password_required(&self) -> bool {
        !self.password.is_empty()
    }

    /// Validate all configuration invariants before starting the server.
    pub fn validate(&self) -> Result<(), String> {
        if !valid_lobby_text(self.session_name.as_bytes(), 31) {
            return Err(
                "session_name must be 1..=31 printable ASCII/Windows-1252 characters".into(),
            );
        }
        if self.password.bytes().any(|b| b == 0 || b < 32 || b == 127) {
            return Err("password must not contain control characters or NUL bytes".into());
        }
        if !valid_lobby_text(self.map.as_bytes(), 31)
            || self.map.contains('/')
            || self.map.contains('\\')
            || self.map.contains("..")
        {
            return Err(
                "map must be a 1..=31 character filename under scripts/MAPS/ (no path separators)"
                    .into(),
            );
        }
        self.objective_level_id()?;
        if self.ai_difficulty > 2 {
            return Err("ai_difficulty must be 0 (easy), 1 (normal), or 2 (hard)".into());
        }
        if self.max_humans == 0 || self.max_humans > SLOTS {
            return Err(format!("max_humans must be between 1 and {SLOTS}"));
        }
        if self.ai_players >= SLOTS {
            return Err(format!("ai_players must be between 0 and {}", SLOTS - 1));
        }
        if self.max_humans + self.ai_players > SLOTS {
            return Err(format!(
                "max_humans ({}) + ai_players ({}) exceeds the {SLOTS}-player match limit",
                self.max_humans, self.ai_players
            ));
        }
        let remote_slots = self.remote_human_slots();
        if self.min_humans_to_start > remote_slots {
            return Err(format!(
                "min_humans_to_start ({}) exceeds available remote human slots ({remote_slots}; \
                 slot 0 is the server host and {} slot(s) are reserved for AI)",
                self.min_humans_to_start, self.ai_players
            ));
        }
        if self.min_humans_to_start == 0 && self.ai_players == 0 {
            return Err(
                "at least one remote human (min_humans_to_start >= 1) or AI player \
                 (ai_players >= 1) is required to start a match"
                    .into(),
            );
        }
        Ok(())
    }

    /// Build the initial 6-row lobby [`Snapshot`] with open remote human slots,
    /// configured AI rows (with configured difficulty), and closed spare slots.
    pub fn build_initial_snapshot(
        &self,
        settings: Settings,
        token_names: &[Vec<u8>; 10],
    ) -> Result<Snapshot, String> {
        self.validate()?;
        let mut snapshot = Snapshot::host(settings, self.session_name.as_bytes().to_vec(), 0)
            .map_err(|e| format!("invalid initial lobby snapshot: {e}"))?;
        let open_remote = self.remote_human_slots();
        let ai_start = 1 + open_remote;
        let ai_end = ai_start + self.ai_players;
        for row in ai_start..ai_end {
            snapshot
                .action(Action::Kind(row), token_names)
                .map_err(|e| format!("failed to add AI slot {row}: {e}"))?;
            for _ in 0..self.ai_difficulty {
                snapshot
                    .action(Action::Difficulty(row), token_names)
                    .map_err(|e| format!("failed to set AI difficulty on slot {row}: {e}"))?;
            }
        }
        for row in ai_end..SLOTS {
            // Open -> Ai -> Closed
            snapshot
                .action(Action::Kind(row), token_names)
                .map_err(|e| format!("failed to close spare slot {row}: {e}"))?;
            snapshot
                .action(Action::Kind(row), token_names)
                .map_err(|e| format!("failed to close spare slot {row}: {e}"))?;
        }
        Ok(snapshot)
    }

    /// Parse a `server.toml` document into a validated [`ServerConfig`].
    pub fn parse_toml(input: &str) -> Result<Self, String> {
        let mut config = Self::default();
        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = strip_toml_comment(raw_line).trim();
            if stripped.is_empty() {
                continue;
            }
            if stripped.starts_with('[') && stripped.ends_with(']') {
                let section = stripped[1..stripped.len() - 1].trim();
                if !matches!(section, "server" | "game" | "match" | "network") {
                    return Err(format!("line {line_no}: unknown section [{section}]"));
                }
                continue;
            }
            let Some((raw_key, raw_val)) = stripped.split_once('=') else {
                return Err(format!("line {line_no}: expected `key = value`"));
            };
            let key = raw_key.trim();
            let val = raw_val.trim();
            match key {
                "bind" => {
                    let text = parse_toml_string(val, line_no)?;
                    config.bind = text.parse().map_err(|e| {
                        format!("line {line_no}: invalid bind address `{text}`: {e}")
                    })?;
                }
                "session_name" => {
                    config.session_name = parse_toml_string(val, line_no)?;
                }
                "password" => {
                    config.password = parse_toml_string(val, line_no)?;
                }
                "map" => {
                    config.map = parse_toml_string(val, line_no)?;
                }
                "objective" => {
                    config.objective = parse_toml_string(val, line_no)?;
                }
                "target" => {
                    let parsed = parse_toml_u32(val, line_no)?;
                    config.target = (parsed > 0).then_some(parsed);
                }
                "ai_players" => {
                    config.ai_players = parse_toml_usize(val, line_no)?;
                }
                "ai_difficulty" => {
                    config.ai_difficulty = parse_difficulty(val, line_no)?;
                }
                "max_humans" => {
                    config.max_humans = parse_toml_usize(val, line_no)?;
                }
                "min_humans_to_start" => {
                    config.min_humans_to_start = parse_toml_usize(val, line_no)?;
                }
                "auto_start_when_ready" => {
                    config.auto_start_when_ready = parse_toml_bool(val, line_no)?;
                }
                "auto_restart" => {
                    config.auto_restart = parse_toml_bool(val, line_no)?;
                }
                "lan_discovery" => {
                    config.lan_discovery = parse_toml_bool(val, line_no)?;
                }
                other => {
                    return Err(format!("line {line_no}: unknown config key `{other}`"));
                }
            }
        }
        config.validate()?;
        Ok(config)
    }

    /// Serialize this configuration to human-readable TOML.
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        writeln!(out, "# OpenMT2001 Dedicated Server Configuration").unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Local TCP bind address and port (LAN discovery uses UDP {} when enabled).",
            network::DISCOVERY_PORT
        )
        .unwrap();
        writeln!(
            out,
            "bind = \"{}\"",
            escape_toml_string(&self.bind.to_string())
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Session name shown in the multiplayer lobby browser (1-31 printable characters)."
        )
        .unwrap();
        writeln!(
            out,
            "session_name = \"{}\"",
            escape_toml_string(&self.session_name)
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Optional join password enforced via salted SHA-256 challenge/response"
        )
        .unwrap();
        writeln!(
            out,
            "# (leave empty for an open passwordless lobby; plaintext never crosses the wire)."
        )
        .unwrap();
        writeln!(out, "password = \"{}\"", escape_toml_string(&self.password)).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Multiplayer map filename under scripts/MAPS/ (e.g. \"goodspread.lua\", \"empty.lua\")."
        )
        .unwrap();
        writeln!(out, "map = \"{}\"", escape_toml_string(&self.map)).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Multiplayer level / objective (\"net0\"..\"net6\" or numeric ID 300000..300006)."
        )
        .unwrap();
        writeln!(
            out,
            "objective = \"{}\"",
            escape_toml_string(&self.objective)
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Objective target value (0 uses the objective's default initial target)."
        )
        .unwrap();
        writeln!(out, "target = {}", self.target.unwrap_or(0)).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Number of AI players (0-5). Total slots are capped at {SLOTS} (slot 0 is the server)."
        )
        .unwrap();
        writeln!(out, "ai_players = {}", self.ai_players).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# AI and scenario difficulty: \"easy\" (0), \"normal\" (1), or \"hard\" (2)."
        )
        .unwrap();
        writeln!(
            out,
            "ai_difficulty = \"{}\"",
            difficulty_label(self.ai_difficulty)
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Maximum human slots in the 6-slot match (1-{SLOTS}; max_humans + ai_players <= {SLOTS})."
        )
        .unwrap();
        writeln!(out, "max_humans = {}", self.max_humans).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Minimum connected remote human players required before auto-starting."
        )
        .unwrap();
        writeln!(out, "min_humans_to_start = {}", self.min_humans_to_start).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Start automatically once min_humans_to_start remote players join and ready up."
        )
        .unwrap();
        writeln!(
            out,
            "auto_start_when_ready = {}",
            self.auto_start_when_ready
        )
        .unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Automatically reopen a fresh lobby after a match finishes."
        )
        .unwrap();
        writeln!(out, "auto_restart = {}", self.auto_restart).unwrap();
        writeln!(out).unwrap();
        writeln!(
            out,
            "# Respond to UDP {} LAN discovery probes.",
            network::DISCOVERY_PORT
        )
        .unwrap();
        writeln!(out, "lan_discovery = {}", self.lan_discovery).unwrap();
        out
    }

    /// Return the default commented `server.toml` content.
    pub fn default_toml() -> String {
        Self::default().to_toml()
    }

    /// Load and validate a `server.toml` file from disk.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("failed to read config `{}`: {e}", path.display()))?;
        Self::parse_toml(&text).map_err(|e| format!("invalid config `{}`: {e}", path.display()))
    }

    /// Write a commented default `server.toml` file to disk.
    pub fn write_default(path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create `{}`: {e}", parent.display()))?;
        }
        fs::write(path, Self::default_toml())
            .map_err(|e| format!("failed to write `{}`: {e}", path.display()))
    }
}

/// Human-readable label for a difficulty byte (`0`, `1`, `2`).
pub fn difficulty_label(difficulty: u8) -> &'static str {
    match difficulty {
        0 => "easy",
        1 => "normal",
        2 => "hard",
        _ => "unknown",
    }
}

fn valid_lobby_text(bytes: &[u8], max: usize) -> bool {
    !bytes.is_empty()
        && bytes.len() <= max
        && bytes.iter().all(|&b| b >= 32 && b != 127)
        && !bytes
            .iter()
            .any(|b| matches!(b, 0x81 | 0x8d | 0x8f | 0x90 | 0x9d))
}

fn parse_objective_id(text: &str) -> Result<u32, String> {
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("net")
        && let Ok(offset) = rest.parse::<u32>()
        && offset <= 6
    {
        return Ok(300_000 + offset);
    }
    if let Ok(id) = trimmed.parse::<u32>()
        && (300_000..=300_006).contains(&id)
    {
        return Ok(id);
    }
    Err(format!(
        "unknown objective `{trimmed}`; expected `net0`..`net6` or numeric ID `300000`..`300006`"
    ))
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn parse_toml_string(raw: &str, line_no: usize) -> Result<String, String> {
    if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
        return Ok(raw[1..raw.len() - 1].to_owned());
    }
    if !raw.starts_with('"') || !raw.ends_with('"') || raw.len() < 2 {
        return Err(format!(
            "line {line_no}: expected quoted string, got `{raw}`"
        ));
    }
    let mut out = String::with_capacity(raw.len() - 2);
    let mut chars = raw[1..raw.len() - 1].chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => {
                return Err(format!("line {line_no}: unsupported escape `\\{other}`"));
            }
            None => return Err(format!("line {line_no}: trailing backslash in string")),
        }
    }
    Ok(out)
}

fn escape_toml_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn parse_toml_bool(raw: &str, line_no: usize) -> Result<bool, String> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!(
            "line {line_no}: expected `true` or `false`, got `{raw}`"
        )),
    }
}

fn parse_toml_u32(raw: &str, line_no: usize) -> Result<u32, String> {
    let cleaned = raw.replace('_', "");
    cleaned
        .parse::<u32>()
        .map_err(|_| format!("line {line_no}: expected unsigned integer, got `{raw}`"))
}

fn parse_toml_usize(raw: &str, line_no: usize) -> Result<usize, String> {
    let cleaned = raw.replace('_', "");
    cleaned
        .parse::<usize>()
        .map_err(|_| format!("line {line_no}: expected non-negative integer, got `{raw}`"))
}

fn parse_difficulty(raw: &str, line_no: usize) -> Result<u8, String> {
    if raw.starts_with('"') || raw.starts_with('\'') {
        let text = parse_toml_string(raw, line_no)?;
        return match text.trim().to_ascii_lowercase().as_str() {
            "0" | "easy" => Ok(0),
            "1" | "normal" | "medium" => Ok(1),
            "2" | "hard" => Ok(2),
            other => Err(format!(
                "line {line_no}: unknown ai_difficulty `{other}`; expected easy, normal, hard, or 0..=2"
            )),
        };
    }
    let val = parse_toml_u32(raw, line_no)?;
    u8::try_from(val)
        .ok()
        .filter(|&d| d <= 2)
        .ok_or_else(|| format!("line {line_no}: ai_difficulty must be 0, 1, or 2"))
}

/// Interactive admin console command parsed from stdin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdminCommand {
    /// Print server phase, tick, connected players/slots, map, and uptime.
    Status,
    /// Broadcast a server chat message to all connected players.
    Say(String),
    /// Cleanly disconnect the player occupying lobby slot `0..6`.
    Kick(usize),
    /// Start the match from the lobby immediately.
    Start,
    /// End the current match (or reset the lobby) and reopen a fresh lobby.
    Restart,
    /// Print available admin console commands.
    Help,
    /// Shut down the dedicated server cleanly.
    Quit,
}

impl AdminCommand {
    /// Parse one line from the interactive admin console.
    ///
    /// Empty or whitespace-only lines return `Ok(None)`. An optional leading `/`
    /// (e.g. `/status`, `/say hello`) is accepted.
    pub fn parse(line: &str) -> Result<Option<Self>, String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let trimmed = trimmed.strip_prefix('/').unwrap_or(trimmed).trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let (verb, rest) = match trimmed.find(char::is_whitespace) {
            Some(idx) => (&trimmed[..idx], trimmed[idx..].trim()),
            None => (trimmed, ""),
        };
        match verb.to_ascii_lowercase().as_str() {
            "status" => {
                if !rest.is_empty() {
                    return Err("usage: status".into());
                }
                Ok(Some(Self::Status))
            }
            "say" => {
                if rest.is_empty() {
                    return Err("usage: say <message>".into());
                }
                if rest.len() > network::chat::Packet::MAX_TEXT {
                    return Err(format!(
                        "chat message too long (max {} bytes)",
                        network::chat::Packet::MAX_TEXT
                    ));
                }
                if rest.as_bytes().contains(&0) {
                    return Err("chat message must not contain NUL bytes".into());
                }
                Ok(Some(Self::Say(rest.to_owned())))
            }
            "kick" => {
                if rest.is_empty() {
                    return Err("usage: kick <slot>".into());
                }
                let slot = rest
                    .parse::<usize>()
                    .map_err(|_| format!("invalid slot `{rest}`; expected 1..{}", SLOTS - 1))?;
                if slot >= SLOTS {
                    return Err(format!(
                        "slot {slot} out of range (valid: 0..{})",
                        SLOTS - 1
                    ));
                }
                Ok(Some(Self::Kick(slot)))
            }
            "start" => {
                if !rest.is_empty() {
                    return Err("usage: start".into());
                }
                Ok(Some(Self::Start))
            }
            "restart" => {
                if !rest.is_empty() {
                    return Err("usage: restart".into());
                }
                Ok(Some(Self::Restart))
            }
            "help" | "?" => Ok(Some(Self::Help)),
            "quit" | "exit" | "stop" => {
                if !rest.is_empty() {
                    return Err("usage: quit".into());
                }
                Ok(Some(Self::Quit))
            }
            other => Err(format!(
                "unknown command `{other}` (type `help` for available commands)"
            )),
        }
    }

    /// Help text listing all interactive admin console commands.
    pub const HELP_TEXT: &'static str = "\
Admin console commands:
  status          Show server state, tick, map, uptime, and player slots
  say <message>   Broadcast a server chat message to connected players
  kick <slot>     Cleanly disconnect the player in slot 1..5
  start           Start the match from the lobby immediately
  restart         End the current match cleanly and reopen the lobby
  help            Show this command list
  quit            Shut down the dedicated server cleanly";
}

/// Non-blocking line reader feeding admin console commands into the server loop.
pub struct ConsoleReader {
    rx: Receiver<String>,
}

impl ConsoleReader {
    /// Spawn a background reader thread consuming lines from process `stdin`.
    ///
    /// If `stdin` hits EOF (for example, under `systemd` or `docker run`
    /// without `-i`), the reader exits silently without stopping the server.
    pub fn spawn_stdin() -> Self {
        Self::spawn_reader(io::BufReader::new(io::stdin()))
    }

    /// Spawn a background reader thread consuming lines from any [`BufRead`].
    pub fn spawn_reader<R: BufRead + Send + 'static>(mut reader: R) -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("dedicated-console".into())
            .spawn(move || {
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            if tx.send(line.clone()).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            });
        Self { rx }
    }

    /// Build a channel-backed console pair for deterministic tests.
    pub fn channel() -> (Sender<String>, Self) {
        let (tx, rx) = mpsc::channel();
        (tx, Self { rx })
    }

    /// Drain the next queued line without blocking.
    pub fn try_recv(&self) -> Option<String> {
        self.rx.try_recv().ok()
    }
}

/// Cooperative shutdown signal triggered by `quit`, `SIGINT`, or `SIGTERM`.
#[derive(Clone, Default)]
pub struct ShutdownSignal {
    triggered: Arc<AtomicBool>,
}

#[cfg(unix)]
static GLOBAL_SIGNAL_FLAG: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn handle_termination_signal(_sig: libc::c_int) {
    GLOBAL_SIGNAL_FLAG.store(true, Ordering::Relaxed);
}

impl ShutdownSignal {
    /// Create a fresh shutdown signal.
    pub fn new() -> Self {
        Self::default()
    }

    /// Install process-wide `SIGINT` and `SIGTERM` handlers (Unix).
    ///
    /// Safe to call once at dedicated-server startup; callers can also trigger
    /// shutdown programmatically via [`Self::trigger`].
    pub fn install_os_handlers(&self) {
        #[cfg(unix)]
        {
            GLOBAL_SIGNAL_FLAG.store(false, Ordering::Relaxed);
            // SAFETY: `handle_termination_signal` only performs an atomic store,
            // which is async-signal-safe.
            unsafe {
                libc::signal(
                    libc::SIGINT,
                    handle_termination_signal as *const () as libc::sighandler_t,
                );
                libc::signal(
                    libc::SIGTERM,
                    handle_termination_signal as *const () as libc::sighandler_t,
                );
            }
        }
    }

    /// Trigger shutdown programmatically.
    pub fn trigger(&self) {
        self.triggered.store(true, Ordering::Relaxed);
    }

    /// Returns `true` if shutdown was triggered either programmatically or by
    /// an OS termination signal (`SIGINT`/`SIGTERM`).
    pub fn is_triggered(&self) -> bool {
        if self.triggered.load(Ordering::Relaxed) {
            return true;
        }
        #[cfg(unix)]
        {
            if GLOBAL_SIGNAL_FLAG.load(Ordering::Relaxed) {
                self.triggered.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }
}

/// Lifecycle phase of the dedicated server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerPhase {
    Lobby,
    Starting,
    Playing,
    Restarting,
    Stopped,
}

impl ServerPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lobby => "lobby",
            Self::Starting => "starting",
            Self::Playing => "playing",
            Self::Restarting => "restarting",
            Self::Stopped => "stopped",
        }
    }
}

/// Format a human-readable multi-line `status` report for the admin console.
pub fn format_status(
    phase: ServerPhase,
    bind: SocketAddr,
    config: &ServerConfig,
    tick: u32,
    uptime: Duration,
    match_number: u64,
    snapshot: Option<&Snapshot>,
) -> String {
    let mut out = String::new();
    let secs = uptime.as_secs();
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    let rem = secs % 60;
    let _ = writeln!(
        out,
        "status: phase={} match=#{} tick={} bind={} map={} objective={} uptime={hours:02}:{mins:02}:{rem:02}",
        phase.label(),
        match_number,
        tick,
        bind,
        config.map,
        config.objective,
    );
    if let Some(roster) = snapshot {
        let remote_humans = count_remote_humans(roster);
        let ready_remote = count_ready_remote_humans(roster);
        let ai_count = roster
            .rows
            .iter()
            .filter(|r| r.player.kind == RowKind::Ai)
            .count();
        let _ = writeln!(
            out,
            "players: remote_humans={remote_humans}/{} (ready={ready_remote}) ai={ai_count} auto_start={} auto_restart={}",
            config.remote_human_slots(),
            config.auto_start_when_ready,
            config.auto_restart,
        );
        for (idx, slot) in roster.rows.iter().enumerate() {
            let kind = match slot.player.kind {
                RowKind::Human if slot.peer == Some(0) => "host",
                RowKind::Human => "human",
                RowKind::Ai => "ai",
                RowKind::Open => "open",
                RowKind::Closed => "closed",
            };
            let name = if slot.player.name.is_empty() {
                "-".to_owned()
            } else {
                String::from_utf8_lossy(&slot.player.name).into_owned()
            };
            let peer = slot.peer.map_or_else(|| "-".to_owned(), |p| p.to_string());
            let ready = match slot.player.kind {
                RowKind::Human | RowKind::Ai => {
                    if slot.player.ready {
                        "ready"
                    } else {
                        "not-ready"
                    }
                }
                RowKind::Open | RowKind::Closed => "-",
            };
            let _ = writeln!(
                out,
                "  slot {idx}: kind={kind:<6} peer={peer:<2} ready={ready:<9} name={name}"
            );
        }
    } else {
        let _ = writeln!(out, "players: lobby initializing");
    }
    out.trim_end().to_owned()
}

/// Count connected remote human players (excluding the server authority in slot 0).
pub fn count_remote_humans(snapshot: &Snapshot) -> usize {
    snapshot
        .rows
        .iter()
        .filter(|r| r.player.kind == RowKind::Human && r.peer != Some(0))
        .count()
}

/// Count connected remote human players who have marked themselves ready.
pub fn count_ready_remote_humans(snapshot: &Snapshot) -> usize {
    snapshot
        .rows
        .iter()
        .filter(|r| r.player.kind == RowKind::Human && r.peer != Some(0) && r.player.ready)
        .count()
}

/// Broadcast a server chat message to all connected players (lobby or in-game).
pub fn broadcast_chat(worker: &Handle, message: &str) -> Result<bool, String> {
    worker.submit_chat(message.as_bytes().to_vec(), None)
}

/// Kick a connected human player from the lobby and reopen their slot.
///
/// Uses the standard host lobby action (`Action::Kind`) so the kicked client
/// receives `Message::LobbyRemoved` cleanly, then cycles `Ai -> Closed -> Open`
/// to restore the open human slot.
pub fn kick_lobby_slot(
    worker: &Handle,
    snapshot: &Snapshot,
    slot: usize,
) -> Result<String, String> {
    if slot == 0 {
        return Err("cannot kick slot 0 (server host)".into());
    }
    let row = snapshot
        .rows
        .get(slot)
        .ok_or_else(|| format!("slot {slot} out of range"))?;
    if row.player.kind != RowKind::Human || row.peer.is_none() {
        return Err(format!(
            "slot {slot} does not hold a connected human player"
        ));
    }
    let name = String::from_utf8_lossy(&row.player.name).into_owned();
    // Human -> Ai (sends Message::LobbyRemoved to the peer), Ai -> Closed, Closed -> Open.
    for _ in 0..3 {
        worker.action(Action::Kind(slot))?;
    }
    Ok(format!("kicked slot {slot} ({name}) from lobby"))
}

/// Kick a connected human player during an active match (`Phase::Playing`).
///
/// Sends `Message::Dropped` reliably and flushes it so the kicked client leaves
/// cleanly without attempting split-authority promotion, then rejects the link
/// so the host worker emits `Gameplay::Lost` and removes the player on all peers.
pub fn kick_playing_peer(
    worker: &Handle,
    binding: SessionBinding,
    peer_slot: u8,
) -> Result<bool, String> {
    if peer_slot == 0 {
        return Err("cannot kick slot 0 (server host)".into());
    }
    let owner = worker.gameplay_owner();
    let connection = {
        let state = owner.lock().map_err(|e| e.to_string())?;
        state.binding(binding).map_err(|e| e.to_string())?;
        let index = usize::from(peer_slot);
        let Some(peer) = state.peers.get(index).and_then(Option::as_ref) else {
            return Ok(false);
        };
        network::Connection {
            attempt: binding.attempt(),
            slot: peer_slot,
            identity: peer.identity,
        }
    };
    let _ = owner.send_reliable(connection, Message::Dropped);
    let _ = owner.flush(binding.attempt());
    owner.reject(connection).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Outcome returned by [`MatchBackend::run_match`] when a match ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchOutcome {
    /// Match finished normally (objective reached, elimination, or all remote humans left).
    Completed { reason: String, final_tick: u32 },
    /// Admin console requested `restart`.
    RestartRequested,
    /// Admin console requested `quit` or OS termination signal arrived.
    Shutdown,
}

/// Control context handed to [`MatchBackend::run_match`] so in-game ticks can
/// service interactive admin commands and shutdown signals without blocking.
pub struct PlayingConsole<'a> {
    pub config: &'a ServerConfig,
    pub bind: SocketAddr,
    pub started_at: Instant,
    pub match_number: u64,
    pub snapshot: &'a Snapshot,
    pub console: &'a ConsoleReader,
    pub shutdown: &'a ShutdownSignal,
    pub out: &'a mut dyn Write,
}

/// Action returned by [`PlayingConsole::poll`] for the active match loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayingControl {
    Continue,
    Restart,
    Shutdown,
}

impl PlayingConsole<'_> {
    /// Service any queued admin console commands and check the shutdown signal.
    pub fn poll(
        &mut self,
        worker: &Handle,
        binding: SessionBinding,
        current_tick: u32,
    ) -> PlayingControl {
        if self.shutdown.is_triggered() {
            let _ = writeln!(
                self.out,
                "[server] shutdown signal received; ending match..."
            );
            let _ = self.out.flush();
            return PlayingControl::Shutdown;
        }
        while let Some(line) = self.console.try_recv() {
            match AdminCommand::parse(&line) {
                Ok(None) => {}
                Ok(Some(AdminCommand::Status)) => {
                    let report = format_status(
                        ServerPhase::Playing,
                        self.bind,
                        self.config,
                        current_tick,
                        self.started_at.elapsed(),
                        self.match_number,
                        Some(self.snapshot),
                    );
                    let _ = writeln!(self.out, "{report}");
                }
                Ok(Some(AdminCommand::Say(text))) => match broadcast_chat(worker, &text) {
                    Ok(true) => {
                        let _ = writeln!(self.out, "[chat] {}: {text}", self.config.session_name);
                    }
                    Ok(false) => {
                        let _ = writeln!(self.out, "[server] chat message not sent (queue busy)");
                    }
                    Err(err) => {
                        let _ = writeln!(self.out, "[server] chat failed: {err}");
                    }
                },
                Ok(Some(AdminCommand::Kick(slot))) => {
                    if slot == 0 {
                        let _ = writeln!(self.out, "[server] cannot kick slot 0 (server host)");
                    } else if let Some(peer) = self.snapshot.rows.get(slot).and_then(|r| r.peer) {
                        let name = String::from_utf8_lossy(&self.snapshot.rows[slot].player.name);
                        match kick_playing_peer(worker, binding, peer) {
                            Ok(true) => {
                                let _ = writeln!(
                                    self.out,
                                    "[server] kicked slot {slot} ({name}, peer {peer}) from match"
                                );
                            }
                            Ok(false) => {
                                let _ = writeln!(
                                    self.out,
                                    "[server] slot {slot} ({name}) is already disconnected"
                                );
                            }
                            Err(err) => {
                                let _ = writeln!(self.out, "[server] kick failed: {err}");
                            }
                        }
                    } else {
                        let _ = writeln!(
                            self.out,
                            "[server] slot {slot} is not occupied by a human player"
                        );
                    }
                }
                Ok(Some(AdminCommand::Start)) => {
                    let _ = writeln!(self.out, "[server] match is already running");
                }
                Ok(Some(AdminCommand::Restart)) => {
                    let _ = writeln!(self.out, "[server] restarting match and reopening lobby...");
                    let _ = self.out.flush();
                    return PlayingControl::Restart;
                }
                Ok(Some(AdminCommand::Help)) => {
                    let _ = writeln!(self.out, "{}", AdminCommand::HELP_TEXT);
                }
                Ok(Some(AdminCommand::Quit)) => {
                    let _ = writeln!(self.out, "[server] shutting down...");
                    let _ = self.out.flush();
                    self.shutdown.trigger();
                    return PlayingControl::Shutdown;
                }
                Err(err) => {
                    let _ = writeln!(self.out, "[server] {err}");
                }
            }
            let _ = self.out.flush();
        }
        PlayingControl::Continue
    }
}

/// Backend hooks supplying game-specific content staging and match execution.
///
/// The production `openmt-headless` runner implements this with the real
/// simulation (`fresh_city::Session` + `live_host::Host`); unit/integration
/// tests can implement a lightweight loopback backend without original game
/// files.
pub trait MatchBackend {
    type Staged: Send + 'static;

    /// Build the lobby [`Settings`] and 10 character token names for a fresh lobby.
    fn lobby_settings(&self, config: &ServerConfig) -> Result<(Settings, [Vec<u8>; 10]), String>;

    /// Optional scripts directory used by the lobby worker to serve map transfers.
    fn scripts_dir(&self) -> Option<std::path::PathBuf>;

    /// Stage connected startup content from the frozen admitted lobby [`Ticket`].
    fn stage(&self, ticket: &Ticket) -> Result<(Self::Staged, network::Content), String>;

    /// Run the validated match until completion, restart, or shutdown.
    fn run_match(
        &mut self,
        worker: Handle,
        ticket: Ticket,
        staged: Self::Staged,
        control: &mut PlayingConsole<'_>,
    ) -> Result<MatchOutcome, String>;

    /// Optional callback invoked once a fresh lobby is bound and ready to accept
    /// connections (useful for logging or test synchronization with ephemeral ports).
    fn on_lobby_ready(&mut self, _match_number: u64, _address: SocketAddr) {}
}

/// Run the full dedicated server loop (lobby -> start -> play -> optional auto-restart).
pub fn run_dedicated_server<B: MatchBackend>(
    config: &ServerConfig,
    backend: &mut B,
    console: &ConsoleReader,
    shutdown: &ShutdownSignal,
    out: &mut dyn Write,
) -> Result<(), String> {
    config.validate()?;
    if config.password_required() {
        let _ = writeln!(
            out,
            "[server] password protection enabled (salted SHA-256 challenge/response)"
        );
        let _ = out.flush();
    }

    let started_at = Instant::now();
    let mut match_number = 0u64;
    let mut bind_addr = config.bind;

    loop {
        if shutdown.is_triggered() {
            let _ = writeln!(out, "[server] stopped cleanly");
            let _ = out.flush();
            return Ok(());
        }
        match_number += 1;

        let (settings, token_names) = backend.lobby_settings(config)?;
        let initial_snapshot = config.build_initial_snapshot(settings, &token_names)?;
        let scripts = backend.scripts_dir();
        let worker = open_host_with_retry(
            bind_addr,
            initial_snapshot.clone(),
            token_names,
            &config.password,
            scripts,
            config.lan_discovery,
            shutdown,
        )?;

        let lobby_result = run_lobby_phase(
            &worker,
            config,
            &mut bind_addr,
            started_at,
            match_number,
            initial_snapshot,
            console,
            shutdown,
            out,
            |addr| backend.on_lobby_ready(match_number, addr),
        )?;

        let ticket = match lobby_result {
            LobbyOutcome::Start(ticket) => *ticket,
            LobbyOutcome::Restart => {
                drop(worker);
                thread::sleep(Duration::from_millis(25));
                continue;
            }
            LobbyOutcome::Shutdown => {
                drop(worker);
                let _ = writeln!(out, "[server] stopped cleanly");
                let _ = out.flush();
                return Ok(());
            }
            LobbyOutcome::Failed(error) => {
                let _ = writeln!(out, "[server] lobby failed: {error}");
                let _ = out.flush();
                drop(worker);
                if config.auto_restart && !shutdown.is_triggered() {
                    let _ = writeln!(out, "[server] auto_restart enabled; reopening lobby...");
                    let _ = out.flush();
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                return Err(error);
            }
        };

        let _ = writeln!(
            out,
            "[server] staging match #{match_number} (seed={}, map={})...",
            ticket.seed, config.map
        );
        let _ = out.flush();

        let (staged, content) = match backend.stage(&ticket) {
            Ok(pair) => pair,
            Err(error) => {
                let _ = worker.prepared(Err(error.clone()));
                let _ = writeln!(out, "[server] failed to stage match: {error}");
                let _ = out.flush();
                drop(worker);
                if config.auto_restart && !shutdown.is_triggered() {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                return Err(error);
            }
        };

        if let Err(error) = worker.prepared(Ok(content)) {
            let _ = writeln!(out, "[server] failed to stage match: {error}");
            let _ = out.flush();
            drop(worker);
            if config.auto_restart && !shutdown.is_triggered() {
                let _ = writeln!(out, "[server] auto_restart enabled; reopening lobby...");
                let _ = out.flush();
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            return Err(error);
        }

        match wait_for_validation(
            &worker,
            config,
            bind_addr,
            started_at,
            match_number,
            &ticket,
            console,
            shutdown,
            out,
        )? {
            ValidationOutcome::Validated => {}
            ValidationOutcome::Restart => {
                drop(worker);
                thread::sleep(Duration::from_millis(25));
                continue;
            }
            ValidationOutcome::Shutdown => {
                drop(worker);
                let _ = writeln!(out, "[server] stopped cleanly");
                let _ = out.flush();
                return Ok(());
            }
            ValidationOutcome::Failed(error) => {
                let _ = writeln!(out, "[server] startup validation failed: {error}");
                let _ = out.flush();
                drop(worker);
                if config.auto_restart && !shutdown.is_triggered() {
                    let _ = writeln!(out, "[server] auto_restart enabled; reopening lobby...");
                    let _ = out.flush();
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                return Err(error);
            }
        }

        let _ = writeln!(out, "[server] match #{match_number} started");
        let _ = out.flush();

        let snapshot_for_match = ticket.view.snapshot.clone();
        let outcome = {
            let mut playing_console = PlayingConsole {
                config,
                bind: bind_addr,
                started_at,
                match_number,
                snapshot: &snapshot_for_match,
                console,
                shutdown,
                out,
            };
            backend.run_match(worker, ticket, staged, &mut playing_console)
        };

        match outcome {
            Ok(MatchOutcome::Completed { reason, final_tick }) => {
                let _ = writeln!(
                    out,
                    "[server] match #{match_number} ended at tick {final_tick}: {reason}"
                );
                let _ = out.flush();
                if config.auto_restart && !shutdown.is_triggered() {
                    let _ = writeln!(out, "[server] auto_restart enabled; reopening lobby...");
                    let _ = out.flush();
                    thread::sleep(Duration::from_millis(25));
                    continue;
                }
                return Ok(());
            }
            Ok(MatchOutcome::RestartRequested) => {
                thread::sleep(Duration::from_millis(25));
                continue;
            }
            Ok(MatchOutcome::Shutdown) => {
                let _ = writeln!(out, "[server] stopped cleanly");
                let _ = out.flush();
                return Ok(());
            }
            Err(error) => {
                let _ = writeln!(out, "[server] match #{match_number} error: {error}");
                let _ = out.flush();
                if config.auto_restart && !shutdown.is_triggered() {
                    let _ = writeln!(out, "[server] auto_restart enabled; reopening lobby...");
                    let _ = out.flush();
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                return Err(error);
            }
        }
    }
}

fn open_host_with_retry(
    address: SocketAddr,
    snapshot: Snapshot,
    token_names: [Vec<u8>; 10],
    password: &str,
    scripts: Option<std::path::PathBuf>,
    lan_discovery: bool,
    shutdown: &ShutdownSignal,
) -> Result<Handle, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let open = Open::Host {
            address,
            snapshot: snapshot.clone(),
            token_names: token_names.clone(),
        }
        .with_password(password.as_bytes());
        let result = if lan_discovery {
            match &scripts {
                Some(dir) => Handle::open_with_scripts(open, dir.clone()),
                None => Handle::open(open),
            }
        } else {
            Handle::open_isolated(open, scripts.clone())
        };
        match result {
            Ok(handle) => return Ok(handle),
            Err(error) if Instant::now() < deadline && !shutdown.is_triggered() => {
                let _ = error;
                thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(error),
        }
    }
}

enum LobbyOutcome {
    Start(Box<Ticket>),
    Restart,
    Shutdown,
    /// The lobby worker ended. A hosted lobby can lose its worker without the
    /// operator doing anything, so this is not an exit by itself.
    Failed(String),
}

#[allow(clippy::too_many_arguments)]
fn run_lobby_phase(
    worker: &Handle,
    config: &ServerConfig,
    bind_addr: &mut SocketAddr,
    started_at: Instant,
    match_number: u64,
    initial_snapshot: Snapshot,
    console: &ConsoleReader,
    shutdown: &ShutdownSignal,
    out: &mut dyn Write,
    mut on_ready: impl FnMut(SocketAddr),
) -> Result<LobbyOutcome, String> {
    let mut current_snapshot = initial_snapshot;
    let mut announced = false;
    let mut start_sent = false;
    let mut last_summary: Option<(usize, usize)> = None;

    loop {
        if shutdown.is_triggered() {
            let _ = writeln!(out, "[server] shutdown signal received; closing lobby...");
            let _ = out.flush();
            return Ok(LobbyOutcome::Shutdown);
        }

        while let Some(update) = worker.poll() {
            match update {
                Update::Lobby(view) => {
                    *bind_addr = view.address;
                    if !announced {
                        let _ = writeln!(
                            out,
                            "[server] lobby #{match_number} listening on {} (session=\"{}\", map={}, objective={}, lan_discovery={})",
                            view.address,
                            config.session_name,
                            config.map,
                            config.objective,
                            config.lan_discovery
                        );
                        let _ = out.flush();
                        on_ready(view.address);
                        announced = true;
                    }
                    let remote = count_remote_humans(&view.snapshot);
                    let ready = count_ready_remote_humans(&view.snapshot);
                    if last_summary != Some((remote, ready)) {
                        let _ = writeln!(
                            out,
                            "[lobby] remote humans: {remote}/{} (ready: {ready})",
                            config.remote_human_slots()
                        );
                        let _ = out.flush();
                        last_summary = Some((remote, ready));
                    }
                    current_snapshot = view.snapshot;
                    if !start_sent
                        && config.auto_start_when_ready
                        && remote >= config.min_humans_to_start
                        && ready == remote
                        && current_snapshot.start_enabled()
                    {
                        let _ = writeln!(
                            out,
                            "[lobby] all {remote} remote human(s) ready; auto-starting match..."
                        );
                        let _ = out.flush();
                        if let Err(error) = worker.action(Action::Start) {
                            return Ok(LobbyOutcome::Failed(error));
                        }
                        start_sent = true;
                    }
                }
                Update::Prepare(ticket) => return Ok(LobbyOutcome::Start(Box::new(ticket))),
                Update::Notice(notice) => {
                    let _ = writeln!(out, "[lobby] notice: {notice}");
                    let _ = out.flush();
                    start_sent = false;
                }
                Update::Refused(reason) => {
                    let _ = writeln!(out, "[lobby] refused join: {reason}");
                    let _ = out.flush();
                }
                Update::Map(status) => {
                    let _ = writeln!(out, "[lobby] map transfer: {status:?}");
                    let _ = out.flush();
                }
                Update::Failed(error) => return Ok(LobbyOutcome::Failed(error)),
                Update::Removed => return Ok(LobbyOutcome::Restart),
                Update::Probed(_) | Update::Validated | Update::Unreachable(_) => {}
            }
        }

        while let Some(line) = console.try_recv() {
            match AdminCommand::parse(&line) {
                Ok(None) => {}
                Ok(Some(AdminCommand::Status)) => {
                    let report = format_status(
                        ServerPhase::Lobby,
                        *bind_addr,
                        config,
                        0,
                        started_at.elapsed(),
                        match_number,
                        Some(&current_snapshot),
                    );
                    let _ = writeln!(out, "{report}");
                }
                Ok(Some(AdminCommand::Say(text))) => match broadcast_chat(worker, &text) {
                    Ok(true) => {
                        let _ = writeln!(out, "[chat] {}: {text}", config.session_name);
                    }
                    Ok(false) => {
                        let _ = writeln!(out, "[server] chat message not sent (queue busy)");
                    }
                    Err(err) => {
                        let _ = writeln!(out, "[server] chat failed: {err}");
                    }
                },
                Ok(Some(AdminCommand::Kick(slot))) => {
                    match kick_lobby_slot(worker, &current_snapshot, slot) {
                        Ok(msg) => {
                            let _ = writeln!(out, "[server] {msg}");
                        }
                        Err(err) => {
                            let _ = writeln!(out, "[server] {err}");
                        }
                    }
                }
                Ok(Some(AdminCommand::Start)) => {
                    if start_sent {
                        let _ = writeln!(out, "[server] start already requested");
                    } else if current_snapshot.start_enabled() {
                        match worker.action(Action::Start) {
                            Ok(()) => {
                                start_sent = true;
                                let _ = writeln!(out, "[server] starting match...");
                            }
                            Err(err) => {
                                let _ = writeln!(out, "[server] start failed: {err}");
                            }
                        }
                    } else {
                        let _ = writeln!(
                            out,
                            "[server] cannot start yet: need at least 2 total players and all connected players ready"
                        );
                    }
                }
                Ok(Some(AdminCommand::Restart)) => {
                    let _ = writeln!(out, "[server] reopening fresh lobby...");
                    let _ = out.flush();
                    return Ok(LobbyOutcome::Restart);
                }
                Ok(Some(AdminCommand::Help)) => {
                    let _ = writeln!(out, "{}", AdminCommand::HELP_TEXT);
                }
                Ok(Some(AdminCommand::Quit)) => {
                    let _ = writeln!(out, "[server] shutting down...");
                    let _ = out.flush();
                    shutdown.trigger();
                    return Ok(LobbyOutcome::Shutdown);
                }
                Err(err) => {
                    let _ = writeln!(out, "[server] {err}");
                }
            }
            let _ = out.flush();
        }

        thread::sleep(Duration::from_millis(10));
    }
}

enum ValidationOutcome {
    Validated,
    Restart,
    Shutdown,
    Failed(String),
}

#[allow(clippy::too_many_arguments)]
fn wait_for_validation(
    worker: &Handle,
    config: &ServerConfig,
    bind_addr: SocketAddr,
    started_at: Instant,
    match_number: u64,
    ticket: &Ticket,
    console: &ConsoleReader,
    shutdown: &ShutdownSignal,
    out: &mut dyn Write,
) -> Result<ValidationOutcome, String> {
    loop {
        if shutdown.is_triggered() {
            return Ok(ValidationOutcome::Shutdown);
        }
        while let Some(update) = worker.poll() {
            match update {
                Update::Validated => return Ok(ValidationOutcome::Validated),
                Update::Map(MapStatus::AuthorityMissing) => {
                    let _ = writeln!(
                        out,
                        "[server] requested map missing on server; served fallback"
                    );
                    let _ = out.flush();
                }
                Update::Map(status) => {
                    let _ = writeln!(out, "[server] startup map status: {status:?}");
                    let _ = out.flush();
                }
                Update::Failed(error) => return Ok(ValidationOutcome::Failed(error)),
                Update::Notice(notice) => {
                    let _ = writeln!(out, "[server] startup notice: {notice}");
                    let _ = out.flush();
                }
                _ => {}
            }
        }
        while let Some(line) = console.try_recv() {
            match AdminCommand::parse(&line) {
                Ok(None) => {}
                Ok(Some(AdminCommand::Status)) => {
                    let report = format_status(
                        ServerPhase::Starting,
                        bind_addr,
                        config,
                        0,
                        started_at.elapsed(),
                        match_number,
                        Some(&ticket.view.snapshot),
                    );
                    let _ = writeln!(out, "{report}");
                }
                Ok(Some(AdminCommand::Restart)) => return Ok(ValidationOutcome::Restart),
                Ok(Some(AdminCommand::Quit)) => {
                    shutdown.trigger();
                    return Ok(ValidationOutcome::Shutdown);
                }
                Ok(Some(AdminCommand::Help)) => {
                    let _ = writeln!(out, "{}", AdminCommand::HELP_TEXT);
                }
                Ok(Some(_)) => {
                    let _ = writeln!(out, "[server] command unavailable while starting match");
                }
                Err(err) => {
                    let _ = writeln!(out, "[server] {err}");
                }
            }
            let _ = out.flush();
        }
        if let Err(error) = worker.validate() {
            return Ok(ValidationOutcome::Failed(error));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Default placeholder token names for standalone/loopback server lobbies when
/// no game language bank is loaded.
pub fn default_token_names() -> [Vec<u8>; 10] {
    std::array::from_fn(|idx| format!("Slot {}", idx + 1).into_bytes())
}

/// Build default [`Settings`] from a [`ServerConfig`] when no executable catalog
/// is loaded (e.g. loopback integration tests).
pub fn settings_from_config(config: &ServerConfig, release: Release) -> Result<Settings, String> {
    let level = config.objective_level_id()?;
    let target = config.target.unwrap_or(10_000) as f32;
    Ok(Settings {
        name: config.session_name.as_bytes().to_vec(),
        level,
        parameter_bits: target.to_bits(),
        difficulty: config.ai_difficulty,
        map: config.map.as_bytes().to_vec(),
        map_checksum: 0,
        release,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Content;
    use std::sync::{Mutex, mpsc};

    #[test]
    fn default_config_validates_and_round_trips_toml() {
        let default_cfg = ServerConfig::default();
        default_cfg.validate().unwrap();
        assert_eq!(default_cfg.bind, "0.0.0.0:2310".parse().unwrap());
        assert_eq!(default_cfg.session_name, "OpenMT2001 Server");
        assert_eq!(default_cfg.password, "");
        assert_eq!(default_cfg.map, "goodspread.lua");
        assert_eq!(default_cfg.objective, "net0");
        assert_eq!(default_cfg.target, None);
        assert_eq!(default_cfg.ai_players, 2);
        assert_eq!(default_cfg.ai_difficulty, 1);
        assert_eq!(default_cfg.max_humans, 4);
        assert_eq!(default_cfg.min_humans_to_start, 1);
        assert!(default_cfg.auto_start_when_ready);
        assert!(default_cfg.auto_restart);
        assert!(default_cfg.lan_discovery);
        assert_eq!(default_cfg.remote_human_slots(), 3);
        assert!(!default_cfg.password_required());

        let rendered = ServerConfig::default_toml();
        let parsed = ServerConfig::parse_toml(&rendered).unwrap();
        assert_eq!(parsed, default_cfg);

        let example = include_str!("../../deploy/server/server.example.toml");
        let parsed_example = ServerConfig::parse_toml(example).unwrap();
        assert_eq!(parsed_example, default_cfg);
        // The shipped example is the generated default, comments included, so a
        // comment cannot describe behavior the server no longer has.
        assert_eq!(example.replace("\r\n", "\n"), rendered);
    }

    #[test]
    fn parse_custom_toml_with_sections_comments_and_aliases() {
        let toml = r#"
# Custom server config
[server]
bind = "127.0.0.1:2400" # inline comment
session_name = "Friday Night \"Tycoon\""
password = "secret"

[game]
map = 'empty.lua'
objective = "net3"
target = 50_000
ai_players = 1
ai_difficulty = "hard"
max_humans = 3
min_humans_to_start = 2
auto_start_when_ready = false
auto_restart = false
lan_discovery = false
"#;
        let cfg = ServerConfig::parse_toml(toml).unwrap();
        assert_eq!(cfg.bind, "127.0.0.1:2400".parse().unwrap());
        assert_eq!(cfg.session_name, "Friday Night \"Tycoon\"");
        assert_eq!(cfg.password, "secret");
        assert!(cfg.password_required());
        assert_eq!(cfg.map, "empty.lua");
        assert_eq!(cfg.objective, "net3");
        assert_eq!(cfg.objective_level_id().unwrap(), 300_003);
        assert_eq!(cfg.target, Some(50_000));
        assert_eq!(cfg.ai_players, 1);
        assert_eq!(cfg.ai_difficulty, 2);
        assert_eq!(cfg.max_humans, 3);
        assert_eq!(cfg.min_humans_to_start, 2);
        assert!(!cfg.auto_start_when_ready);
        assert!(!cfg.auto_restart);
        assert!(!cfg.lan_discovery);

        let round_trip = ServerConfig::parse_toml(&cfg.to_toml()).unwrap();
        assert_eq!(round_trip, cfg);
    }

    #[test]
    fn write_default_config_and_reload_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/server.toml");
        ServerConfig::write_default(&path).unwrap();
        let loaded = ServerConfig::load(&path).unwrap();
        assert_eq!(loaded, ServerConfig::default());
    }

    #[test]
    fn config_validation_rejects_bad_inputs() {
        assert!(ServerConfig::parse_toml("unknown_key = true").is_err());
        assert!(ServerConfig::parse_toml("[bogus]\nlan_discovery = true").is_err());
        assert!(ServerConfig::parse_toml("bind = \"not-an-addr\"").is_err());
        assert!(ServerConfig::parse_toml("session_name = \"\"").is_err());
        assert!(
            ServerConfig::parse_toml("session_name = \"12345678901234567890123456789012\"")
                .is_err()
        );
        assert!(ServerConfig::parse_toml("map = \"../evil.lua\"").is_err());
        assert!(ServerConfig::parse_toml("objective = \"net9\"").is_err());
        assert!(ServerConfig::parse_toml("ai_difficulty = 5").is_err());
        assert!(ServerConfig::parse_toml("max_humans = 5\nai_players = 2").is_err());
        assert!(
            ServerConfig::parse_toml("max_humans = 4\nai_players = 2\nmin_humans_to_start = 4")
                .is_err()
        );
        assert!(ServerConfig::parse_toml("ai_players = 0\nmin_humans_to_start = 0").is_err());
    }

    #[test]
    fn admin_command_parser_handles_all_commands_and_errors() {
        assert_eq!(AdminCommand::parse("").unwrap(), None);
        assert_eq!(AdminCommand::parse("   \n").unwrap(), None);
        assert_eq!(
            AdminCommand::parse("status").unwrap(),
            Some(AdminCommand::Status)
        );
        assert_eq!(
            AdminCommand::parse("  /STATUS ").unwrap(),
            Some(AdminCommand::Status)
        );
        assert_eq!(
            AdminCommand::parse("say Hello everyone!").unwrap(),
            Some(AdminCommand::Say("Hello everyone!".into()))
        );
        assert_eq!(
            AdminCommand::parse("/say   padded message  ").unwrap(),
            Some(AdminCommand::Say("padded message".into()))
        );
        assert_eq!(
            AdminCommand::parse("kick 2").unwrap(),
            Some(AdminCommand::Kick(2))
        );
        assert_eq!(
            AdminCommand::parse("start").unwrap(),
            Some(AdminCommand::Start)
        );
        assert_eq!(
            AdminCommand::parse("restart").unwrap(),
            Some(AdminCommand::Restart)
        );
        assert_eq!(
            AdminCommand::parse("help").unwrap(),
            Some(AdminCommand::Help)
        );
        assert_eq!(
            AdminCommand::parse("quit").unwrap(),
            Some(AdminCommand::Quit)
        );
        assert_eq!(
            AdminCommand::parse("exit").unwrap(),
            Some(AdminCommand::Quit)
        );

        assert!(AdminCommand::parse("say").is_err());
        assert!(AdminCommand::parse("kick").is_err());
        assert!(AdminCommand::parse("kick abc").is_err());
        assert!(AdminCommand::parse("kick 9").is_err());
        assert!(AdminCommand::parse("status extra").is_err());
        assert!(AdminCommand::parse("unknowncmd").is_err());
    }

    #[test]
    fn initial_snapshot_configures_open_ai_and_closed_rows() {
        let cfg = ServerConfig {
            max_humans: 2,
            ai_players: 2,
            ai_difficulty: 2,
            ..ServerConfig::default()
        };
        let settings = settings_from_config(&cfg, Release::V1_4).unwrap();
        let snap = cfg
            .build_initial_snapshot(settings, &default_token_names())
            .unwrap();
        assert_eq!(snap.rows[0].player.kind, RowKind::Human);
        assert_eq!(snap.rows[0].peer, Some(0));
        assert_eq!(snap.rows[1].player.kind, RowKind::Open);
        assert_eq!(snap.rows[2].player.kind, RowKind::Open);
        assert_eq!(snap.rows[3].player.kind, RowKind::Ai);
        assert_eq!(snap.rows[3].difficulty, 2);
        assert_eq!(snap.rows[4].player.kind, RowKind::Ai);
        assert_eq!(snap.rows[4].difficulty, 2);
        assert_eq!(snap.rows[5].player.kind, RowKind::Closed);
    }

    /// Lightweight in-process backend exercising real TCP lobby, chat, kick,
    /// startup validation, playing phase, completion, and auto-restart.
    struct LoopbackBackend {
        lobby_ready_tx: Sender<(u64, SocketAddr)>,
        match_ticks: u32,
        next_world: u64,
    }

    impl MatchBackend for LoopbackBackend {
        type Staged = ();

        fn lobby_settings(
            &self,
            config: &ServerConfig,
        ) -> Result<(Settings, [Vec<u8>; 10]), String> {
            Ok((
                settings_from_config(config, Release::V1_4)?,
                default_token_names(),
            ))
        }

        fn scripts_dir(&self) -> Option<std::path::PathBuf> {
            None
        }

        fn stage(&self, ticket: &Ticket) -> Result<(Self::Staged, Content), String> {
            let s = &ticket.view.snapshot.settings;
            Ok((
                (),
                Content {
                    level: s.level,
                    parameter_bits: s.parameter_bits,
                    difficulty: s.difficulty,
                    map_checksum: s.map_checksum,
                    fingerprint: [0x5a; 32],
                },
            ))
        }

        fn run_match(
            &mut self,
            worker: Handle,
            _ticket: Ticket,
            _staged: Self::Staged,
            control: &mut PlayingConsole<'_>,
        ) -> Result<MatchOutcome, String> {
            self.next_world += 1;
            let binding = worker.bind_world(self.next_world)?;
            for tick in 1..=self.match_ticks {
                match control.poll(&worker, binding, tick) {
                    PlayingControl::Continue => {}
                    PlayingControl::Restart => return Ok(MatchOutcome::RestartRequested),
                    PlayingControl::Shutdown => return Ok(MatchOutcome::Shutdown),
                }
                thread::sleep(Duration::from_millis(5));
            }
            Ok(MatchOutcome::Completed {
                reason: "objective completed".into(),
                final_tick: self.match_ticks,
            })
        }

        fn on_lobby_ready(&mut self, match_number: u64, address: SocketAddr) {
            let _ = self.lobby_ready_tx.send((match_number, address));
        }
    }

    #[derive(Clone, Default)]
    struct SharedOutput(Arc<Mutex<Vec<u8>>>);

    impl SharedOutput {
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
    }

    impl Write for SharedOutput {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn probe_isolated(addr: SocketAddr) -> network::lobby::worker::Selection {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let probe = Handle::open_isolated(Open::Probe(addr), None).unwrap();
            let found = loop {
                if let Some(update) = probe.poll() {
                    match update {
                        Update::Probed(sel) => break Ok(sel),
                        Update::Failed(e) | Update::Unreachable(e) => break Err(e),
                        _ => {}
                    }
                }
                if Instant::now() > deadline {
                    panic!("timed out probing {addr}");
                }
                thread::sleep(Duration::from_millis(10));
            };
            drop(probe);
            match found {
                Ok(sel) => return sel,
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
                Err(e) => panic!("probe failed: {e}"),
            }
        }
    }

    fn join_isolated(addr: SocketAddr, name: &[u8], token: i8) -> Handle {
        let selection = probe_isolated(addr);
        let client = Handle::open_isolated(
            Open::Join {
                selection,
                name: name.to_vec(),
                token,
                release: Release::V1_4,
            },
            None,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(Update::Lobby(view)) = client.poll()
                && view.snapshot.local_row(view.local_peer).is_some()
            {
                return client;
            }
            assert!(Instant::now() < deadline, "client timed out joining lobby");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_for_chat_line(client: &Handle, needle: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let _ = client.poll();
            if let Some(view) = client.chat_view()
                && view
                    .lines
                    .iter()
                    .any(|line| String::from_utf8_lossy(&line.text).contains(needle))
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "client never received chat line containing `{needle}`"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn end_to_end_loopback_server_console_kick_match_and_auto_restart() {
        let config = ServerConfig {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            session_name: "Test Server".into(),
            map: "goodspread.lua".into(),
            objective: "net0".into(),
            ai_players: 1,
            ai_difficulty: 1,
            max_humans: 3,
            min_humans_to_start: 1,
            auto_start_when_ready: false, // test explicit `start` command + lobby `kick`
            auto_restart: true,
            lan_discovery: false,
            ..ServerConfig::default()
        };

        let (ready_tx, ready_rx) = mpsc::channel();
        let (console_tx, console) = ConsoleReader::channel();
        let shutdown = ShutdownSignal::new();
        let shared_out = SharedOutput::default();
        let mut out_clone = shared_out.clone();
        let cfg_clone = config.clone();
        let shutdown_clone = shutdown.clone();

        let server_thread = thread::spawn(move || {
            let mut backend = LoopbackBackend {
                lobby_ready_tx: ready_tx,
                match_ticks: 20,
                next_world: 0,
            };
            run_dedicated_server(
                &cfg_clone,
                &mut backend,
                &console,
                &shutdown_clone,
                &mut out_clone,
            )
        });

        let (match_no, addr) = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("lobby #1 ready");
        assert_eq!(match_no, 1);

        // Connect 2 clients over loopback TCP.
        let client1 = join_isolated(addr, b"Alice", 1);
        let client2 = join_isolated(addr, b"Bob", 2);

        // Wait until server sees both clients in the lobby.
        let wait_deadline = Instant::now() + Duration::from_secs(5);
        while !shared_out.text().contains("remote humans: 2/3") {
            assert!(
                Instant::now() < wait_deadline,
                "server did not report 2 clients: {}",
                shared_out.text()
            );
            thread::sleep(Duration::from_millis(10));
        }

        // Verify `status` reports lobby state, map, uptime, and both clients.
        console_tx.send("status\n".into()).unwrap();
        let status_deadline = Instant::now() + Duration::from_secs(5);
        while !shared_out.text().contains("slot 2: kind=human") {
            assert!(
                Instant::now() < status_deadline,
                "status missing slots: {}",
                shared_out.text()
            );
            thread::sleep(Duration::from_millis(10));
        }
        let status_out = shared_out.text();
        assert!(status_out.contains("phase=lobby"));
        assert!(status_out.contains("map=goodspread.lua"));
        assert!(status_out.contains("Alice"));
        assert!(status_out.contains("Bob"));

        // Verify `say` broadcasts server chat to both connected clients.
        console_tx
            .send("say Hello from dedicated server!\n".into())
            .unwrap();
        wait_for_chat_line(&client1, "Hello from dedicated server!");
        wait_for_chat_line(&client2, "Hello from dedicated server!");

        // Verify `kick 2` cleanly removes Bob (Update::Removed) and reopens slot 2.
        console_tx.send("kick 2\n".into()).unwrap();
        let kick_deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(Update::Removed) = client2.poll() {
                break;
            }
            assert!(
                Instant::now() < kick_deadline,
                "kicked client did not receive Update::Removed"
            );
            thread::sleep(Duration::from_millis(10));
        }
        drop(client2);

        // Ready up Alice and start match via admin `start` command.
        client1.action(Action::Ready).unwrap();
        let ready_deadline = Instant::now() + Duration::from_secs(5);
        while !shared_out.text().contains("remote humans: 1/3 (ready: 1)") {
            let _ = client1.poll();
            assert!(
                Instant::now() < ready_deadline,
                "server did not see Alice ready: {}",
                shared_out.text()
            );
            thread::sleep(Duration::from_millis(10));
        }
        console_tx.send("start\n".into()).unwrap();

        // Client 1 receives Prepare, sends matching Content, receives Validated, and binds world.
        let start_deadline = Instant::now() + Duration::from_secs(5);
        let client_ticket = loop {
            if let Some(Update::Prepare(ticket)) = client1.poll() {
                break ticket;
            }
            assert!(
                Instant::now() < start_deadline,
                "client1 did not receive Prepare"
            );
            thread::sleep(Duration::from_millis(10));
        };
        let expected = client_ticket.expected.expect("host sent expected content");
        client1.prepared(Ok(expected)).unwrap();

        loop {
            if let Some(Update::Validated) = client1.poll() {
                break;
            }
            assert!(
                Instant::now() < start_deadline,
                "client1 did not receive Validated"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let _client_binding = client1.bind_world(1).unwrap();

        // Wait for match #1 to complete and auto_restart to reopen lobby #2 on the SAME address!
        let (match_no_2, addr_2) = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("lobby #2 reopened via auto_restart");
        assert_eq!(match_no_2, 2);
        assert_eq!(addr_2, addr);
        drop(client1);

        // Connect a fresh client to the restarted lobby #2 to prove it is live!
        let client3 = join_isolated(addr_2, b"Charlie", 3);
        console_tx.send("say Lobby restarted!\n".into()).unwrap();
        wait_for_chat_line(&client3, "Lobby restarted!");
        drop(client3);

        // Graceful shutdown via `quit`.
        console_tx.send("quit\n".into()).unwrap();
        let result = server_thread.join().expect("server thread joined cleanly");
        assert!(result.is_ok(), "server returned error: {result:?}");
        let log = shared_out.text();
        assert!(log.contains("match #1 ended at tick 20: objective completed"));
        assert!(log.contains("auto_restart enabled; reopening lobby..."));
        assert!(log.contains("stopped cleanly"));
    }

    #[test]
    fn auto_start_in_game_say_kick_and_restart_cycle() {
        let config = ServerConfig {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            session_name: "Auto Server".into(),
            map: "goodspread.lua".into(),
            objective: "net0".into(),
            ai_players: 1,
            ai_difficulty: 1,
            max_humans: 3,
            min_humans_to_start: 1,
            auto_start_when_ready: true,
            auto_restart: false,
            lan_discovery: false,
            ..ServerConfig::default()
        };

        let (ready_tx, ready_rx) = mpsc::channel();
        let (console_tx, console) = ConsoleReader::channel();
        let shutdown = ShutdownSignal::new();
        let shared_out = SharedOutput::default();
        let mut out_clone = shared_out.clone();
        let cfg_clone = config.clone();
        let shutdown_clone = shutdown.clone();

        let server_thread = thread::spawn(move || {
            let mut backend = LoopbackBackend {
                lobby_ready_tx: ready_tx,
                match_ticks: 2000, // stays running until admin sends `restart`
                next_world: 0,
            };
            run_dedicated_server(
                &cfg_clone,
                &mut backend,
                &console,
                &shutdown_clone,
                &mut out_clone,
            )
        });

        let (match_no, addr) = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("lobby #1 ready");
        assert_eq!(match_no, 1);

        // Client joins and readies -> auto_start_when_ready triggers start automatically!
        let client = join_isolated(addr, b"Dana", 4);
        client.action(Action::Ready).unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let client_ticket = loop {
            if let Some(Update::Prepare(ticket)) = client.poll() {
                break ticket;
            }
            assert!(Instant::now() < deadline, "auto_start did not send Prepare");
            thread::sleep(Duration::from_millis(10));
        };
        client
            .prepared(Ok(client_ticket.expected.unwrap()))
            .unwrap();
        loop {
            if let Some(Update::Validated) = client.poll() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "client did not receive Validated"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let _binding = client.bind_world(1).unwrap();

        // Wait until server announces match started.
        while !shared_out.text().contains("match #1 started") {
            assert!(
                Instant::now() < deadline,
                "match #1 never started: {}",
                shared_out.text()
            );
            thread::sleep(Duration::from_millis(10));
        }

        // In-game `say` reaches the playing client.
        console_tx
            .send("say Mid-match announcement\n".into())
            .unwrap();
        wait_for_chat_line(&client, "Mid-match announcement");

        // In-game `status` reports phase=playing.
        console_tx.send("status\n".into()).unwrap();
        while !shared_out.text().contains("phase=playing") {
            assert!(
                Instant::now() < deadline,
                "missing playing status: {}",
                shared_out.text()
            );
            thread::sleep(Duration::from_millis(10));
        }

        // In-game `kick 1` drops Dana cleanly with SessionLost::Dropped.
        console_tx.send("kick 1\n".into()).unwrap();
        while !client.host_lost() {
            let _ = client.poll_gameplay();
            assert!(
                Instant::now() < deadline,
                "kicked playing client did not lose session"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            client.session_lost(),
            Some(network::lobby::worker::SessionLost::Dropped)
        );
        drop(client);

        // Admin `restart` ends the match cleanly and reopens lobby #2 even when auto_restart=false.
        console_tx.send("restart\n".into()).unwrap();
        let (match_no_2, addr_2) = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("lobby #2 reopened via restart command");
        assert_eq!(match_no_2, 2);
        assert_eq!(addr_2, addr);

        // Shutdown cleanly via ShutdownSignal (same path as SIGTERM/SIGINT).
        shutdown.trigger();
        let result = server_thread.join().expect("server thread joined cleanly");
        assert!(result.is_ok(), "server returned error: {result:?}");
    }

    #[test]
    fn dedicated_server_enforces_configured_password_on_wire() {
        let config = ServerConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            session_name: "Secret Server".into(),
            password: "tycoon-password-42".into(),
            ai_players: 1,
            max_humans: 2,
            min_humans_to_start: 1,
            auto_start_when_ready: true,
            auto_restart: false,
            lan_discovery: false,
            ..ServerConfig::default()
        };
        config.validate().unwrap();
        assert!(config.password_required());

        let (ready_tx, ready_rx) = mpsc::channel();
        let (console_tx, console) = ConsoleReader::channel();
        let shutdown = ShutdownSignal::new();
        let shared_out = SharedOutput::default();
        let mut out_writer = shared_out.clone();
        let cfg_clone = config.clone();
        let shutdown_clone = shutdown.clone();
        let server_thread = thread::spawn(move || {
            let mut backend = LoopbackBackend {
                lobby_ready_tx: ready_tx,
                match_ticks: 20,
                next_world: 0,
            };
            run_dedicated_server(
                &cfg_clone,
                &mut backend,
                &console,
                &shutdown_clone,
                &mut out_writer,
            )
        });

        let (match_no, addr) = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("passworded dedicated lobby became ready");
        assert_eq!(match_no, 1);

        let logs = shared_out.text();
        assert!(
            logs.contains("password protection enabled"),
            "expected password enabled log, got: {logs}"
        );
        assert!(
            !logs.contains("WARNING"),
            "obsolete password warning should be removed: {logs}"
        );

        let selection = probe_isolated(addr);

        let wait_reject = |handle: &Handle| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let _ = handle.poll();
                if let Some(reason) = handle.rejected_reason() {
                    return reason;
                }
                assert!(Instant::now() < deadline, "timed out waiting for rejection");
                thread::sleep(Duration::from_millis(10));
            }
        };

        // Missing password -> WrongPassword.
        let missing = Handle::open_isolated(
            Open::Join {
                selection: selection.clone(),
                name: b"NoPass".to_vec(),
                token: 1,
                release: Release::V1_4,
            },
            None,
        )
        .unwrap();
        assert_eq!(
            wait_reject(&missing),
            network::snapshot_transfer::RejectReason::WrongPassword
        );

        // Wrong password -> WrongPassword.
        let wrong = Handle::open_isolated(
            Open::Join {
                selection: selection.clone(),
                name: b"WrongPass".to_vec(),
                token: 1,
                release: Release::V1_4,
            }
            .with_password(b"not-the-password"),
            None,
        )
        .unwrap();
        assert_eq!(
            wait_reject(&wrong),
            network::snapshot_transfer::RejectReason::WrongPassword
        );

        // Correct password -> joins lobby cleanly!
        let client = Handle::open_isolated(
            Open::Join {
                selection,
                name: b"Authorized".to_vec(),
                token: 1,
                release: Release::V1_4,
            }
            .with_password(config.password.as_bytes()),
            None,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut admitted = false;
        while !admitted {
            if let Some(Update::Lobby(view)) = client.poll()
                && view.snapshot.local_row(view.local_peer).is_some()
            {
                admitted = true;
            }
            assert!(
                Instant::now() < deadline,
                "authorized client never admitted"
            );
            thread::sleep(Duration::from_millis(10));
        }

        let _ = console_tx.send("quit\n".into());
        shutdown.trigger();
        drop(client);
        let result = server_thread.join().expect("server thread joined cleanly");
        assert!(result.is_ok(), "server returned error: {result:?}");
    }
    /// A lobby worker that ends on its own is an outcome the server loop can
    /// answer with `auto_restart`, not an error that ends the server.
    #[test]
    fn a_failed_lobby_worker_is_an_outcome_not_an_exit() {
        let config = ServerConfig {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            lan_discovery: false,
            auto_restart: true,
            ..ServerConfig::default()
        };
        let settings = settings_from_config(&config, Release::V1_4).unwrap();
        let token_names = default_token_names();
        let snapshot = config
            .build_initial_snapshot(settings, &token_names)
            .unwrap();
        let worker = Handle::open_isolated(
            Open::Host {
                address: config.bind,
                snapshot: snapshot.clone(),
                token_names,
            },
            None,
        )
        .unwrap();
        // Staged content with no start under way ends the worker with an error.
        worker
            .prepared(Ok(Content {
                level: 300001,
                parameter_bits: 10000f32.to_bits(),
                difficulty: 0,
                map_checksum: 0,
                fingerprint: [1; 32],
            }))
            .unwrap();
        let (_console_tx, console) = ConsoleReader::channel();
        let shutdown = ShutdownSignal::new();
        let mut out = SharedOutput::default();
        let mut bind = config.bind;
        let outcome = run_lobby_phase(
            &worker,
            &config,
            &mut bind,
            Instant::now(),
            1,
            snapshot,
            &console,
            &shutdown,
            &mut out,
            |_| {},
        )
        .expect("a lobby failure is an outcome");
        assert!(matches!(outcome, LobbyOutcome::Failed(error) if !error.is_empty()));
    }
}

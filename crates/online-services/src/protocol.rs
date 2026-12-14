//! Shared wire types and validation for the server directory HTTP/JSON API and
//! the room-code TCP relay control protocol.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::SocketAddr;

/// 32-character unambiguous uppercase alphabet (omits `0`, `O`, `1`, `I`).
pub const ROOM_CODE_ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Number of significant characters in a relay room code (formatted as `XXXX-XX`).
pub const ROOM_CODE_RAW_LEN: usize = 6;

/// Formatted room code length including the hyphen (`XXXX-XX`).
pub const ROOM_CODE_FORMATTED_LEN: usize = 7;

/// OpenMT2001 multiplayer supports up to 6 total players (host + 5 peers).
pub const MAX_LOBBY_PLAYERS: u8 = 6;

/// Length of the binary relay control header (`OMTR` + version + kind + u16 len).
pub const RELAY_HEADER_LEN: usize = 8;

/// Relay wire magic prefix.
pub const RELAY_MAGIC: &[u8; 4] = b"OMTR";

/// Relay wire protocol version.
pub const RELAY_VERSION: u8 = 1;

/// Maximum relay control frame payload size in bytes.
pub const RELAY_MAX_PAYLOAD: usize = 256;

/// Length of a host authentication token for `AcceptPeer`.
pub const HOST_TOKEN_LEN: usize = 16;

/// How clients connect to a listed lobby.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JoinMode {
    /// Direct TCP connection to `host:port`.
    Direct { address: String },
    /// Zero-port-forwarding connection via a relay room code (e.g. `ABCD-23`).
    Relay { room_code: String },
}

/// Request payload for `POST /v1/lobbies`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyRegistration {
    pub id: String,
    pub name: String,
    pub map: String,
    pub players: u8,
    pub max_players: u8,
    pub engine_version: String,
    pub join_mode: JoinMode,
    pub has_password: bool,
}

/// Public lobby entry returned by `GET /v1/lobbies` and `POST /v1/lobbies`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyListing {
    pub id: String,
    pub name: String,
    pub map: String,
    pub players: u8,
    pub max_players: u8,
    pub engine_version: String,
    pub join_mode: JoinMode,
    pub has_password: bool,
    pub ttl_remaining_secs: u64,
}

/// Response payload for `POST /v1/lobbies`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterResponse {
    pub lobby: LobbyListing,
    pub secret_token: String,
}

/// Response payload for `GET /v1/lobbies`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyListResponse {
    pub lobbies: Vec<LobbyListing>,
}

/// Validation errors for directory payloads and room codes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationError {
    InvalidLobbyId,
    InvalidName,
    InvalidMap,
    InvalidEngineVersion,
    InvalidPlayerCount,
    InvalidDirectAddress,
    InvalidRoomCode,
    InvalidSecretToken,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLobbyId => write!(f, "lobby id must be 1..=64 ASCII [A-Za-z0-9_-]"),
            Self::InvalidName => write!(f, "lobby name must be 1..=64 printable characters"),
            Self::InvalidMap => write!(f, "map name must be 1..=64 printable characters"),
            Self::InvalidEngineVersion => {
                write!(f, "engine_version must be 1..=32 non-whitespace ASCII")
            }
            Self::InvalidPlayerCount => {
                write!(
                    f,
                    "max_players must be 1..={MAX_LOBBY_PLAYERS} and players <= max_players"
                )
            }
            Self::InvalidDirectAddress => write!(f, "direct address must be a valid host:port"),
            Self::InvalidRoomCode => {
                write!(f, "room code must be 6 characters from the relay alphabet")
            }
            Self::InvalidSecretToken => {
                write!(
                    f,
                    "secret token must be 16..=128 printable ASCII characters"
                )
            }
        }
    }
}

impl std::error::Error for ValidationError {}

/// Validate a directory lobby ID (safe as a single URL path segment).
pub fn validate_lobby_id(id: &str) -> Result<(), ValidationError> {
    if id.is_empty() || id.len() > 64 {
        return Err(ValidationError::InvalidLobbyId);
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(ValidationError::InvalidLobbyId);
    }
    Ok(())
}

/// Validate a bearer secret token supplied by a host.
pub fn validate_secret_token(token: &str) -> Result<(), ValidationError> {
    if !(16..=128).contains(&token.len()) {
        return Err(ValidationError::InvalidSecretToken);
    }
    if !token.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(ValidationError::InvalidSecretToken);
    }
    Ok(())
}

fn validate_label(text: &str, max_len: usize) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty() && text.len() <= max_len && !text.chars().any(|c| c.is_control())
}

fn validate_direct_address(addr: &str) -> Result<(), ValidationError> {
    if addr.is_empty()
        || addr.len() > 128
        || addr.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(ValidationError::InvalidDirectAddress);
    }
    if addr.parse::<SocketAddr>().is_ok() {
        return Ok(());
    }
    let Some((host, port_str)) = addr.rsplit_once(':') else {
        return Err(ValidationError::InvalidDirectAddress);
    };
    let port: u16 = port_str
        .parse()
        .map_err(|_| ValidationError::InvalidDirectAddress)?;
    if port == 0 || host.is_empty() {
        return Err(ValidationError::InvalidDirectAddress);
    }
    let valid_host = host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if !valid_host {
        return Err(ValidationError::InvalidDirectAddress);
    }
    Ok(())
}

/// Normalize and validate a relay room code into canonical `XXXX-XX` uppercase form.
///
/// Accepts `ABCD-23`, `abcd-23`, or `abcd23`. Rejects ambiguous characters (`0`, `O`, `1`, `I`).
pub fn normalize_room_code(input: &str) -> Result<String, ValidationError> {
    let mut raw = [0u8; ROOM_CODE_RAW_LEN];
    let mut count = 0usize;
    for ch in input.trim().bytes() {
        if ch == b'-' {
            continue;
        }
        let upper = ch.to_ascii_uppercase();
        if !ROOM_CODE_ALPHABET.contains(&upper) {
            return Err(ValidationError::InvalidRoomCode);
        }
        if count >= ROOM_CODE_RAW_LEN {
            return Err(ValidationError::InvalidRoomCode);
        }
        raw[count] = upper;
        count += 1;
    }
    if count != ROOM_CODE_RAW_LEN {
        return Err(ValidationError::InvalidRoomCode);
    }
    let mut out = String::with_capacity(ROOM_CODE_FORMATTED_LEN);
    for (idx, &byte) in raw.iter().enumerate() {
        if idx == 4 {
            out.push('-');
        }
        out.push(byte as char);
    }
    Ok(out)
}

/// Format 6 random bytes into a canonical `XXXX-XX` room code.
pub fn format_room_code_from_bytes(bytes: &[u8; ROOM_CODE_RAW_LEN]) -> String {
    let mut out = String::with_capacity(ROOM_CODE_FORMATTED_LEN);
    for (idx, &byte) in bytes.iter().enumerate() {
        if idx == 4 {
            out.push('-');
        }
        let symbol = ROOM_CODE_ALPHABET[(byte & 0x1f) as usize];
        out.push(symbol as char);
    }
    out
}

impl LobbyRegistration {
    /// Validate all fields and normalize the room code if relay mode is selected.
    pub fn validate_and_normalize(mut self) -> Result<Self, ValidationError> {
        validate_lobby_id(&self.id)?;
        if !validate_label(&self.name, 64) {
            return Err(ValidationError::InvalidName);
        }
        if !validate_label(&self.map, 64) {
            return Err(ValidationError::InvalidMap);
        }
        if self.engine_version.is_empty()
            || self.engine_version.len() > 32
            || !self
                .engine_version
                .bytes()
                .all(|b| (0x21..=0x7e).contains(&b))
        {
            return Err(ValidationError::InvalidEngineVersion);
        }
        if self.max_players == 0
            || self.max_players > MAX_LOBBY_PLAYERS
            || self.players > self.max_players
        {
            return Err(ValidationError::InvalidPlayerCount);
        }
        self.join_mode = match self.join_mode {
            JoinMode::Direct { address } => {
                validate_direct_address(&address)?;
                JoinMode::Direct { address }
            }
            JoinMode::Relay { room_code } => {
                let normalized = normalize_room_code(&room_code)?;
                JoinMode::Relay {
                    room_code: normalized,
                }
            }
        };
        Ok(self)
    }
}

/// Relay rejection codes sent in `RelayFrame::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RelayErrorCode {
    NotFound = 1,
    RoomFull = 2,
    Unauthorized = 3,
    BadRequest = 4,
    CapacityExceeded = 5,
    Timeout = 6,
}

impl RelayErrorCode {
    pub fn from_u8(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::NotFound),
            2 => Some(Self::RoomFull),
            3 => Some(Self::Unauthorized),
            4 => Some(Self::BadRequest),
            5 => Some(Self::CapacityExceeded),
            6 => Some(Self::Timeout),
            _ => None,
        }
    }
}

impl fmt::Display for RelayErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "room not found or expired"),
            Self::RoomFull => write!(f, "room is full"),
            Self::Unauthorized => write!(f, "invalid host token"),
            Self::BadRequest => write!(f, "malformed relay request"),
            Self::CapacityExceeded => write!(f, "relay server at capacity"),
            Self::Timeout => write!(f, "host did not accept peer in time"),
        }
    }
}

/// Control frames exchanged before a relay connection switches to raw TCP splicing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelayFrame {
    /// Host -> Relay: create a new room (optional max peer cap, 0 uses server default).
    CreateRoom { max_peers: u8 },
    /// Client -> Relay: join an existing room by code.
    JoinRoom { room_code: String },
    /// Host data channel -> Relay: pair with a pending client connection.
    AcceptPeer {
        pair_id: u64,
        host_token: [u8; HOST_TOKEN_LEN],
    },
    /// Host control channel -> Relay: refresh idle room activity timestamp.
    Heartbeat,
    /// Relay -> Host control channel: room created successfully.
    RoomCreated {
        room_code: String,
        host_token: [u8; HOST_TOKEN_LEN],
    },
    /// Relay -> Host control channel: a client wants to join; open a data channel with `AcceptPeer`.
    IncomingPeer { pair_id: u64 },
    /// Relay -> Both host data channel and client: raw TCP byte splicing starts immediately after.
    Paired,
    /// Relay -> Host/Client: request rejected.
    Error { code: RelayErrorCode },
}

const KIND_CREATE_ROOM: u8 = 1;
const KIND_JOIN_ROOM: u8 = 2;
const KIND_ACCEPT_PEER: u8 = 3;
const KIND_HEARTBEAT: u8 = 4;
const KIND_ROOM_CREATED: u8 = 128;
const KIND_INCOMING_PEER: u8 = 129;
const KIND_PAIRED: u8 = 130;
const KIND_ERROR: u8 = 131;

/// Write one bounded relay control frame to `writer` in a single write, so a
/// reader polling with short timeouts never sees a header without its payload
/// for longer than one segment.
pub fn write_relay_frame(writer: &mut impl Write, frame: &RelayFrame) -> io::Result<()> {
    let bytes = encode_relay_frame(frame)?;
    writer.write_all(&bytes)?;
    writer.flush()
}

/// Encode one bounded relay control frame, header and payload together.
pub fn encode_relay_frame(frame: &RelayFrame) -> io::Result<Vec<u8>> {
    let mut payload = Vec::with_capacity(32);
    let kind = match frame {
        RelayFrame::CreateRoom { max_peers } => {
            payload.push(*max_peers);
            KIND_CREATE_ROOM
        }
        RelayFrame::JoinRoom { room_code } => {
            if room_code.len() > RELAY_MAX_PAYLOAD {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "room code exceeds relay payload cap",
                ));
            }
            payload.extend_from_slice(room_code.as_bytes());
            KIND_JOIN_ROOM
        }
        RelayFrame::AcceptPeer {
            pair_id,
            host_token,
        } => {
            payload.extend_from_slice(&pair_id.to_be_bytes());
            payload.extend_from_slice(host_token);
            KIND_ACCEPT_PEER
        }
        RelayFrame::Heartbeat => KIND_HEARTBEAT,
        RelayFrame::RoomCreated {
            room_code,
            host_token,
        } => {
            if room_code.len() != ROOM_CODE_FORMATTED_LEN {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "canonical room code must be 7 bytes",
                ));
            }
            payload.extend_from_slice(room_code.as_bytes());
            payload.extend_from_slice(host_token);
            KIND_ROOM_CREATED
        }
        RelayFrame::IncomingPeer { pair_id } => {
            payload.extend_from_slice(&pair_id.to_be_bytes());
            KIND_INCOMING_PEER
        }
        RelayFrame::Paired => KIND_PAIRED,
        RelayFrame::Error { code } => {
            payload.push(*code as u8);
            KIND_ERROR
        }
    };

    let len = u16::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "relay frame too large"))?;
    let mut bytes = Vec::with_capacity(RELAY_HEADER_LEN + payload.len());
    bytes.extend_from_slice(RELAY_MAGIC);
    bytes.push(RELAY_VERSION);
    bytes.push(kind);
    bytes.extend_from_slice(&len.to_be_bytes());
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

/// Check a relay header and return its frame kind and payload length.
fn parse_relay_header(header: &[u8; RELAY_HEADER_LEN]) -> io::Result<(u8, usize)> {
    if &header[..4] != RELAY_MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid relay magic",
        ));
    }
    if header[4] != RELAY_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported relay protocol version",
        ));
    }
    let payload_len = u16::from_be_bytes([header[6], header[7]]) as usize;
    if payload_len > RELAY_MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "relay payload exceeds limit",
        ));
    }
    Ok((header[5], payload_len))
}

/// Read one bounded relay control frame from `reader`.
///
/// A read timeout in the middle of a frame loses what was already read: use
/// [`RelayFrameReader`] on a stream that is polled with short timeouts.
pub fn read_relay_frame(reader: &mut impl Read) -> io::Result<RelayFrame> {
    let mut header = [0u8; RELAY_HEADER_LEN];
    reader.read_exact(&mut header)?;
    let (kind, payload_len) = parse_relay_header(&header)?;
    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        reader.read_exact(&mut payload)?;
    }
    decode_relay_payload(kind, payload)
}

/// Reads relay control frames from a stream polled with short read timeouts,
/// keeping a partly received frame between polls instead of losing sync.
///
/// It never reads past the end of a frame, so the bytes that follow `Paired`
/// stay in the stream for the raw splice.
#[derive(Debug, Default)]
pub struct RelayFrameReader {
    buffered: Vec<u8>,
}

impl RelayFrameReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while part of a frame has been received but not all of it.
    pub fn has_partial_frame(&self) -> bool {
        !self.buffered.is_empty()
    }

    /// Return the next complete frame, or `Ok(None)` if the read timed out
    /// (`WouldBlock` / `TimedOut`) first. The part already received is kept
    /// for the next call. End of stream is `UnexpectedEof`.
    pub fn read(&mut self, reader: &mut impl Read) -> io::Result<Option<RelayFrame>> {
        loop {
            let wanted = if self.buffered.len() < RELAY_HEADER_LEN {
                RELAY_HEADER_LEN - self.buffered.len()
            } else {
                let header: [u8; RELAY_HEADER_LEN] = self.buffered[..RELAY_HEADER_LEN]
                    .try_into()
                    .expect("header length checked");
                let (_, payload_len) = parse_relay_header(&header)?;
                (RELAY_HEADER_LEN + payload_len) - self.buffered.len()
            };
            if wanted == 0 {
                let header: [u8; RELAY_HEADER_LEN] = self.buffered[..RELAY_HEADER_LEN]
                    .try_into()
                    .expect("header length checked");
                let (kind, _) = parse_relay_header(&header)?;
                let payload = self.buffered.split_off(RELAY_HEADER_LEN);
                self.buffered.clear();
                return decode_relay_payload(kind, payload).map(Some);
            }
            let mut chunk = [0u8; RELAY_HEADER_LEN + RELAY_MAX_PAYLOAD];
            match reader.read(&mut chunk[..wanted]) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(read) => self.buffered.extend_from_slice(&chunk[..read]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        }
    }
}

fn decode_relay_payload(kind: u8, payload: Vec<u8>) -> io::Result<RelayFrame> {
    match kind {
        KIND_CREATE_ROOM => {
            let max_peers = match payload.as_slice() {
                [] => 0,
                [cap] => *cap,
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid CreateRoom payload",
                    ));
                }
            };
            Ok(RelayFrame::CreateRoom { max_peers })
        }
        KIND_JOIN_ROOM => {
            let room_code = String::from_utf8(payload).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "non-UTF8 JoinRoom code")
            })?;
            Ok(RelayFrame::JoinRoom { room_code })
        }
        KIND_ACCEPT_PEER => {
            if payload.len() != 8 + HOST_TOKEN_LEN {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid AcceptPeer payload length",
                ));
            }
            let pair_id = u64::from_be_bytes(payload[..8].try_into().unwrap());
            let host_token: [u8; HOST_TOKEN_LEN] = payload[8..].try_into().unwrap();
            Ok(RelayFrame::AcceptPeer {
                pair_id,
                host_token,
            })
        }
        KIND_HEARTBEAT => {
            if !payload.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Heartbeat must have empty payload",
                ));
            }
            Ok(RelayFrame::Heartbeat)
        }
        KIND_ROOM_CREATED => {
            if payload.len() != ROOM_CODE_FORMATTED_LEN + HOST_TOKEN_LEN {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid RoomCreated payload length",
                ));
            }
            let code_str = std::str::from_utf8(&payload[..ROOM_CODE_FORMATTED_LEN])
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid room code"))?;
            let room_code = normalize_room_code(code_str)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid room code"))?;
            let host_token: [u8; HOST_TOKEN_LEN] =
                payload[ROOM_CODE_FORMATTED_LEN..].try_into().unwrap();
            Ok(RelayFrame::RoomCreated {
                room_code,
                host_token,
            })
        }
        KIND_INCOMING_PEER => {
            if payload.len() != 8 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid IncomingPeer payload length",
                ));
            }
            let pair_id = u64::from_be_bytes(payload[..8].try_into().unwrap());
            Ok(RelayFrame::IncomingPeer { pair_id })
        }
        KIND_PAIRED => {
            if !payload.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Paired must have empty payload",
                ));
            }
            Ok(RelayFrame::Paired)
        }
        KIND_ERROR => {
            if payload.len() != 1 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid Error payload length",
                ));
            }
            let code = RelayErrorCode::from_u8(payload[0]).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "unknown relay error code")
            })?;
            Ok(RelayFrame::Error { code })
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unknown relay frame kind",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_code_normalization_and_ambiguity_rejection() {
        assert_eq!(normalize_room_code("abcd23").unwrap(), "ABCD-23");
        assert_eq!(normalize_room_code("  aBcD-23 ").unwrap(), "ABCD-23");
        assert_eq!(
            normalize_room_code("ABCD-01"),
            Err(ValidationError::InvalidRoomCode)
        );
        assert_eq!(
            normalize_room_code("ABOD-23"),
            Err(ValidationError::InvalidRoomCode)
        );
        assert_eq!(
            normalize_room_code("ABID-23"),
            Err(ValidationError::InvalidRoomCode)
        );
        assert_eq!(
            normalize_room_code("ABC-23"),
            Err(ValidationError::InvalidRoomCode)
        );
    }

    #[test]
    fn relay_frame_round_trip() {
        let frames = [
            RelayFrame::CreateRoom { max_peers: 5 },
            RelayFrame::JoinRoom {
                room_code: "ABCD-23".to_owned(),
            },
            RelayFrame::AcceptPeer {
                pair_id: 42,
                host_token: [0xAB; HOST_TOKEN_LEN],
            },
            RelayFrame::Heartbeat,
            RelayFrame::RoomCreated {
                room_code: "WXYZ-89".to_owned(),
                host_token: [0xCD; HOST_TOKEN_LEN],
            },
            RelayFrame::IncomingPeer { pair_id: 99 },
            RelayFrame::Paired,
            RelayFrame::Error {
                code: RelayErrorCode::NotFound,
            },
        ];

        for frame in frames {
            let mut buf = Vec::new();
            write_relay_frame(&mut buf, &frame).unwrap();
            let decoded = read_relay_frame(&mut buf.as_slice()).unwrap();
            assert_eq!(decoded, frame);
        }
    }
    /// A writer that records how many separate writes it received.
    #[derive(Default)]
    struct CountingWriter {
        writes: usize,
        bytes: Vec<u8>,
    }

    impl Write for CountingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A stream that hands out a few bytes, then times out, as a socket with a
    /// short read timeout does when a frame arrives in pieces.
    struct Trickle {
        data: Vec<u8>,
        at: usize,
        step: usize,
        times_out_next: bool,
    }

    impl Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.at == self.data.len() {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            if self.times_out_next {
                self.times_out_next = false;
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.times_out_next = true;
            let take = self.step.min(buf.len()).min(self.data.len() - self.at);
            buf[..take].copy_from_slice(&self.data[self.at..self.at + take]);
            self.at += take;
            Ok(take)
        }
    }

    #[test]
    fn relay_frames_are_written_in_one_piece() {
        for frame in [
            RelayFrame::Heartbeat,
            RelayFrame::IncomingPeer { pair_id: 7 },
            RelayFrame::JoinRoom {
                room_code: "ABCD-23".to_owned(),
            },
        ] {
            let mut writer = CountingWriter::default();
            write_relay_frame(&mut writer, &frame).unwrap();
            assert_eq!(writer.writes, 1, "{frame:?}");
            assert_eq!(
                read_relay_frame(&mut writer.bytes.as_slice()).unwrap(),
                frame
            );
        }
    }

    #[test]
    fn a_split_relay_frame_survives_read_timeouts() {
        let frame = RelayFrame::AcceptPeer {
            pair_id: 0x0102_0304,
            host_token: [0x5A; HOST_TOKEN_LEN],
        };
        let mut wire = encode_relay_frame(&frame).unwrap();
        // The next frame follows at once: it must not be consumed early.
        wire.extend_from_slice(&encode_relay_frame(&RelayFrame::Heartbeat).unwrap());
        for step in [1, 3, 7] {
            let mut stream = Trickle {
                data: wire.clone(),
                at: 0,
                step,
                times_out_next: true,
            };
            let mut reader = RelayFrameReader::new();
            let mut timeouts = 0;
            let first = loop {
                match reader.read(&mut stream).unwrap() {
                    Some(frame) => break frame,
                    None => {
                        timeouts += 1;
                        assert!(reader.has_partial_frame() || stream.at == 0);
                    }
                }
            };
            assert_eq!(first, frame, "step {step}");
            assert!(timeouts > 3, "the frame arrived without splitting");
            assert!(!reader.has_partial_frame());
            // The second frame is intact and the reader never read past it.
            let second = loop {
                if let Some(frame) = reader.read(&mut stream).unwrap() {
                    break frame;
                }
            };
            assert_eq!(second, RelayFrame::Heartbeat);
            assert_eq!(stream.at, stream.data.len());
        }
    }

    #[test]
    fn the_buffered_reader_stops_exactly_at_the_end_of_paired() {
        // Raw bytes follow `Paired` once the relay starts splicing.
        let mut wire = encode_relay_frame(&RelayFrame::Paired).unwrap();
        wire.extend_from_slice(b"raw game bytes");
        let mut cursor = io::Cursor::new(wire);
        let mut reader = RelayFrameReader::new();
        assert_eq!(reader.read(&mut cursor).unwrap(), Some(RelayFrame::Paired));
        let mut rest = Vec::new();
        cursor.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, b"raw game bytes");
    }

    #[test]
    fn the_buffered_reader_rejects_bad_frames_and_end_of_stream() {
        let mut bad_magic = encode_relay_frame(&RelayFrame::Heartbeat).unwrap();
        bad_magic[0] ^= 0xFF;
        let error = RelayFrameReader::new()
            .read(&mut bad_magic.as_slice())
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        let mut oversize = encode_relay_frame(&RelayFrame::Heartbeat).unwrap();
        oversize[6..8].copy_from_slice(&u16::MAX.to_be_bytes());
        let error = RelayFrameReader::new()
            .read(&mut oversize.as_slice())
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        let whole = encode_relay_frame(&RelayFrame::IncomingPeer { pair_id: 1 }).unwrap();
        let error = RelayFrameReader::new()
            .read(&mut &whole[..whole.len() - 1])
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }
}

//! Bounded v1 codec, deliberately distinct from DirectPlay (send: 0x4e2410).
//! Fixed 36-byte header, all integers little-endian:
//! [0..4] "OMT1", [4..6] version u16 (2), [6..8] tag u16,
//! [8..12] payload byte length u32, [12..28] session bytes, [28..36] sequence u64.
//! Tags: 1=roster, 2=start, 3=committed transfer, 4=Hello, 5=Welcome,
//! 6=lobby snapshot, 7=client lobby request, 8=denied, 9=read-only probe,
//! Lobby request subtypes: 0=join, 1=legacy absolute edit, 2=character direction
//! (signed byte), 3=ready toggle, 4=owned name (blob). New actions require peers
//! supporting their subtype. Version 2 added the release byte to the lobby
//! snapshot (after the map checksum) and to the join request (after the token).
//! 10=validated startup content, 11=start commit, 12=start content failure,
//! 13=command request, 14=ordered command commit, 15=kind8 deadline, 16=command rejected, 17=barrier, 18=state sample, 19=chat (payload sender, recipient mask, text),
//! 20=player inbox message (the 48 descriptor bytes), 21=map request (name),
//! 22=map piece (name, final u8, data length u16, data), 23=dropped command,
//! 24=standby directory (count, slot/rank/address entries), 25=resume handshake
//! (slot, next commit, deadline), 26=authority (slot, inherited deadline),
//! 27=resume refusal (ahead u8), 28=standby tail request (from u64),
//! 29=authority-directed lobby removal (no payload), 30=resume verdict,
//! 31=ping, 32=pong, 33=authority-dropped client (no payload),
//! 34=reconnect token (slot, 16-byte token), 35=reconnect request (slot, token, name),
//! 36=reconnect/spectator rejected (reason u8), 37=spectator hello (release, name),
//! 38=spectator welcome (slot, playing u8), 39=reconnect snapshot header,
//! 40=snapshot chunk (index u32, last u8, len u16, data),
//! 41=auth challenge (16-byte random nonce), 42=auth response (32-byte SHA-256 digest).
//! StartReady includes a u16 standby port.
//! Hello, Probe and SpectatorHello have a zero session; Welcome, SpectatorWelcome,
//! ReconnectRequest, ReconnectRejected, AuthChallenge and AuthResponse carry the
//! host's session. Admission frames
//! use sequence zero, outside the application sequence. Payloads are field encodings,
//! never Rust/native struct copies. Sequences start at zero per adopted link.
use super::lobby::{Request, Settings, Slot, Snapshot};
use super::{
    Content, Error, Frame, Message, Result, Row, RowKind, SLOTS, Start, Transfer,
    is_spectator_slot, snapshot_transfer,
};

pub const HEADER: usize = 36;
/// Version 2: the lobby snapshot and the join request carry the original
/// release (one byte after the map checksum, and after the token).
const VERSION: u16 = 2;
/// Large enough for one map piece: 2048 data bytes plus a 255-byte name.
pub const MAX_FRAME: usize = 2560;

/// Per-connection session/sequence validation. Advance only after full decoding.
pub struct Decoder {
    session: [u8; 16],
    next: u64,
}
impl Decoder {
    pub fn new(session: [u8; 16]) -> Result<Self> {
        if session == [0; 16] {
            return Err(Error::Session);
        }
        Ok(Self { session, next: 0 })
    }
    pub fn decode(&mut self, bytes: &[u8]) -> Result<Frame> {
        let frame = decode(bytes)?;
        self.accept(&frame)?;
        Ok(frame)
    }
    pub(super) fn accept(&mut self, frame: &Frame) -> Result<()> {
        if matches!(
            frame.message,
            Message::Hello
                | Message::Probe
                | Message::Welcome { .. }
                | Message::Resume { .. }
                | Message::ResumeTail { .. }
                | Message::ResumeVerdict { .. }
                | Message::ReconnectRequest { .. }
                | Message::ReconnectRejected { .. }
                | Message::SpectatorHello { .. }
                | Message::SpectatorWelcome { .. }
                | Message::AuthChallenge { .. }
                | Message::AuthResponse { .. }
        ) {
            return Err(Error::Tag);
        }
        if frame.session != self.session {
            return Err(Error::Session);
        }
        if frame.sequence != self.next {
            return Err(Error::Sequence);
        }
        self.next = self.next.checked_add(1).ok_or(Error::Exhausted)?;
        Ok(())
    }
}

fn validate(message: &Message) -> Result<()> {
    match message {
        Message::Chat(packet) => packet.validate()?,
        Message::MapRequest(name) => super::map_transfer::validate_name(name)?,
        Message::MapChunk(chunk) => chunk.validate()?,
        Message::Barrier { sender, .. } => {
            if usize::from(*sender) >= SLOTS {
                return Err(Error::Peer);
            }
        }
        Message::StateSample(sample) => sample.validate()?,
        Message::Lobby(snapshot) => snapshot.validate()?,
        Message::LobbyRequest(request) => request.validate()?,
        Message::Hello
        | Message::Probe
        | Message::LobbyDenied
        | Message::LobbyRemoved
        | Message::StartCommit
        | Message::StartFailure
        | Message::Ping
        | Message::Pong
        | Message::Dropped => {}
        Message::Welcome { slot } => {
            if !(1..SLOTS as u8).contains(slot) {
                return Err(Error::Peer);
            }
        }
        Message::Roster { content, rows } => {
            content.validate()?;
            let mut tokens = [false; 10];
            for row in rows {
                row.validate()?;
                if matches!(row.kind, RowKind::Human | RowKind::Ai) {
                    let token = row.token as usize;
                    if tokens[token] {
                        return Err(Error::Row);
                    }
                    tokens[token] = true;
                }
            }
        }
        Message::Start(start) => start.content.validate()?,
        Message::StartReady {
            content,
            standby_port,
        } => {
            content.validate()?;
            if *standby_port == 0 {
                return Err(Error::Peer);
            }
        }
        Message::Directory { entries } => super::directory::validate(entries)?,
        Message::Resume { slot, .. } | Message::Authority { slot, .. } => {
            if !(1..SLOTS as u8).contains(slot) {
                return Err(Error::Peer);
            }
        }
        Message::ResumeRejected { .. }
        | Message::ResumeTail { .. }
        | Message::ResumeVerdict { .. } => {}
        Message::CommandRequest(request) => {
            if request.payload.len() > 128 {
                return Err(Error::Oversized);
            }
        }
        Message::CommandDropped(request) => {
            if request.payload.len() > 128 {
                return Err(Error::Oversized);
            }
        }
        Message::CommandRejected { .. } | Message::CommandDeadline { .. } => {}
        Message::PlayerMessage(packet) => {
            // 0x451720 and 0x450a30 treat only signed kinds >= 33 as inbox
            // messages; sender and recipient are slots or -1 (broadcast).
            let kind = u32::from_le_bytes(packet[4..8].try_into().map_err(|_| Error::Truncated)?);
            if (kind as i32) < 0x21 {
                return Err(Error::Tag);
            }
            if [packet[0x14], packet[0x15]]
                .iter()
                .any(|&slot| slot != 0xff && usize::from(slot) >= SLOTS)
            {
                return Err(Error::Row);
            }
        }
        Message::CommandCommit(commit) => commit.request.validate()?,
        Message::Transfer(transfer) => {
            if transfer.category >= 52 || !(1..=6).contains(&transfer.owner) {
                return Err(Error::Row);
            }
        }
        Message::ReconnectToken { slot, token } => {
            if !(1..SLOTS as u8).contains(slot) {
                return Err(Error::Peer);
            }
            if *token == [0; 16] {
                return Err(Error::Content);
            }
        }
        Message::ReconnectRequest { slot, token, name } => {
            if !(1..SLOTS as u8).contains(slot) {
                return Err(Error::Peer);
            }
            if *token == [0; 16] {
                return Err(Error::Content);
            }
            if name.is_empty() || name.len() > 31 || !name.iter().all(|&b| b >= 32 && b != 127) {
                return Err(Error::Row);
            }
        }
        Message::ReconnectRejected { .. } => {}
        Message::SpectatorHello { name, .. } => {
            if name.is_empty() || name.len() > 31 || !name.iter().all(|&b| b >= 32 && b != 127) {
                return Err(Error::Row);
            }
        }
        Message::SpectatorWelcome { slot, .. } => {
            if !is_spectator_slot(*slot) {
                return Err(Error::Peer);
            }
        }
        Message::ReconnectSnapshot(header) => header.validate()?,
        Message::SnapshotChunk(chunk) => chunk.validate()?,
        Message::AuthChallenge { nonce } => {
            if *nonce == [0; 16] {
                return Err(Error::Content);
            }
        }
        Message::AuthResponse { .. } => {}
    }
    Ok(())
}

fn content(out: &mut Vec<u8>, content: Content) {
    out.extend_from_slice(&content.level.to_le_bytes());
    out.extend_from_slice(&content.parameter_bits.to_le_bytes());
    out.push(content.difficulty);
    out.extend_from_slice(&content.map_checksum.to_le_bytes());
    out.extend_from_slice(&content.fingerprint);
}
fn blob(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
}
fn encode_lobby_snapshot(payload: &mut Vec<u8>, snapshot: &Snapshot) {
    let settings = &snapshot.settings;
    blob(payload, &settings.name);
    payload.extend_from_slice(&settings.level.to_le_bytes());
    payload.extend_from_slice(&settings.parameter_bits.to_le_bytes());
    payload.push(settings.difficulty);
    blob(payload, &settings.map);
    payload.extend_from_slice(&settings.map_checksum.to_le_bytes());
    payload.push(settings.release.wire_code());
    payload.extend_from_slice(&snapshot.revision.to_le_bytes());
    for slot in &snapshot.rows {
        payload.push(match slot.player.kind {
            RowKind::Human => 0,
            RowKind::Ai => 1,
            RowKind::Open => 2,
            RowKind::Closed => 3,
        });
        payload.extend_from_slice(&[slot.player.token as u8, u8::from(slot.player.ready)]);
        blob(payload, &slot.player.name);
        payload.extend_from_slice(&[slot.peer.unwrap_or(255), slot.difficulty]);
    }
}
pub fn encode(frame: &Frame) -> Result<Vec<u8>> {
    envelope(frame)?;
    validate(&frame.message)?;
    let mut payload = Vec::new();
    let tag: u16 = match &frame.message {
        Message::Chat(packet) => {
            payload.extend_from_slice(&packet.sender.to_le_bytes());
            payload.push(packet.recipients);
            blob(&mut payload, &packet.text);
            19
        }
        Message::MapRequest(name) => {
            blob(&mut payload, name);
            21
        }
        Message::MapChunk(chunk) => {
            blob(&mut payload, &chunk.name);
            payload.push(u8::from(chunk.last));
            payload.extend_from_slice(&(chunk.data.len() as u16).to_le_bytes());
            payload.extend_from_slice(&chunk.data);
            22
        }
        Message::Lobby(snapshot) => {
            encode_lobby_snapshot(&mut payload, snapshot);
            6
        }
        Message::LobbyRequest(request) => {
            match request {
                Request::Join {
                    name,
                    token,
                    release,
                } => {
                    payload.extend_from_slice(&[0, *token as u8, release.wire_code()]);
                    blob(&mut payload, name);
                }
                Request::Edit { token, ready } => {
                    payload.extend_from_slice(&[1, *token as u8, u8::from(*ready)]);
                }
                Request::Character { direction } => {
                    payload.extend_from_slice(&[2, *direction as u8]);
                }
                Request::ToggleReady => payload.push(3),
                Request::Name { name } => {
                    payload.push(4);
                    blob(&mut payload, name);
                }
            }
            7
        }
        Message::Directory { entries } => {
            payload.push(entries.len() as u8);
            for (slot, rank, address) in entries {
                payload.push(*slot);
                payload.extend_from_slice(&rank.to_le_bytes());
                match address {
                    std::net::SocketAddr::V4(address) => {
                        payload.push(4);
                        payload.extend_from_slice(&address.ip().octets());
                    }
                    std::net::SocketAddr::V6(address) => {
                        payload.push(6);
                        payload.extend_from_slice(&address.ip().octets());
                        payload.extend_from_slice(&address.flowinfo().to_le_bytes());
                        payload.extend_from_slice(&address.scope_id().to_le_bytes());
                    }
                }
                payload.extend_from_slice(&address.port().to_le_bytes());
            }
            24
        }
        Message::StartReady {
            content: setup,
            standby_port,
        } => {
            content(&mut payload, *setup);
            payload.extend_from_slice(&standby_port.to_le_bytes());
            10
        }
        Message::Resume {
            slot,
            next_enqueued,
            deadline,
        } => {
            payload.push(*slot);
            payload.extend_from_slice(&next_enqueued.to_le_bytes());
            payload.extend_from_slice(&deadline.to_le_bytes());
            25
        }
        Message::Authority { slot, deadline } => {
            payload.push(*slot);
            payload.extend_from_slice(&deadline.to_le_bytes());
            26
        }
        Message::ResumeTail { from } => {
            payload.extend_from_slice(&from.to_le_bytes());
            28
        }
        Message::ResumeRejected { ahead } => {
            payload.push(u8::from(*ahead));
            27
        }
        Message::Ping => 31,
        Message::Pong => 32,
        Message::Dropped => 33,
        Message::ResumeVerdict { follow } => {
            payload.push(u8::from(*follow));
            30
        }
        Message::StartCommit => 11,
        Message::StartFailure => 12,
        Message::LobbyDenied => 8,
        Message::LobbyRemoved => 29,
        Message::Probe => 9,
        Message::Hello => 4,
        Message::Welcome { slot } => {
            payload.push(*slot);
            5
        }
        Message::Roster {
            content: setup,
            rows,
        } => {
            content(&mut payload, *setup);
            // Six rows in slot order: kind u8, character i8, ready u8,
            // name byte length u8, followed by that many non-NUL bytes.
            for row in rows {
                payload.push(match row.kind {
                    RowKind::Human => 0,
                    RowKind::Ai => 1,
                    RowKind::Open => 2,
                    RowKind::Closed => 3,
                });
                payload.extend_from_slice(&[
                    row.token as u8,
                    u8::from(row.ready),
                    row.name.len() as u8,
                ]);
                payload.extend_from_slice(&row.name);
            }
            1
        }
        Message::Start(start) => {
            // Content: level u32, parameter f32 bits u32, difficulty u8,
            // map checksum u32, fingerprint [u8;32]. Start appends seed u32.
            content(&mut payload, start.content);
            payload.extend_from_slice(&start.seed.to_le_bytes());
            2
        }
        Message::CommandRequest(request) => {
            payload.extend_from_slice(&request.serial.to_le_bytes());
            payload.push(request.owner);
            payload.extend_from_slice(&request.kind.to_le_bytes());
            blob(&mut payload, &request.payload);
            13
        }
        Message::CommandCommit(commit) => {
            payload.extend_from_slice(&commit.order.to_le_bytes());
            payload.extend_from_slice(&commit.due.to_le_bytes());
            payload.extend_from_slice(&commit.request.serial.to_le_bytes());
            payload.push(commit.request.owner);
            payload.extend_from_slice(&commit.request.kind.to_le_bytes());
            blob(&mut payload, &commit.request.payload);
            14
        }
        Message::CommandDeadline { after, tick } => {
            payload.extend_from_slice(&after.to_le_bytes());
            payload.extend_from_slice(&tick.to_le_bytes());
            15
        }
        Message::CommandRejected {
            serial,
            unsupported,
        } => {
            payload.extend_from_slice(&serial.to_le_bytes());
            payload.push(u8::from(*unsupported));
            16
        }
        Message::CommandDropped(request) => {
            payload.extend_from_slice(&request.serial.to_le_bytes());
            payload.push(request.owner);
            payload.extend_from_slice(&request.kind.to_le_bytes());
            blob(&mut payload, &request.payload);
            23
        }
        Message::Barrier { sender, complete } => {
            payload.extend_from_slice(&[*sender, *complete]);
            17
        }
        Message::PlayerMessage(packet) => {
            payload.extend_from_slice(packet);
            20
        }
        Message::StateSample(sample) => {
            payload.extend_from_slice(&[sample.sender, sample.available]);
            payload.extend_from_slice(&sample.tick.to_le_bytes());
            for sum in sample.sums {
                payload.extend_from_slice(&sum.to_le_bytes());
            }
            payload.extend_from_slice(&sample.round.to_le_bytes());
            payload.extend_from_slice(&sample.precision.to_le_bytes());
            18
        }
        Message::Transfer(transfer) => {
            // category u8, owner u8, amount i32, Total due u32.
            payload.extend_from_slice(&[transfer.category, transfer.owner]);
            payload.extend_from_slice(&transfer.amount.to_le_bytes());
            payload.extend_from_slice(&transfer.due.to_le_bytes());
            3
        }
        Message::ReconnectToken { slot, token } => {
            payload.push(*slot);
            payload.extend_from_slice(token);
            34
        }
        Message::ReconnectRequest { slot, token, name } => {
            payload.push(*slot);
            payload.extend_from_slice(token);
            blob(&mut payload, name);
            35
        }
        Message::ReconnectRejected { reason } => {
            payload.push(reason.wire_code());
            36
        }
        Message::SpectatorHello { name, release } => {
            payload.push(release.wire_code());
            blob(&mut payload, name);
            37
        }
        Message::SpectatorWelcome { slot, playing } => {
            payload.extend_from_slice(&[*slot, u8::from(*playing)]);
            38
        }
        Message::ReconnectSnapshot(header) => {
            payload.extend_from_slice(&[header.slot, header.authority]);
            payload.extend_from_slice(&header.tick.to_le_bytes());
            payload.extend_from_slice(&header.next_commit.to_le_bytes());
            payload.extend_from_slice(&header.deadline.to_le_bytes());
            payload.extend_from_slice(&header.next_request.to_le_bytes());
            payload.extend_from_slice(&header.total_bytes.to_le_bytes());
            payload.extend_from_slice(&header.sha256);
            encode_lobby_snapshot(&mut payload, &header.lobby);
            payload.push(header.owners.len() as u8);
            for owner in &header.owners {
                payload.push(owner.unwrap_or(255));
            }
            39
        }
        Message::SnapshotChunk(chunk) => {
            payload.extend_from_slice(&chunk.index.to_le_bytes());
            payload.push(u8::from(chunk.last));
            payload.extend_from_slice(&(chunk.data.len() as u16).to_le_bytes());
            payload.extend_from_slice(&chunk.data);
            40
        }
        Message::AuthChallenge { nonce } => {
            payload.extend_from_slice(nonce);
            41
        }
        Message::AuthResponse { digest } => {
            payload.extend_from_slice(digest);
            42
        }
    };
    if payload.len() > MAX_FRAME - HEADER {
        return Err(Error::Oversized);
    }
    let mut out = Vec::with_capacity(HEADER + payload.len());
    out.extend_from_slice(b"OMT1");
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&frame.session);
    out.extend_from_slice(&frame.sequence.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self.at.checked_add(N).ok_or(Error::Oversized)?;
        let bytes = self.bytes.get(self.at..end).ok_or(Error::Truncated)?;
        self.at = end;
        Ok(bytes.try_into().unwrap())
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take::<1>()?[0])
    }
    fn blob(&mut self) -> Result<Vec<u8>> {
        let length = self.byte()? as usize;
        let end = self.at + length;
        let bytes = self
            .bytes
            .get(self.at..end)
            .ok_or(Error::Truncated)?
            .to_vec();
        self.at = end;
        Ok(bytes)
    }
    fn release(&mut self) -> Result<crate::executable::release::Release> {
        crate::executable::release::Release::from_wire_code(self.byte()?).ok_or(Error::Content)
    }
    fn boolean(&mut self) -> Result<bool> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Row),
        }
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn content(&mut self) -> Result<Content> {
        Ok(Content {
            level: self.word()?,
            parameter_bits: self.word()?,
            difficulty: self.byte()?,
            map_checksum: self.word()?,
            fingerprint: self.take()?,
        })
    }
    fn row(&mut self) -> Result<Row> {
        let kind = match self.byte()? {
            0 => RowKind::Human,
            1 => RowKind::Ai,
            2 => RowKind::Open,
            3 => RowKind::Closed,
            _ => return Err(Error::Row),
        };
        let token = self.byte()? as i8;
        let ready = match self.byte()? {
            0 => false,
            1 => true,
            _ => return Err(Error::Row),
        };
        let length = usize::from(self.byte()?);
        if length > 31 {
            return Err(Error::Row);
        }
        let end = self.at + length;
        let name = self
            .bytes
            .get(self.at..end)
            .ok_or(Error::Truncated)?
            .to_vec();
        self.at = end;
        Ok(Row {
            kind,
            token,
            ready,
            name,
        })
    }
    fn lobby_snapshot(&mut self) -> Result<Snapshot> {
        let settings = Settings {
            name: self.blob()?,
            level: self.word()?,
            parameter_bits: self.word()?,
            difficulty: self.byte()?,
            map: self.blob()?,
            map_checksum: self.word()?,
            release: self.release()?,
        };
        let revision = u64::from_le_bytes(self.take()?);
        let mut rows = Vec::with_capacity(SLOTS);
        for _ in 0..SLOTS {
            let player = self.row()?;
            let peer = match self.byte()? {
                255 => None,
                peer => Some(peer),
            };
            rows.push(Slot {
                player,
                peer,
                difficulty: self.byte()?,
            });
        }
        Ok(Snapshot {
            settings,
            revision,
            rows: rows.try_into().map_err(|_| Error::Row)?,
        })
    }
}

/// Structural decoding only. Use `Decoder` or `Owner::receive` to reject replay
/// before any effects; bare frames carry no sender identity or authority.
pub fn decode(bytes: &[u8]) -> Result<Frame> {
    if bytes.len() > MAX_FRAME {
        return Err(Error::Oversized);
    }
    let mut header = Reader { bytes, at: 0 };
    if header.take::<4>()? != *b"OMT1" {
        return Err(Error::Magic);
    }
    if u16::from_le_bytes(header.take()?) != VERSION {
        return Err(Error::Version);
    }
    let tag = u16::from_le_bytes(header.take()?);
    let length = header.word()? as usize;
    if length > MAX_FRAME - HEADER {
        return Err(Error::Oversized);
    }
    let session = header.take()?;
    let sequence = u64::from_le_bytes(header.take()?);
    if bytes.len() < HEADER + length {
        return Err(Error::Truncated);
    }
    if bytes.len() > HEADER + length {
        return Err(Error::TrailingBytes);
    }
    let mut reader = Reader {
        bytes: &bytes[HEADER..],
        at: 0,
    };
    let message = match tag {
        19 => Message::Chat(super::chat::Packet {
            sender: reader.word()?,
            recipients: reader.byte()?,
            text: reader.blob()?,
        }),
        21 => Message::MapRequest(reader.blob()?),
        22 => {
            let name = reader.blob()?;
            let last = reader.boolean()?;
            let length = usize::from(u16::from_le_bytes(reader.take()?));
            let end = reader.at + length;
            let data = reader
                .bytes
                .get(reader.at..end)
                .ok_or(Error::Truncated)?
                .to_vec();
            reader.at = end;
            Message::MapChunk(super::map_transfer::Chunk { name, data, last })
        }
        13 => Message::CommandRequest(super::commands::Request {
            serial: u64::from_le_bytes(reader.take()?),
            owner: reader.byte()?,
            kind: reader.word()?,
            payload: reader.blob()?,
        }),
        14 => Message::CommandCommit(super::commands::Commit {
            order: u64::from_le_bytes(reader.take()?),
            due: reader.word()?,
            request: super::commands::Request {
                serial: u64::from_le_bytes(reader.take()?),
                owner: reader.byte()?,
                kind: reader.word()?,
                payload: reader.blob()?,
            },
        }),
        15 => Message::CommandDeadline {
            after: u64::from_le_bytes(reader.take()?),
            tick: reader.word()?,
        },
        17 => Message::Barrier {
            sender: reader.byte()?,
            complete: reader.byte()?,
        },
        20 => Message::PlayerMessage(reader.take()?),
        18 => {
            let sender = reader.byte()?;
            let available = reader.byte()?;
            let tick = reader.word()?;
            let mut sums = [0; 5];
            for sum in &mut sums {
                *sum = reader.word()?;
            }
            Message::StateSample(super::synchronization::Sample {
                sender,
                available,
                tick,
                sums,
                round: u16::from_le_bytes(reader.take()?),
                precision: u16::from_le_bytes(reader.take()?),
            })
        }
        16 => Message::CommandRejected {
            serial: u64::from_le_bytes(reader.take()?),
            unsupported: reader.boolean()?,
        },
        23 => Message::CommandDropped(super::commands::Request {
            serial: u64::from_le_bytes(reader.take()?),
            owner: reader.byte()?,
            kind: reader.word()?,
            payload: reader.blob()?,
        }),
        24 => {
            let count = usize::from(reader.byte()?);
            if count >= SLOTS {
                return Err(Error::Oversized);
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let slot = reader.byte()?;
                let rank = u64::from_le_bytes(reader.take()?);
                let address = match reader.byte()? {
                    4 => {
                        let ip = std::net::Ipv4Addr::from(reader.take::<4>()?);
                        std::net::SocketAddr::from((ip, u16::from_le_bytes(reader.take()?)))
                    }
                    6 => {
                        let ip = std::net::Ipv6Addr::from(reader.take::<16>()?);
                        let flowinfo = u32::from_le_bytes(reader.take()?);
                        let scope_id = u32::from_le_bytes(reader.take()?);
                        std::net::SocketAddr::V6(std::net::SocketAddrV6::new(
                            ip,
                            u16::from_le_bytes(reader.take()?),
                            flowinfo,
                            scope_id,
                        ))
                    }
                    _ => return Err(Error::Tag),
                };
                entries.push((slot, rank, address));
            }
            Message::Directory { entries }
        }
        25 => Message::Resume {
            slot: reader.byte()?,
            next_enqueued: u64::from_le_bytes(reader.take()?),
            deadline: reader.word()?,
        },
        26 => Message::Authority {
            slot: reader.byte()?,
            deadline: reader.word()?,
        },
        28 => Message::ResumeTail {
            from: u64::from_le_bytes(reader.take()?),
        },
        27 => Message::ResumeRejected {
            ahead: reader.boolean()?,
        },
        30 => Message::ResumeVerdict {
            follow: reader.boolean()?,
        },
        10 => Message::StartReady {
            content: reader.content()?,
            standby_port: u16::from_le_bytes(reader.take()?),
        },
        31 => Message::Ping,
        32 => Message::Pong,
        33 => Message::Dropped,
        11 => Message::StartCommit,
        12 => Message::StartFailure,
        6 => Message::Lobby(reader.lobby_snapshot()?),
        7 => Message::LobbyRequest(match reader.byte()? {
            0 => {
                let token = reader.byte()? as i8;
                let release = reader.release()?;
                Request::Join {
                    name: reader.blob()?,
                    token,
                    release,
                }
            }
            1 => Request::Edit {
                token: reader.byte()? as i8,
                ready: reader.boolean()?,
            },
            2 => Request::Character {
                direction: reader.byte()? as i8,
            },
            3 => Request::ToggleReady,
            4 => Request::Name {
                name: reader.blob()?,
            },
            _ => return Err(Error::Tag),
        }),
        1 => {
            let content = reader.content()?;
            let mut rows = Vec::with_capacity(SLOTS);
            for _ in 0..SLOTS {
                rows.push(reader.row()?);
            }
            Message::Roster {
                content,
                rows: rows.try_into().map_err(|_| Error::Row)?,
            }
        }
        2 => Message::Start(Start {
            content: reader.content()?,
            seed: reader.word()?,
        }),
        3 => Message::Transfer(Transfer {
            category: reader.byte()?,
            owner: reader.byte()?,
            amount: reader.word()? as i32,
            due: reader.word()?,
        }),
        8 => Message::LobbyDenied,
        29 => Message::LobbyRemoved,
        9 => Message::Probe,
        4 => Message::Hello,
        5 => Message::Welcome {
            slot: reader.byte()?,
        },
        34 => Message::ReconnectToken {
            slot: reader.byte()?,
            token: reader.take()?,
        },
        35 => Message::ReconnectRequest {
            slot: reader.byte()?,
            token: reader.take()?,
            name: reader.blob()?,
        },
        36 => Message::ReconnectRejected {
            reason: snapshot_transfer::RejectReason::from_wire_code(reader.byte()?)?,
        },
        37 => {
            let release = reader.release()?;
            let name = reader.blob()?;
            Message::SpectatorHello { name, release }
        }
        38 => Message::SpectatorWelcome {
            slot: reader.byte()?,
            playing: reader.boolean()?,
        },
        39 => {
            let slot = reader.byte()?;
            let authority = reader.byte()?;
            let tick = reader.word()?;
            let next_commit = u64::from_le_bytes(reader.take()?);
            let deadline = reader.word()?;
            let next_request = u64::from_le_bytes(reader.take()?);
            let total_bytes = reader.word()?;
            let sha256 = reader.take()?;
            let lobby = reader.lobby_snapshot()?;
            let owner_count = usize::from(reader.byte()?);
            if owner_count == 0 || owner_count > SLOTS {
                return Err(Error::Row);
            }
            let mut owners = Vec::with_capacity(owner_count);
            for _ in 0..owner_count {
                owners.push(match reader.byte()? {
                    255 => None,
                    peer => Some(peer),
                });
            }
            Message::ReconnectSnapshot(Box::new(snapshot_transfer::SnapshotHeader {
                slot,
                authority,
                tick,
                next_commit,
                deadline,
                next_request,
                total_bytes,
                sha256,
                lobby,
                owners,
            }))
        }
        40 => {
            let index = reader.word()?;
            let last = reader.boolean()?;
            let length = usize::from(u16::from_le_bytes(reader.take()?));
            let end = reader.at + length;
            let data = reader
                .bytes
                .get(reader.at..end)
                .ok_or(Error::Truncated)?
                .to_vec();
            reader.at = end;
            Message::SnapshotChunk(snapshot_transfer::Chunk { index, data, last })
        }
        41 => Message::AuthChallenge {
            nonce: reader.take()?,
        },
        42 => Message::AuthResponse {
            digest: reader.take()?,
        },
        _ => return Err(Error::Tag),
    };
    if reader.at != reader.bytes.len() {
        return Err(Error::TrailingBytes);
    }
    validate(&message)?;
    let frame = Frame {
        session,
        sequence,
        message,
    };
    envelope(&frame)?;
    Ok(frame)
}

fn envelope(frame: &Frame) -> Result<()> {
    if matches!(
        frame.message,
        Message::Hello | Message::Probe | Message::SpectatorHello { .. }
    ) != (frame.session == [0; 16])
    {
        return Err(Error::Session);
    }
    if matches!(
        frame.message,
        Message::Hello
            | Message::Probe
            | Message::Welcome { .. }
            | Message::Resume { .. }
            | Message::ResumeTail { .. }
            | Message::ResumeVerdict { .. }
            | Message::ReconnectRequest { .. }
            | Message::ReconnectRejected { .. }
            | Message::SpectatorHello { .. }
            | Message::SpectatorWelcome { .. }
            | Message::AuthChallenge { .. }
            | Message::AuthResponse { .. }
    ) && frame.sequence != 0
    {
        return Err(Error::Sequence);
    }
    Ok(())
}

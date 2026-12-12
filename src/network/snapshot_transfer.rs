//! Bounded deterministic world snapshot transfer for mid-game reconnect and
//! read-only spectators.
//!
//! Snapshots travel inside the application sequence on the authority's ordered
//! gameplay stream: one `SnapshotHeader` followed by zero-based 2048-byte
//! `Chunk` frames ending with `last: true`. Receivers validate length, chunk
//! order, and SHA-256 integrity before admitting a `CompletedSnapshot`.
use super::{Error, Result, SLOTS, TOTAL_PEERS, is_spectator_slot, lobby};
use sha2::{Digest, Sha256};

/// Maximum snapshot payload bytes per wire frame (fits inside `codec::MAX_FRAME`).
pub const CHUNK: usize = 2048;

/// Upper bound on an admissible world snapshot (16 MiB).
pub const MAX_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;

/// Maximum valid 0-based chunk index for `MAX_SNAPSHOT_BYTES`.
pub const MAX_CHUNKS: u32 = (MAX_SNAPSHOT_BYTES / CHUNK + 1) as u32;

/// Admission refusal returned to a reconnecting player, joining spectator,
/// or client that fails server password authentication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    InvalidToken,
    SlotOccupied,
    MatchEnded,
    SeatEliminated,
    SpectatorsFull,
    NotPlaying,
    WrongPassword,
}

impl RejectReason {
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::InvalidToken => 0,
            Self::SlotOccupied => 1,
            Self::MatchEnded => 2,
            Self::SeatEliminated => 3,
            Self::SpectatorsFull => 4,
            Self::NotPlaying => 5,
            Self::WrongPassword => 6,
        }
    }

    pub const fn from_wire_code(code: u8) -> Result<Self> {
        match code {
            0 => Ok(Self::InvalidToken),
            1 => Ok(Self::SlotOccupied),
            2 => Ok(Self::MatchEnded),
            3 => Ok(Self::SeatEliminated),
            4 => Ok(Self::SpectatorsFull),
            5 => Ok(Self::NotPlaying),
            6 => Ok(Self::WrongPassword),
            _ => Err(Error::Row),
        }
    }
}

impl std::fmt::Display for RejectReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::InvalidToken => "Invalid reconnect credentials or session mismatch.",
            Self::SlotOccupied => "That player seat is already connected.",
            Self::MatchEnded => "The match has already ended.",
            Self::SeatEliminated => "That player's company has already been eliminated.",
            Self::SpectatorsFull => "The spectator limit for this session has been reached.",
            Self::NotPlaying => "The session is not currently accepting that request.",
            Self::WrongPassword => "Wrong password. Check the server password and try again.",
        };
        f.write_str(text)
    }
}

/// Deterministic world + lockstep metadata sent before snapshot chunks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotHeader {
    /// Peer slot assigned to the receiver (`1..SLOTS` player, `SLOTS..TOTAL_PEERS` spectator).
    pub slot: u8,
    /// Current authority peer slot (`0..SLOTS`).
    pub authority: u8,
    /// Exact simulation tick at which the snapshot was captured.
    pub tick: u32,
    /// Commit order (`next_commit` / `next_enqueued`) immediately following the snapshot.
    pub next_commit: u64,
    /// Current granted lockstep ceiling (`deadline >= tick`).
    pub deadline: u32,
    /// Next expected command request serial for a reconnecting player (0 for spectators).
    pub next_request: u64,
    /// Total byte length of the serialized world snapshot.
    pub total_bytes: u32,
    /// SHA-256 digest of the complete world snapshot bytes.
    pub sha256: [u8; 32],
    /// Frozen lobby snapshot (roster, settings, peer-to-row bindings).
    pub lobby: lobby::Snapshot,
    /// Compact player-index -> `Option<peer_slot>` ownership map.
    pub owners: Vec<Option<u8>>,
}

impl SnapshotHeader {
    pub fn validate(&self) -> Result<()> {
        if self.slot == 0 || usize::from(self.slot) >= TOTAL_PEERS {
            return Err(Error::Peer);
        }
        if usize::from(self.authority) >= SLOTS || self.authority == self.slot {
            return Err(Error::Peer);
        }
        if self.deadline < self.tick {
            return Err(Error::Sequence);
        }
        if (self.total_bytes as usize) > MAX_SNAPSHOT_BYTES {
            return Err(Error::Oversized);
        }
        self.lobby.validate()?;
        if self.owners.is_empty() || self.owners.len() > SLOTS {
            return Err(Error::Row);
        }
        let mut seen = [false; SLOTS];
        for peer in self.owners.iter().flatten().copied() {
            let entry = seen.get_mut(usize::from(peer)).ok_or(Error::Peer)?;
            if *entry {
                return Err(Error::Peer);
            }
            *entry = true;
        }
        if !seen[usize::from(self.authority)] {
            return Err(Error::Peer);
        }
        if is_spectator_slot(self.slot) {
            if self.next_request != 0 {
                return Err(Error::Sequence);
            }
        } else if !seen[usize::from(self.slot)] {
            return Err(Error::Peer);
        }
        Ok(())
    }
}

/// One bounded piece of a serialized deterministic world snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub index: u32,
    pub data: Vec<u8>,
    pub last: bool,
}

impl Chunk {
    pub(super) fn validate(&self) -> Result<()> {
        if self.index > MAX_CHUNKS {
            return Err(Error::Sequence);
        }
        if self.data.len() > CHUNK {
            return Err(Error::Oversized);
        }
        Ok(())
    }
}

/// Complete, SHA-256 verified world snapshot ready for restoration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletedSnapshot {
    pub header: SnapshotHeader,
    pub bytes: Vec<u8>,
}

/// Compute SHA-256 digest of snapshot bytes.
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

/// Chunks a world snapshot into bounded `CHUNK`-byte frames.
#[derive(Clone, Debug)]
pub struct Source {
    bytes: Vec<u8>,
    next: usize,
}

impl Source {
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(Error::Oversized);
        }
        Ok(Self { bytes, next: 0 })
    }

    pub fn pieces(&self) -> usize {
        if self.bytes.is_empty() {
            1
        } else {
            self.bytes.len().div_ceil(CHUNK)
        }
    }

    pub fn peek(&self) -> Option<Chunk> {
        let total = self.pieces();
        if self.next >= total {
            return None;
        }
        let start = self.next * CHUNK;
        let end = self.bytes.len().min(start + CHUNK);
        Some(Chunk {
            index: self.next as u32,
            data: self.bytes[start..end].to_vec(),
            last: self.next + 1 == total,
        })
    }

    pub fn advance(&mut self) {
        self.next += 1;
    }

    pub fn finished(&self) -> bool {
        self.next >= self.pieces()
    }
}

/// Reassembles and verifies incoming snapshot chunks fail-closed.
#[derive(Clone, Debug)]
pub struct Receiver {
    header: SnapshotHeader,
    next_index: u32,
    bytes: Vec<u8>,
}

impl Receiver {
    pub fn new(header: SnapshotHeader) -> Result<Self> {
        header.validate()?;
        let initial_cap = (header.total_bytes as usize).min(64 * 1024);
        Ok(Self {
            header,
            next_index: 0,
            bytes: Vec::with_capacity(initial_cap),
        })
    }

    pub fn header(&self) -> &SnapshotHeader {
        &self.header
    }

    /// Admit one chunk in order. Returns `Ok(Some(snapshot))` on the verified
    /// final chunk, `Ok(None)` while more chunks are expected, or `Err` on any
    /// ordering, length, or digest violation.
    pub fn push(&mut self, chunk: Chunk) -> Result<Option<CompletedSnapshot>> {
        chunk.validate()?;
        if chunk.index != self.next_index {
            return Err(Error::Sequence);
        }
        if !chunk.last && chunk.data.is_empty() {
            return Err(Error::Content);
        }
        let total = self.header.total_bytes as usize;
        let next_len = self
            .bytes
            .len()
            .checked_add(chunk.data.len())
            .ok_or(Error::Oversized)?;
        if next_len > total {
            return Err(Error::Oversized);
        }
        self.bytes.extend_from_slice(&chunk.data);
        self.next_index = self.next_index.checked_add(1).ok_or(Error::Exhausted)?;
        if !chunk.last {
            return Ok(None);
        }
        if self.bytes.len() != total {
            return Err(Error::Truncated);
        }
        if sha256(&self.bytes) != self.header.sha256 {
            return Err(Error::Content);
        }
        Ok(Some(CompletedSnapshot {
            header: self.header.clone(),
            bytes: std::mem::take(&mut self.bytes),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executable::release::Release;

    fn sample_header(bytes: &[u8]) -> SnapshotHeader {
        let mut lobby = lobby::Snapshot::host(
            lobby::Settings {
                name: b"Snap".to_vec(),
                level: 300001,
                parameter_bits: 10000f32.to_bits(),
                difficulty: 1,
                map: b"snap.lua".to_vec(),
                map_checksum: 42,
                release: Release::V1_4,
            },
            b"Host".to_vec(),
            0,
        )
        .unwrap();
        lobby
            .request(
                1,
                lobby::Request::Join {
                    name: b"Guest".to_vec(),
                    token: 1,
                    release: Release::V1_4,
                },
            )
            .unwrap();
        SnapshotHeader {
            slot: 1,
            authority: 0,
            tick: 50,
            next_commit: 3,
            deadline: 75,
            next_request: 2,
            total_bytes: bytes.len() as u32,
            sha256: sha256(bytes),
            lobby,
            owners: vec![Some(0), Some(1)],
        }
    }

    #[test]
    fn source_and_receiver_round_trip_empty_exact_and_multi_chunk_snapshots() {
        for length in [0, 1, 17, CHUNK, CHUNK + 1, CHUNK * 3, CHUNK * 3 + 77] {
            let payload: Vec<u8> = (0..length).map(|i| (i * 31 % 251) as u8).collect();
            let header = sample_header(&payload);
            let mut source = Source::new(payload.clone()).unwrap();
            let mut receiver = Receiver::new(header.clone()).unwrap();
            let mut completed = None;
            while let Some(chunk) = source.peek() {
                source.advance();
                let res = receiver.push(chunk).unwrap();
                if res.is_some() {
                    assert!(source.finished());
                    completed = res;
                }
            }
            let completed = completed.expect("final chunk did not complete snapshot");
            assert_eq!(completed.header, header);
            assert_eq!(completed.bytes, payload);
        }
    }

    #[test]
    fn receiver_rejects_corrupt_digest_truncated_oversized_and_out_of_order_chunks() {
        let payload = vec![0xAB; CHUNK + 10];
        let header = sample_header(&payload);

        // Wrong index.
        let mut r = Receiver::new(header.clone()).unwrap();
        assert_eq!(
            r.push(Chunk {
                index: 1,
                data: vec![0xAB; 10],
                last: false,
            }),
            Err(Error::Sequence)
        );

        // Non-final empty chunk.
        let mut r = Receiver::new(header.clone()).unwrap();
        assert_eq!(
            r.push(Chunk {
                index: 0,
                data: vec![],
                last: false,
            }),
            Err(Error::Content)
        );

        // Premature final chunk (truncated).
        let mut r = Receiver::new(header.clone()).unwrap();
        assert_eq!(
            r.push(Chunk {
                index: 0,
                data: vec![0xAB; 10],
                last: true,
            }),
            Err(Error::Truncated)
        );

        // Exceeding declared total_bytes.
        let mut r = Receiver::new(header.clone()).unwrap();
        r.push(Chunk {
            index: 0,
            data: vec![0xAB; CHUNK],
            last: false,
        })
        .unwrap();
        assert_eq!(
            r.push(Chunk {
                index: 1,
                data: vec![0xAB; 11],
                last: true,
            }),
            Err(Error::Oversized)
        );

        // Corrupted payload byte fails SHA-256 verification.
        let mut r = Receiver::new(header).unwrap();
        r.push(Chunk {
            index: 0,
            data: vec![0xAB; CHUNK],
            last: false,
        })
        .unwrap();
        assert_eq!(
            r.push(Chunk {
                index: 1,
                data: vec![0xAC; 10],
                last: true,
            }),
            Err(Error::Content)
        );
    }
}

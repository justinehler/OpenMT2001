//! Six distinct rows and authority checks for the original lobby (0x4a10b0,
//! 0x4a1b40, 0x4a215a). Peer slots are transport identities, not row indices.
use super::{Error, Result, Row, RowKind, SLOTS};
use crate::executable::release::Release;
pub mod worker;

/// Role requested when joining a multiplayer lobby or active match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JoinRole {
    /// Occupies one of the 6 player company rows and participates in lockstep turns.
    #[default]
    Player,
    /// Read-only observer: occupies no company row, cannot submit gameplay
    /// commands, and never stalls lockstep turn advancement.
    Spectator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: Vec<u8>,
    pub level: u32,
    pub parameter_bits: u32,
    pub difficulty: u8,
    pub map: Vec<u8>,
    /// Additive byte checksum of the advertised launch map (0x48d850).
    pub map_checksum: u32,
    /// The original release the host plays, which a joining player's must match.
    pub release: Release,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub player: Row,
    pub peer: Option<u8>,
    pub difficulty: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub settings: Settings,
    pub revision: u64,
    pub rows: [Slot; SLOTS],
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Join {
        name: Vec<u8>,
        token: i8,
        /// The original release the joining player plays.
        release: Release,
    },
    /// No target row or peer can be supplied by a client.
    Edit { token: i8, ready: bool },
    /// Resolve one arrow against the authority's current roster. The sender's
    /// transport identity selects the row, as with legacy Edit requests.
    Character { direction: i8 },
    /// Change only readiness, preserving intervening character selections.
    ToggleReady,
    /// Rename only the row owned by the sender's transport identity.
    Name { name: Vec<u8> },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Character { row: usize, direction: i8 },
    Ready,
    Kind(usize),
    Difficulty(usize),
    Start,
}
fn text(bytes: &[u8], max: usize) -> bool {
    !bytes.is_empty() && bytes.len() <= max && bytes.iter().all(|&b| b >= 32 && b != 127)
}
/// Name edits use the same printable Windows-1252 alphabet as the local editor.
/// Undefined code-page bytes cannot be entered locally and are rejected on the wire.
fn valid_name(name: &[u8]) -> bool {
    name.len() <= 31
        && name.iter().all(|&b| b >= 32 && b != 127)
        && !name
            .iter()
            .any(|b| matches!(b, 0x81 | 0x8d | 0x8f | 0x90 | 0x9d))
}
impl Settings {
    pub(super) fn validate(&self) -> Result<()> {
        if !text(&self.name, 31)
            || !text(&self.map, 31)
            || self.level == 0
            || self.difficulty > 2
            || !f32::from_bits(self.parameter_bits).is_finite()
        {
            return Err(Error::Content);
        }
        Ok(())
    }
}
impl Snapshot {
    pub fn host(settings: Settings, name: Vec<u8>, token: i8) -> Result<Self> {
        // Per-row difficulty is independent of the scenario difficulty (+44).
        let difficulty = 0;
        let mut snapshot = Self {
            settings,
            revision: 1,
            rows: std::array::from_fn(|_| Slot {
                player: Row {
                    kind: RowKind::Open,
                    token: -1,
                    ready: false,
                    name: vec![],
                },
                peer: None,
                difficulty,
            }),
        };
        snapshot.rows[0].player = Row {
            kind: RowKind::Human,
            token,
            ready: true,
            name,
        };
        snapshot.rows[0].peer = Some(0);
        snapshot.validate()?;
        Ok(snapshot)
    }
    pub fn validate(&self) -> Result<()> {
        self.settings.validate()?;
        if self.revision == 0 || self.rows[0].peer != Some(0) {
            return Err(Error::Row);
        }
        let mut tokens = [false; 10];
        let mut peers = [false; SLOTS];
        for slot in &self.rows {
            slot.player.validate()?;
            if slot.difficulty > 2 {
                return Err(Error::Row);
            }
            if matches!(slot.player.kind, RowKind::Human | RowKind::Ai) {
                if !slot.player.name.is_empty() && !text(&slot.player.name, 31) {
                    return Err(Error::Row);
                }
                let token = slot.player.token as usize;
                if tokens[token] {
                    return Err(Error::Row);
                }
                tokens[token] = true;
            }
            if (slot.player.kind == RowKind::Human) != slot.peer.is_some() {
                return Err(Error::Peer);
            }
            if let Some(peer) = slot.peer {
                let used = peers.get_mut(peer as usize).ok_or(Error::Peer)?;
                if *used {
                    return Err(Error::Peer);
                }
                *used = true;
            }
        }
        Ok(())
    }
    pub fn local_row(&self, peer: u8) -> Option<usize> {
        self.rows.iter().position(|r| r.peer == Some(peer))
    }
    pub fn capacity(&self) -> (usize, usize) {
        (
            self.rows
                .iter()
                .filter(|r| r.player.kind == RowKind::Human)
                .count(),
            self.rows
                .iter()
                .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Open))
                .count(),
        )
    }
    pub fn start_enabled(&self) -> bool {
        self.validate().is_ok()
            && self
                .rows
                .iter()
                .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
                .count()
                > 1
            && self.rows.iter().all(|r| {
                !matches!(r.player.kind, RowKind::Human | RowKind::Ai)
                    || (r.player.ready && r.player.token >= 0 && !r.player.name.is_empty())
            })
    }
    fn change(&mut self, edit: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let mut next = self.clone();
        edit(&mut next)?;
        next.revision = self.revision.checked_add(1).ok_or(Error::Exhausted)?;
        next.validate()?;
        *self = next;
        Ok(())
    }
    fn unused(&self, current: i8, direction: i8) -> Result<i8> {
        if !matches!(direction, -1 | 1) {
            return Err(Error::Row);
        }
        (1..=10)
            .map(|n| (current + n * direction).rem_euclid(10))
            .find(|t| self.rows.iter().all(|r| r.player.token != *t))
            .ok_or(Error::Row)
    }
    /// Whether another populated row already carries `name` (ASCII case-insensitive).
    pub fn name_taken_elsewhere(&self, own_row: usize, name: &[u8]) -> bool {
        self.rows.iter().enumerate().any(|(index, slot)| {
            index != own_row
                && matches!(slot.player.kind, RowKind::Human | RowKind::Ai)
                && slot.player.name.eq_ignore_ascii_case(name)
        })
    }
    /// Disambiguate a human player's name against populated rows by appending
    /// `" 2"`, `" 3"`, ... while staying within the 31-byte wire limit.
    fn unique_name(&self, requested: Vec<u8>, own_row: Option<usize>) -> Vec<u8> {
        let taken = |candidate: &[u8]| {
            self.rows.iter().enumerate().any(|(index, slot)| {
                own_row != Some(index)
                    && matches!(slot.player.kind, RowKind::Human | RowKind::Ai)
                    && slot.player.name.eq_ignore_ascii_case(candidate)
            })
        };
        if !taken(&requested) {
            return requested;
        }
        for number in 2usize.. {
            let suffix = format!(" {number}");
            let base_len = requested.len().min(31 - suffix.len());
            let mut candidate = requested[..base_len].to_vec();
            candidate.extend_from_slice(suffix.as_bytes());
            if !taken(&candidate) {
                return candidate;
            }
        }
        unreachable!()
    }
    pub fn request(&mut self, peer: u8, request: Request) -> Result<()> {
        request.validate()?;
        self.change(|next| match request {
            Request::Join { name, token, .. } => {
                if peer == 0 || peer as usize >= SLOTS || next.local_row(peer).is_some() {
                    return Err(Error::Peer);
                }
                let token = if (0..10).contains(&token)
                    && next.rows.iter().all(|r| r.player.token != token)
                {
                    token
                } else {
                    next.unused(-1, 1)?
                };
                let name = next.unique_name(name, None);
                let row = next
                    .rows
                    .iter_mut()
                    .find(|r| r.player.kind == RowKind::Open)
                    .ok_or(Error::Row)?;
                row.player = Row {
                    kind: RowKind::Human,
                    token,
                    ready: false,
                    name,
                };
                row.peer = Some(peer);
                Ok(())
            }
            Request::Character { direction } => {
                let row = next.local_row(peer).ok_or(Error::Peer)?;
                let token = next.unused(next.rows[row].player.token, direction)?;
                next.rows[row].player.token = token;
                Ok(())
            }
            Request::Name { name } => {
                let row = next.local_row(peer).ok_or(Error::Peer)?;
                next.rows[row].player.name = if name.is_empty() {
                    name
                } else {
                    next.unique_name(name, Some(row))
                };
                Ok(())
            }
            Request::ToggleReady => {
                let row = next.local_row(peer).ok_or(Error::Peer)?;
                next.rows[row].player.ready = !next.rows[row].player.ready;
                Ok(())
            }
            Request::Edit { token, ready } => {
                let row = next.local_row(peer).ok_or(Error::Peer)?;
                next.rows[row].player.token = token;
                next.rows[row].player.ready = ready;
                Ok(())
            }
        })
    }
    pub fn remove(&mut self, peer: u8) -> Result<()> {
        if peer == 0 {
            return Err(Error::Peer);
        }
        let Some(row) = self.local_row(peer) else {
            return Ok(());
        };
        self.change(|next| {
            next.rows[row].peer = None;
            next.rows[row].player = Row {
                kind: RowKind::Open,
                token: -1,
                ready: false,
                name: vec![],
            };
            Ok(())
        })
    }
    /// Only the authority applies these actions. Switching a remote human's
    /// kind removes that peer and replaces the row with a computer (0x4a1b40).
    pub fn action(&mut self, action: Action, token_names: &[Vec<u8>; 10]) -> Result<()> {
        if action == Action::Start {
            return Err(Error::Phase);
        }
        self.change(|next| {
            match action {
                Action::Character { row, direction } => {
                    let slot = next.rows.get(row).ok_or(Error::Row)?;
                    if slot.peer != Some(0) && slot.player.kind != RowKind::Ai {
                        return Err(Error::Peer);
                    }
                    let token = next.unused(slot.player.token, direction)?;
                    next.rows[row].player.token = token;
                    if next.rows[row].player.kind == RowKind::Ai {
                        next.rows[row].player.name = token_names[token as usize].clone();
                    }
                }
                // 49f412 restores the authority's ready word after the toggle.
                Action::Ready => next.rows[0].player.ready = true,
                Action::Kind(row) => {
                    let slot = next.rows.get(row).ok_or(Error::Row)?;
                    if slot.peer == Some(0) {
                        return Err(Error::Peer);
                    }
                    let kind = match slot.player.kind {
                        RowKind::Open | RowKind::Human => RowKind::Ai,
                        RowKind::Ai => RowKind::Closed,
                        RowKind::Closed => RowKind::Open,
                    };
                    // The original clears the old character before finding the
                    // first free one, so the removed human's token is available.
                    next.rows[row].peer = None;
                    next.rows[row].player.token = -1;
                    let token = if kind == RowKind::Ai {
                        next.unused(-1, 1)?
                    } else {
                        -1
                    };
                    next.rows[row].player = Row {
                        kind,
                        token,
                        ready: kind == RowKind::Ai,
                        name: if token >= 0 {
                            token_names[token as usize].clone()
                        } else {
                            vec![]
                        },
                    };
                }
                Action::Difficulty(row) => {
                    let slot = next.rows.get_mut(row).ok_or(Error::Row)?;
                    if slot.player.kind != RowKind::Ai {
                        return Err(Error::Peer);
                    }
                    slot.difficulty = (slot.difficulty + 1) % 3;
                }
                Action::Start => unreachable!(),
            }
            Ok(())
        })
    }
    pub fn client_edit(&self, peer: u8, action: Action) -> Result<Request> {
        let row = self.local_row(peer).ok_or(Error::Peer)?;
        Ok(match action {
            Action::Character {
                row: target,
                direction,
            } if row == target && matches!(direction, -1 | 1) => Request::Character { direction },
            Action::Ready => Request::ToggleReady,
            _ => return Err(Error::Peer),
        })
    }
}
impl Request {
    pub(super) fn validate(&self) -> Result<()> {
        match self {
            Self::Join { name, token, .. } if text(name, 31) && (0..10).contains(token) => Ok(()),
            Self::Name { name } if valid_name(name) => Ok(()),
            Self::Edit { token, .. } if (0..10).contains(token) => Ok(()),
            Self::Character { direction: -1 | 1 } | Self::ToggleReady => Ok(()),
            _ => Err(Error::Row),
        }
    }
}
#[cfg(test)]
mod tests;

//! Named model-reference products extracted from the player's registration code.
//! No model names, source payloads or short fingerprints are embedded here.

use super::{raw_pe::RawPe, schema::UserVa};
use std::collections::BTreeSet;

mod ambient;
pub(crate) use ambient::extract as ambient_defaults;
mod roofs;
mod scaffolds;
pub(super) use roofs::extract as extract_roofs;
mod auction;
mod startup;
mod static_models;
pub(super) use scaffolds::extract as extract_scaffolds;
pub(super) use startup::extract as extract_startup;
pub(super) use static_models::extract as extract_static;

const EXECUTE: u32 = 0x2000_0000;
const WRITE: u32 = 0x8000_0000;

/// N4: body variants in row/LOD order, followed by eight appearance-group bags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeopleModelReferences {
    pub bodies: [[String; 2]; 32],
    pub bags: [String; 8],
}
impl PeopleModelReferences {
    pub const NAME: &str = "residents.people_model_references";
    pub fn extract(raw: &RawPe<'_>) -> Result<Self, String> {
        let records = select(raw, Family::People)?;
        Ok(Self {
            bodies: std::array::from_fn(|row| {
                std::array::from_fn(|lod| records[row * 2 + lod].path.clone())
            }),
            bags: std::array::from_fn(|row| records[64 + row].path.clone()),
        })
    }
}

/// N8: one normal/LOD pair per road-vehicle slot; native handles stay private.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoadModelReferences {
    pub vehicles: [[String; 2]; 87],
    pub texture_registration: [String; 126],
}
impl RoadModelReferences {
    pub const NAME: &str = "transport.road_model_references";
    pub fn extract(raw: &RawPe<'_>) -> Result<Self, String> {
        let records = select(raw, Family::Road)?;
        let textures = select(raw, Family::RoadTextures)?;
        if !textures.iter().all(|t| {
            records.iter().any(|r| {
                r.handle == t.handle && r.flag == t.flag && r.path == t.path && r.target == t.target
            })
        }) {
            return Err(format!(
                "{}: texture registration disagrees with model roles",
                Self::NAME
            ));
        }
        Ok(Self {
            texture_registration: std::array::from_fn(|i| textures[i].path.clone()),
            vehicles: std::array::from_fn(|row| {
                let group = row / 29 * 58;
                std::array::from_fn(|lod| records[group + row % 29 + lod * 29].path.clone())
            }),
        })
    }
}

/// N8: transport call order followed by the eleven harbour-crane referents.
/// Slot identities are engine roles; source pointers never escape extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportModelReferences {
    pub vehicles: [String; 34],
    pub crane: [String; 11],
    pub ambient: [String; 19],
}
impl TransportModelReferences {
    pub const NAME: &str = "transport.vehicle_model_references";
    pub fn extract(raw: &RawPe<'_>) -> Result<Self, String> {
        let vehicles = select(raw, Family::Transport)?;
        let actors = select(raw, Family::Actors)?;
        if vehicles[0].target != actors[0].target {
            return Err(format!("{}: inconsistent model loader", Self::NAME));
        }
        Ok(Self {
            vehicles: std::array::from_fn(|row| vehicles[row].path.clone()),
            crane: std::array::from_fn(|row| actors[row + 5].path.clone()),
            ambient: std::array::from_fn(|row| actors[row].path.clone()),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum Family {
    People,
    Road,
    RoadTextures,
    Transport,
    Actors,
    Roofs,
    Players,
}
impl Family {
    fn name(self) -> &'static str {
        match self {
            Self::People => PeopleModelReferences::NAME,
            Self::Road | Self::RoadTextures => RoadModelReferences::NAME,
            Self::Transport | Self::Actors => TransportModelReferences::NAME,
            Self::Roofs => "render.roof_models",
            Self::Players => "render.auction_models",
        }
    }
    fn count(self) -> usize {
        match self {
            Self::People => 72,
            Self::Road => 174,
            Self::RoadTextures => 126,
            Self::Transport => 34,
            Self::Actors => 19,
            Self::Roofs => 20,
            Self::Players => 30,
        }
    }
    // Checked routine locations for 1.0, 1.2, 1.3 and 1.4; never a section delta.
    fn locations(self) -> [u32; 4] {
        match self {
            Self::People => [0x4b8d20, 0x4ba590, 0x4bcf50, 0x4be0f0],
            Self::Road => [0x4b9820, 0x4bb090, 0x4bda50, 0x4bebf0],
            Self::RoadTextures => [0x4ba440, 0x4bbcb0, 0x4be670, 0x4bf810],
            Self::Transport => [0x4b9590, 0x4bae00, 0x4bd7c0, 0x4be960],
            Self::Actors => [0x4b8680, 0x4b9ef0, 0x4bc8b0, 0x4bda50],
            // 004bde10: twenty roof handles at a sixteen-byte stride.
            Self::Roofs => [0x4b8a40, 0x4ba2b0, 0x4bcc70, 0x4bde10],
            Self::Players => [0x4b7f30, 0x4b97a0, 0x4bc160, 0x4bd300],
        }
    }
}

pub(super) struct Record {
    flag: u32,
    pub(super) handle: u32,
    path: String,
    target: u32,
}
struct Transfer {
    flag: u32,
    handle: u32,
    source: u32,
    target: u32,
}
struct Routine {
    records: Vec<Record>,
    transfers: Vec<Transfer>,
}

pub(super) fn select(raw: &RawPe<'_>, family: Family) -> Result<Vec<Record>, String> {
    // A reviewed whole-file identity makes the recorded routine an exact
    // fast path. Every other copy must prove a unique structural candidate.
    let hash = source_sha256(raw);
    for (build, digest) in KNOWN_BUILDS.iter().enumerate() {
        if hash == *digest {
            if let Some(routine) = routine(raw, family.locations()[build])
                && matches_family(&routine, family)
            {
                return Ok(routine.records);
            }
            // Even damaged/outdated metadata does not prohibit discovery.
            break;
        }
    }
    discover(raw, family)
}

fn discover(raw: &RawPe<'_>, family: Family) -> Result<Vec<Record>, String> {
    let mut candidates = BTreeSet::new();
    let mut result = None;
    // Known locations avoid rediscovering candidate boundaries. Still scan for
    // competing candidates: even an unknown copy at a known VA can be ambiguous.
    for va in family.locations() {
        candidates.insert(va);
    }
    let mut total = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        total = total
            .checked_add(section.raw.len)
            .ok_or("model code size overflow")?;
        if total > 32 * 1024 * 1024 {
            return Err("model code exceeds discovery limit".into());
        }
        let bytes = raw.file_at(section.raw)?;
        for (offset, bytes) in bytes.windows(39).enumerate() {
            if header(bytes).is_some() {
                candidates.insert(raw.base().0 + section.rva + offset as u32);
            }
        }
    }
    for va in candidates {
        let Some(routine) = routine(raw, va) else {
            continue;
        };
        if !matches_family(&routine, family) {
            continue;
        }
        if result.is_some() {
            return Err(format!("{}: ambiguous registration family", family.name()));
        }
        result = Some(routine.records);
    }
    result.ok_or_else(|| format!("{}: registration family unavailable", family.name()))
}

fn matches_family(routine: &Routine, family: Family) -> bool {
    let r = &routine.records;
    if r.len() != family.count() || r.iter().any(|v| v.target != r[0].target) {
        return false;
    }
    match family {
        Family::People => {
            let base = r[0].handle;
            let bags = r[64].handle;
            if !(0..64).all(|i| {
                r[i].flag == (i % 2) as u32
                    && Some(r[i].handle) == base.checked_add((i / 2) as u32 * 16)
            }) || !(0..8).all(|i| {
                r[64 + i].flag == 0 && Some(r[64 + i].handle) == bags.checked_add(i as u32 * 16)
            }) || r[64].path != r[68].path
                || routine.transfers.len() != 48
            {
                return false;
            }
            let mut seen = BTreeSet::new();
            routine.transfers.iter().all(|t| {
                let Some(delta) = t.handle.checked_sub(base) else {
                    return false;
                };
                let row = delta / 16;
                delta % 16 == 0
                    && row < 32
                    && row % 4 != 0
                    && t.flag <= 1
                    && Some(t.source) == base.checked_add((row & !3) * 16)
                    && t.target != r[0].target
                    && t.target == routine.transfers[0].target
                    && seen.insert((row, t.flag))
            })
        }
        Family::Road => {
            routine.transfers.is_empty()
                && (0..174).all(|i| {
                    let slot = i / 58 * 29 + i % 29;
                    r[i].flag == ((i % 58) / 29) as u32
                        && Some(r[i].handle) == r[0].handle.checked_add(slot as u32 * 16)
                })
        }
        Family::RoadTextures => {
            routine.transfers.is_empty()
                && r.iter()
                    .enumerate()
                    .all(|(i, v)| v.flag == ((i % 42) / 21) as u32)
                && r.iter()
                    .map(|v| (v.handle, v.flag))
                    .collect::<BTreeSet<_>>()
                    .len()
                    == 126
        }
        Family::Transport => {
            routine.transfers.is_empty()
                && r.iter().all(|v| v.flag == 0)
                && (0..3).all(|i| Some(r[i].handle) == r[0].handle.checked_add(i as u32 * 16))
                && (0..8).all(|i| Some(r[12 + i].handle) == r[12].handle.checked_add(i as u32 * 16))
        }
        Family::Actors => {
            routine.transfers.is_empty()
                && r.iter()
                    .enumerate()
                    .all(|(i, v)| v.flag == u32::from(i == 17))
                && r[16].handle == r[17].handle
                && (0..3).all(|i| Some(r[8 + i].handle) == r[8].handle.checked_add(i as u32 * 16))
        }
        Family::Players => {
            routine.transfers.is_empty()
                && r.iter().all(|v| v.flag == 0)
                && (0..3).all(|group| {
                    (0..10).all(|row| {
                        r[group * 10].handle.checked_add(row as u32 * 16)
                            == Some(r[group * 10 + row].handle)
                    })
                })
                && r.iter().map(|v| v.handle).collect::<BTreeSet<_>>().len() == 30
        }
        Family::Roofs => {
            routine.transfers.is_empty()
                && r.iter().all(|v| v.flag == 0)
                && r.iter()
                    .enumerate()
                    .all(|(i, v)| Some(v.handle) == r[0].handle.checked_add(i as u32 * 16))
                && r.iter().map(|v| &v.path).collect::<BTreeSet<_>>().len() == r.len()
        }
    }
}

fn header(b: &[u8]) -> Option<usize> {
    // MOV ECX,[global]; PUSH group-name; CALL begin; MOV ECX,[same global];
    // six PUSH-byte arguments; CALL flags. Values belong to the user's file.
    if b.get(..2)? != [0x8b, 0x0d]
        || *b.get(6)? != 0x68
        || *b.get(11)? != 0xe8
        || b.get(16..18)? != [0x8b, 0x0d]
        || b.get(2..6)? != b.get(18..22)?
        || !(0..6).all(|i| b.get(22 + i * 2) == Some(&0x6a))
        || *b.get(34)? != 0xe8
    {
        return None;
    }
    Some(39)
}

fn routine(raw: &RawPe<'_>, start: u32) -> Option<Routine> {
    let section = raw.sections().iter().find(|s| {
        s.characteristics & EXECUTE != 0
            && u64::from(start) >= u64::from(raw.base().0) + u64::from(s.rva)
            && u64::from(start) < u64::from(raw.base().0) + u64::from(s.rva) + s.raw.len as u64
    })?;
    let available =
        (raw.base().0 as u64 + section.rva as u64 + section.raw.len as u64 - start as u64) as usize;
    let b = raw.at(UserVa(start), available.min(16_384)).ok()?;
    let mut at = header(b)?;
    let mut arguments = Vec::new();
    let mut calls = Vec::new();
    let mut stack_bytes = 0u32;
    while at < b.len() {
        match b[at] {
            0x6a => {
                arguments.push(i32::from(*b.get(at + 1)? as i8) as u32);
                at += 2;
                stack_bytes += 4;
            }
            0x68 => {
                arguments.push(word(b, at + 1)?);
                at += 5;
                stack_bytes += 4;
            }
            0xe8 => {
                if arguments.len() != 3 {
                    return None;
                }
                let target = start
                    .checked_add(at as u32)?
                    .checked_add(5)?
                    .wrapping_add(word(b, at + 1)?);
                if !is_section(raw, target, 1, EXECUTE) {
                    return None;
                }
                calls.push((arguments[0], arguments[1], arguments[2], target));
                arguments.clear();
                at += 5;
            }
            0xa1 => {
                if !is_section(raw, word(b, at + 1)?, 4, WRITE) {
                    return None;
                }
                at += 5;
            }
            0x8b => {
                if *b.get(at + 1)? & 0xc7 != 5 || !is_section(raw, word(b, at + 2)?, 4, WRITE) {
                    return None;
                }
                at += 6;
            }
            0xc7 => {
                // MOV [register+disp32],imm32; renderer mode assignment.
                if *b.get(at + 1)? & 0xf8 != 0x80 || b.get(at..at + 10)?.len() != 10 {
                    return None;
                }
                at += 10;
            }
            0x83 => {
                if *b.get(at + 1)? != 0xc4 || !arguments.is_empty() {
                    return None;
                }
                let amount = u32::from(*b.get(at + 2)?);
                stack_bytes = stack_bytes.checked_sub(amount)?;
                at += 3;
            }
            0xc3 => {
                if !arguments.is_empty() || stack_bytes != 0 || calls.len() > 256 {
                    return None;
                }
                let mut records = Vec::new();
                let mut transfers = Vec::new();
                for (flag, handle, source, target) in calls {
                    if flag > 1 || !is_section(raw, handle, 16, WRITE) {
                        return None;
                    }
                    if let Some(path) = resource_name(raw, source) {
                        records.push(Record {
                            flag,
                            handle,
                            path,
                            target,
                        });
                    } else if is_section(raw, source, 16, WRITE) {
                        transfers.push(Transfer {
                            flag,
                            handle,
                            source,
                            target,
                        });
                    } else {
                        return None;
                    }
                }
                return Some(Routine { records, transfers });
            }
            _ => return None,
        }
        if arguments.len() > 3 || calls.len() > 256 {
            return None;
        }
    }
    None
}

fn is_section(raw: &RawPe<'_>, address: u32, len: u32, flag: u32) -> bool {
    raw.sections().iter().any(|s| {
        s.characteristics & flag != 0
            && address
                .checked_sub(raw.base().0)
                .and_then(|v| v.checked_sub(s.rva))
                .is_some_and(|delta| u64::from(delta) + u64::from(len) <= s.mapped_len())
    })
}
fn resource_name(raw: &RawPe<'_>, address: u32) -> Option<String> {
    let mut bytes = Vec::new();
    for i in 0..256u32 {
        let byte = *raw.at(UserVa(address.checked_add(i)?), 1).ok()?.first()?;
        if byte == 0 {
            if bytes.contains(&b'\\') && bytes.contains(&b'.') && !bytes.is_empty() {
                return String::from_utf8(bytes).ok();
            }
            return None;
        }
        if !(32..127).contains(&byte) {
            return None;
        }
        bytes.push(byte);
    }
    None
}
fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
pub(super) mod tests;

fn source_sha256(raw: &RawPe<'_>) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(raw.file_bytes()).into()
}

// Whole executable identities only (all inputs exceed one MiB).
pub(super) const KNOWN_BUILDS: [[u8; 32]; 4] = [
    digest("3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95"),
    digest("c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d"),
    digest("91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928"),
    digest("1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b"),
];
const fn digest(hex: &str) -> [u8; 32] {
    const fn nibble(b: u8) -> u8 {
        match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            _ => panic!("invalid whole-file identity"),
        }
    }
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = nibble(hex.as_bytes()[i * 2]) * 16 + nibble(hex.as_bytes()[i * 2 + 1]);
        i += 1;
    }
    out
}

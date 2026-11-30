//! Source-bank character-name bindings. No native row is a canonical UI key.
use super::instruction_shape::matches as shape;
use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
    text::NativeTextRow,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub use crate::game_data::players::CharacterNameBindings;
impl CharacterNameBindings {
    pub const NAME: &str = "players.character_names";
    /// Native rows index this supplied bank directly. Original 4e78e0 uses
    /// the first dictionary match plus 32; glyph zero is a space.
    pub fn decode(&self, bank: &[&[u8]]) -> Result<[Vec<u8>; 10], String> {
        let dictionary = bank
            .first()
            .ok_or_else(|| format!("{}: language dictionary missing", Self::NAME))?;
        let mut names = std::array::from_fn(|_| Vec::new());
        for (row, name) in self.rows.iter().zip(&mut names) {
            let glyphs = bank.get(row.0 as usize).ok_or_else(|| {
                format!("{}: source row outside supplied language bank", Self::NAME)
            })?;
            *name = glyphs
                .iter()
                .map(|glyph| {
                    dictionary
                        .iter()
                        .position(|candidate| candidate == glyph)
                        .map(|index| (index as u8).wrapping_add(32))
                        .ok_or_else(|| format!("{}: unmapped language glyph", Self::NAME))
                })
                .collect::<Result<_, _>>()?;
        }
        Ok(names)
    }
    pub fn extract(raw: &RawPe<'_>) -> Result<Self, String> {
        decode(table(raw)?).ok_or_else(|| format!("{}: malformed descriptor table", Self::NAME))
    }
}
/// The ten 40-byte character descriptors, whose name rows identify them.
pub(crate) fn table<'a>(raw: &'a RawPe<'_>) -> Result<&'a [u8], String> {
    let digest = format!("{:x}", Sha256::digest(raw.file_bytes()));
    if let Some((_, offset)) = KNOWN.iter().find(|(hash, _)| *hash == digest)
        && let Ok(bytes) = raw.file_at(SourceSpan {
            offset: FileOffset(*offset),
            len: 400,
        })
        && decode(bytes).is_some()
    {
        return Ok(bytes);
    }
    discover(raw)
}
impl crate::pe::PeImage<'_> {
    pub fn character_name_bindings(&self) -> Result<&CharacterNameBindings, String> {
        self.game_data()?
            .get(crate::game_data::players::CHARACTER_NAMES)
            .map_err(|error| error.to_string())
    }
}

// Reviewed whole-file identities and source offsets only. The source-bank row
// values are read from that copy, including when older banks insert fewer rows.
const KNOWN: [(&str, usize); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        0x131b80,
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        0x132a10,
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        0x13fa40,
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        0x141ae8,
    ),
];

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn decode(bytes: &[u8]) -> Option<CharacterNameBindings> {
    if bytes.len() != 400 {
        return None;
    }
    let rows = std::array::from_fn(|i| NativeTextRow(word(&bytes[i * 40..])));
    // Ten distinct text references and opaque character colours in 40-byte
    // descriptors. No original row ID or colour identifies this family.
    if rows.iter().any(|row| row.0 == 0)
        || rows.iter().map(|row| row.0).collect::<BTreeSet<_>>().len() != 10
        || bytes.as_chunks::<40>().0.iter().any(|row| row[11] != 0xff)
    {
        return None;
    }
    Some(CharacterNameBindings { rows })
}

fn discover<'a>(raw: &'a RawPe<'_>) -> Result<&'a [u8], String> {
    let name = CharacterNameBindings::NAME;
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len))
        .is_none_or(|len| len > 64 * 1024 * 1024)
    {
        return Err(format!("{name}: discovery size bound exceeded"));
    }
    let mut candidates = BTreeSet::new();
    // 4a6868: compute descriptor index * 5, then load its name row with
    // scale 8 and an absolute table base. Decode the operand, never its value.
    // The result is pushed as the language encoder's argument. Repeated uses
    // of the same table are one candidate; different tables are ambiguous.
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let code = raw.file_at(section.raw)?;
        for c in code.windows(11) {
            if !shape(c, 0, 0x8d, 0xff, Some((0xc7, 0x04)), 3)
                || c[2] & 7 == 5
                || c[2] >> 3 & 7 == 4
                || c[2] & 7 != c[2] >> 3 & 7
                || !shape(c, 3, 0x8b, 0xff, Some((0xc7, 0x04)), 7)
                || c[5] & 7 != 5
                || c[5] >> 3 & 7 == 4
                || c[1] >> 3 & 7 != c[5] >> 3 & 7
                || (1 + (1u32 << (c[2] >> 6))) * (1u32 << (c[5] >> 6)) != 40
                || !shape(c, 10, 0x50, 0xf8, None, 1)
                || c[4] >> 3 & 7 != c[10] & 7
            {
                continue;
            }
            let address = UserVa(word(&c[6..]));
            if let Ok(bytes) = raw.at(address, 400)
                && decode(bytes).is_some()
            {
                candidates.insert(address.0);
                if candidates.len() > 1 {
                    return Err(format!("{name}: ambiguous descriptor tables"));
                }
            }
        }
    }
    let address = candidates
        .first()
        .ok_or_else(|| format!("{name}: missing or malformed descriptor table"))?;
    Ok(raw.at(UserVa(*address), 400)?)
}

#[cfg(test)]
mod tests;

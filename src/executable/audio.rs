//! Bounded native pointer-table decoding; no pointers escape into the product.
use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use crate::game_data::{Absence, audio::AuctionVoices};
use sha2::{Digest, Sha256};

const KNOWN: [(&str, usize); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        0x12c328,
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        0x12d1c0,
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        0x13a1f0,
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        0x13c298,
    ),
];
fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn name(raw: &RawPe<'_>, pointer: u32) -> Option<String> {
    // Read through the first terminator, never a fixed 64-byte overread.
    let mut bytes = Vec::new();
    for i in 0..64 {
        let b = *raw.at(UserVa(pointer.checked_add(i)?), 1).ok()?.first()?;
        if b == 0 {
            let name = String::from_utf8(bytes).ok()?;
            return (name.to_ascii_lowercase().ends_with(".wav") && name.contains('_'))
                .then_some(name);
        }
        if !b.is_ascii_alphanumeric() && !matches!(b, b'_' | b'.') {
            return None;
        }
        bytes.push(b);
    }
    None
}
fn decode(raw: &RawPe<'_>, source: SourceSpan) -> Option<AuctionVoices> {
    if !raw.contains_source(source) {
        return None;
    }
    let bytes = raw.file_at(source).ok()?;
    let mut rows = Vec::with_capacity(10);
    let mut suffixes: Option<[String; 3]> = None;
    let mut stems = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for row in bytes.as_chunks::<12>().0 {
        let mut decoded = Vec::with_capacity(3);
        let mut row_stem = None;
        let mut row_suffixes = Vec::new();
        for pointer in row.as_chunks::<4>().0 {
            let name = name(raw, word(pointer))?;
            let (stem, suffix) = name.rsplit_once('_')?;
            if stem.is_empty() || row_stem.as_deref().is_some_and(|s| s != stem) {
                return None;
            }
            row_stem = Some(stem.to_owned());
            row_suffixes.push(suffix.to_owned());
            if !names.insert(name.clone()) {
                return None;
            }
            decoded.push(name);
        }
        let row_suffixes: [String; 3] = row_suffixes.try_into().ok()?;
        if suffixes.as_ref().is_some_and(|s| s != &row_suffixes) {
            return None;
        }
        suffixes = Some(row_suffixes);
        if !stems.insert(row_stem?) {
            return None;
        }
        rows.push(decoded.try_into().ok()?);
    }
    Some(AuctionVoices {
        rows: rows.try_into().ok()?,
    })
}
// Each column is independently referenced by a scaled native load. Match one
// MOV instruction's addressing form; destination/index/scale/displacement are
// decoded operands, never reference bytes. The displacement must refer to this
// candidate's own column, including on images with unrelated section layouts.
fn referenced_columns(raw: &RawPe<'_>, offset: usize) -> bool {
    let Some(section) = raw
        .sections()
        .iter()
        .find(|s| offset >= s.raw.offset.0 && offset - s.raw.offset.0 < s.raw.len)
    else {
        return false;
    };
    let native =
        u64::from(raw.base().0) + u64::from(section.rva) + (offset - section.raw.offset.0) as u64;
    let mut columns = [false; 3];
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let Ok(code) = raw.file_at(section.raw) else {
            return false;
        };
        for instruction in code.windows(7) {
            // MOV r32, [index * scale + disp32], no base register.
            if instruction[0] != 0x8b
                || instruction[1] & 0xc7 != 0x04
                || instruction[2] & 0x07 != 0x05
            {
                continue;
            }
            let displacement = u64::from(word(&instruction[3..7]));
            if let Some(delta) = displacement.checked_sub(native)
                && delta < 12
                && delta.is_multiple_of(4)
            {
                columns[(delta / 4) as usize] = true;
            }
        }
    }
    columns.into_iter().all(|found| found)
}
pub(crate) fn auction_voices(
    raw: &RawPe<'_>,
    fast: bool,
) -> Result<(AuctionVoices, usize), Absence> {
    if fast {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        if let Some((_, offset)) = KNOWN.iter().find(|(id, _)| *id == hash) {
            let source = SourceSpan {
                offset: FileOffset(*offset),
                len: 120,
            };
            if let Some(voices) = decode(raw, source)
                && referenced_columns(raw, *offset)
            {
                return Ok((voices, *offset));
            }
        }
    }
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len))
        .is_none_or(|len| len > 64 * 1024 * 1024)
    {
        return Err(Absence::Malformed);
    }
    let mut found = None;
    for section in raw.sections() {
        let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for delta in (0..bytes.len().saturating_sub(119)).step_by(4) {
            let pointer = word(&bytes[delta..delta + 4]);
            if !raw.contains_virtual(UserVa(pointer), 1) {
                continue;
            }
            let source = SourceSpan {
                offset: FileOffset(section.raw.offset.0 + delta),
                len: 120,
            };
            if let Some(voices) = decode(raw, source)
                && referenced_columns(raw, source.offset.0)
            {
                if found.is_some() {
                    return Err(Absence::Ambiguous);
                }
                found = Some((voices, source.offset.0));
            }
        }
    }
    found.ok_or(Absence::Missing)
}
#[cfg(test)]
mod tests;

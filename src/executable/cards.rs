//! Source-only discovery of the 41b910 card table. No reference payloads.
use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan},
};
use crate::game_data::{
    Absence,
    cards::{CardAmounts, CardRecord, CardRecords},
};
use sha2::{Digest, Sha256};

// Whole-file identities and independent source positions, never region hashes.
const KNOWN: [(&str, usize); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        0x124228,
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        0x125208,
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        0x132208,
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        0x134208,
    ),
];
const LENGTH: usize = 83 * 20;
fn decode(bytes: &[u8]) -> Option<CardRecords> {
    if bytes.len() != LENGTH {
        return None;
    }
    let mut kinds = [false; 4];
    for bytes in bytes.chunks_exact(20) {
        let row = CardRecord::decode(bytes.try_into().ok()?);
        let kind = row.kind() as usize;
        if kind >= kinds.len()
            || (row.body().0 >= 65536 && row.body().0 != u32::MAX)
            || row.encoded_flags_invalid()
            || (kind == 2 && (!(0..=8).contains(&row.operand()) || row.effect() != 6))
            || (kind != 3 && row.effect() > 23)
        {
            return None;
        }
        kinds[kind] = true;
    }
    if !kinds.into_iter().all(|present| present) {
        return None;
    }
    let rows = bytes
        .chunks_exact(20)
        .map(|b| b.try_into().ok().map(CardRecord::decode))
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    Some(CardRecords { rows })
}

pub(crate) fn records(raw: &RawPe<'_>, fast: bool) -> Result<(CardRecords, usize), Absence> {
    if fast {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        if let Some((_, offset)) = KNOWN.iter().find(|(id, _)| *id == hash) {
            let source = SourceSpan {
                offset: FileOffset(*offset),
                len: LENGTH,
            };
            if raw.contains_source(source)
                && let Ok(bytes) = raw.file_at(source)
                && let Some(records) = decode(bytes)
            {
                return Ok((records, *offset));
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
        // Native DWORD table alignment; raw file position may have any alignment.
        for delta in (0..bytes.len().saturating_sub(LENGTH - 1)).step_by(4) {
            let candidate = &bytes[delta..delta + LENGTH];
            // Reject most windows before decoding all rows.
            if candidate[0] > 3 || candidate[1..4] != [0; 3] {
                continue;
            }
            if let Some(records) = decode(candidate) {
                if found.is_some() {
                    return Err(Absence::Ambiguous);
                }
                found = Some((records, section.raw.offset.0 + delta));
            }
        }
    }
    found.ok_or(Absence::Missing)
}
pub(crate) fn amounts(raw: &RawPe<'_>, table: usize) -> Result<CardAmounts, Absence> {
    // 41bdf0/41b800 use the scale immediately before the table, separated by
    // one alignment word. Bind it to the discovered table, not a section delta.
    let source = SourceSpan {
        offset: FileOffset(table.checked_sub(8).ok_or(Absence::Malformed)?),
        len: 4,
    };
    if !raw.contains_source(source) {
        return Err(Absence::Malformed);
    }
    let bytes: [u8; 4] = raw
        .file_at(source)
        .map_err(|_| Absence::Malformed)?
        .try_into()
        .map_err(|_| Absence::Malformed)?;
    let scale = f32::from_le_bytes(bytes);
    if !scale.is_finite() {
        return Err(Absence::Malformed);
    }
    Ok(CardAmounts { scale })
}

#[cfg(test)]
mod tests;

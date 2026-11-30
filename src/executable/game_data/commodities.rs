//! Pointer-free commodity rows, located by the complete ordinal table shape.
use crate::{
    executable::{
        raw_pe::RawPe,
        schema::{FileOffset, SourceSpan},
        text::NativeTextRow,
    },
    game_data::{
        Absence,
        scripts::{CommodityDefaults, CommodityDefinition},
    },
};
use sha2::{Digest, Sha256};
const LENGTH: usize = 32 * 28;

fn decode(bytes: &[u8]) -> Option<CommodityDefaults> {
    if bytes.len() != LENGTH {
        return None;
    }
    let mut rows = Vec::with_capacity(32);
    for (index, row) in bytes.as_chunks::<28>().0.iter().enumerate() {
        let word = |at| u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]]);
        if word(0) != index as u32 {
            return None;
        }
        let value = f32::from_bits(word(20));
        let markup = f32::from_bits(word(24));
        if !value.is_finite() || !markup.is_finite() {
            return None;
        }
        rows.push(CommodityDefinition {
            ordinal: word(0),
            label: NativeTextRow(word(4)),
            short_label: NativeTextRow(word(8)),
            metadata: word(12),
            activity: row[16..20].try_into().ok()?,
            value,
            markup,
        });
    }
    Some(CommodityDefaults {
        rows: rows.try_into().ok()?,
    })
}

fn candidate(raw: &RawPe<'_>, offset: usize) -> Option<CommodityDefaults> {
    let source = SourceSpan {
        offset: FileOffset(offset),
        len: LENGTH,
    };
    let section = raw.sections().iter().find(|s| {
        s.characteristics & 0x2000_0000 == 0
            && offset >= s.raw.offset.0
            && offset
                .checked_add(LENGTH)
                .is_some_and(|end| end <= s.raw.offset.0 + s.raw.len)
    })?;
    let address =
        u64::from(raw.base().0) + u64::from(section.rva) + (offset - section.raw.offset.0) as u64;
    if raw.relocations().iter().any(|r| {
        u64::from(r.address.0) < address + LENGTH as u64 && address < u64::from(r.address.0) + 4
    }) {
        return None;
    }
    decode(raw.file_at(source).ok()?)
}

pub(super) fn extract(raw: &RawPe<'_>) -> Result<CommodityDefaults, Absence> {
    // Whole-file identities select offsets only. Validate shape on the fast path.
    let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
    let offset = match hash.as_str() {
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95" => Some(0x12bf28),
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d" => Some(0x12cdc0),
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928" => Some(0x139df0),
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b" => Some(0x13be98),
        _ => None,
    };
    if let Some(value) = offset.and_then(|offset| candidate(raw, offset)) {
        return Ok(value);
    }
    discover(raw)
}

fn discover(raw: &RawPe<'_>) -> Result<CommodityDefaults, Absence> {
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len))
        .is_none_or(|size| size > 64 * 1024 * 1024)
    {
        return Err(Absence::Malformed);
    }
    let mut found = None;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 == 0)
    {
        let start = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or(Absence::Malformed)?;
        let alignment = (4 - start % 4) as usize % 4;
        if section.raw.len < LENGTH + alignment {
            continue;
        }
        for delta in (alignment..=section.raw.len - LENGTH).step_by(4) {
            let offset = section.raw.offset.0 + delta;
            // Most windows are rejected by the first two ordinal fields.
            let bytes = raw
                .file_at(SourceSpan {
                    offset: FileOffset(offset),
                    len: 32,
                })
                .map_err(|_| Absence::Malformed)?;
            if bytes[..4] != 0u32.to_le_bytes() || bytes[28..32] != 1u32.to_le_bytes() {
                continue;
            }
            if let Some(value) = candidate(raw, offset) {
                if found.replace(value).is_some() {
                    return Err(Absence::Ambiguous);
                }
            }
        }
    }
    found.ok_or(Absence::Missing)
}

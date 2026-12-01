//! Read-only presentation extraction. Discovery uses bounded table structure
//! and relationships between code references, never original payload signatures.
use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use crate::game_data::{
    Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, presentation::*,
};
use crate::gameplay_values;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

// Whole-file identities and offsets only. Zero means no verified fast path.
const KNOWN: [(&str, [usize; 2]); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x135de8, 0x12a0d8],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x136cc4, 0x12b0f8],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x143e68, 0x138128],
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x14605c, 0x13a1d0],
    ),
];

struct Source<'a> {
    raw: &'a RawPe<'a>,
    known: Option<[usize; 2]>,
    references: OnceLock<References>,
}
#[derive(Default)]
struct References {
    addresses: BTreeSet<u32>,
    byte_comparisons: BTreeSet<u32>,
}
impl<'a> Source<'a> {
    fn new(raw: &'a RawPe<'a>) -> Self {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        let known = KNOWN
            .iter()
            .find(|(h, _)| *h == hash)
            .map(|(_, offsets)| *offsets);
        Self {
            raw,
            known,
            references: OnceLock::new(),
        }
    }
    fn references(&self) -> &References {
        self.references.get_or_init(|| {
            let mut result = References::default();
            // PE input is bounded before scanning; code operands may be unaligned.
            if self.raw.file_bytes().len() <= 64 * 1024 * 1024 {
                for section in self
                    .raw
                    .sections()
                    .iter()
                    .filter(|s| s.characteristics & 0x2000_0000 != 0)
                {
                    if let Ok(bytes) = self.raw.file_at(section.raw) {
                        // Decode only the addressing shape of byte comparisons.
                        // The material mask is tested byte-by-byte, whereas other
                        // binary arrays may be unrelated signed-byte lookups.
                        for instruction in bytes.windows(7) {
                            if let Some(address) = byte_comparison_reference(instruction) {
                                result.byte_comparisons.insert(address);
                            }
                        }
                        for operand in bytes.windows(4) {
                            let address = word(operand);
                            if self.raw.file_offset(UserVa(address), 1).is_ok() {
                                result.addresses.insert(address);
                            }
                        }
                    }
                }
            }
            result
        })
    }

    fn locate<T>(
        &self,
        family: usize,
        len: usize,
        refs: &[u32],
        decode: impl Fn(&[u8]) -> Option<T>,
    ) -> Result<(T, usize), Absence> {
        if let Some(offset) = self.known.map(|o| o[family]).filter(|o| *o != 0) {
            let span = SourceSpan {
                offset: FileOffset(offset),
                len,
            };
            if self.raw.contains_source(span)
                && let Ok(bytes) = self.raw.file_at(span)
                && let Some(value) = decode(bytes)
            {
                return Ok((value, offset));
            }
        }
        let references = self.references();
        let mut found = None;
        for &address in &references.addresses {
            if family == 0 && !references.byte_comparisons.contains(&address) {
                continue;
            }
            if !refs.iter().all(|delta| {
                address
                    .checked_add(*delta)
                    .is_some_and(|a| references.addresses.contains(&a))
            }) {
                continue;
            }
            let Ok(offset) = self.raw.file_offset(UserVa(address), len) else {
                continue;
            };
            // Tables must be initialized data, not a coincidental code window.
            if !self.raw.sections().iter().any(|s| {
                s.characteristics & 0x2000_0000 == 0
                    && offset.0 >= s.raw.offset.0
                    && offset.0 + len <= s.raw.offset.0 + s.raw.len
            }) {
                continue;
            }
            let Ok(bytes) = self.raw.at(UserVa(address), len) else {
                continue;
            };
            if let Some(value) = decode(bytes) {
                if found.is_some() {
                    return Err(Absence::Ambiguous);
                }
                found = Some((value, offset.0));
            }
        }
        found.ok_or(Absence::Missing)
    }
}
/// CMP r/m8,r8 or CMP r8,r/m8. Register fields, SIB operands and complete
/// displacements are wildcarded; only the addressing form controls decoding.
fn byte_comparison_reference(bytes: &[u8]) -> Option<u32> {
    use super::instruction_shape::matches;
    let displacement = if matches(bytes, 0, 0x38, 0xfd, Some((0xc7, 0x84)), 7) {
        3 // ModRM selects a SIB byte; its complete operand is wildcarded.
    } else if (matches(bytes, 0, 0x38, 0xfd, Some((0xc0, 0x80)), 6) && bytes[1] & 7 != 4)
        || matches(bytes, 0, 0x38, 0xfd, Some((0xc7, 0x05)), 6)
    {
        2
    } else {
        return None;
    };
    Some(word(bytes.get(displacement..displacement + 4)?))
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn decode_materials(bytes: &[u8]) -> Option<Materials> {
    // 488050's 45 groups each register sixteen textures; retained consumer
    // validation requires 480 registered facade textures.
    if bytes.iter().any(|v| *v > 1) || bytes.iter().filter(|v| **v != 0).count() * 16 != 480 {
        return None;
    }
    Some(Materials {
        available: std::array::from_fn(|i| bytes[i] != 0),
    })
}
fn decode_appearance(bytes: &[u8]) -> Option<AppearanceMaterials> {
    let table = |at| std::array::from_fn(|i| word(&bytes[at + i * 4..]));
    // Indices must be bounded archive collection rows, never native handles.
    if bytes.as_chunks::<4>().0.iter().any(|v| word(v) >= 65536) {
        return None;
    }
    if bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| word(v))
        .collect::<BTreeSet<_>>()
        .len()
        <= 11
    {
        return None;
    }
    Some(AppearanceMaterials {
        sign_back: table(0),
        awning_trim: table(44),
        sign_front: table(88),
        banner_back: table(132),
    })
}
fn insert<T: GameItem>(
    builder: &mut StoreBuilder,
    key: ItemKey<T>,
    feature: &'static str,
    value: Result<T, Absence>,
) -> Result<(), String> {
    builder.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(feature)],
        vec![],
    )?;
    match value {
        Ok(v) => builder.insert(key, v, false),
        Err(e) => builder.unavailable(key, e),
    }
}
pub(super) fn extract(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let source = Source::new(raw);
    use gameplay_values::render as values;
    insert(
        builder,
        PULSE_LIGHTS,
        "Pulse lights",
        Ok(values::PULSE_LIGHTS),
    )?;
    insert(
        builder,
        LIGHT_HALOS,
        "Road light halos",
        Ok(values::LIGHT_HALOS),
    )?;
    insert(builder, TREES, "Trees", Ok(values::TREES))?;
    insert(
        builder,
        FLASHING_LIGHTS,
        "Ambient lights",
        Ok(values::FLASHING_LIGHTS),
    )?;
    insert(
        builder,
        LANDING_LIGHTS,
        "Landing lights",
        Ok(values::LANDING_LIGHTS),
    )?;
    insert(
        builder,
        MATERIALS,
        "Building materials",
        source.locate(0, 45, &[0], decode_materials).map(|(v, _)| v),
    )?;
    insert(builder, STARS, "Stars", Ok(values::STARS))?;
    insert(
        builder,
        APPEARANCE_MATERIALS,
        "Appearance materials",
        source
            .locate(1, 176, &[0, 44, 88, 132], decode_appearance)
            .map(|(v, _)| v),
    )
}

#[cfg(test)]
mod tests;

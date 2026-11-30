//! Read-only presentation extraction. Discovery uses bounded table structure
//! and relationships between code references, never original payload signatures.
use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use crate::game_data::{
    Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, presentation::*,
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

mod flashing;
mod landing;

// Whole-file identities and offsets only. Zero means no verified fast path.
const KNOWN: [(&str, [usize; 4]); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x135398, 0x135de8, 0x13c9c0, 0x12a0d8],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x1362b0, 0x136cc4, 0x13d8a0, 0x12b0f8],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x143400, 0x143e68, 0x14abb0, 0x138128],
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x1455f0, 0x14605c, 0x14cda8, 0x13a1d0],
    ),
];

struct Source<'a> {
    raw: &'a RawPe<'a>,
    known: Option<[usize; 4]>,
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
            if family == 1 && !references.byte_comparisons.contains(&address) {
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
    fn trees(&self) -> Result<(Trees, usize), Absence> {
        // 47e370/4b6370 reference the palette and both variation arrays.
        self.locate(0, 100, &[0, 36, 68], |bytes| {
            let trees = decode_trees(bytes)?;
            // Foliage colors are opaque ARGB; variation angles are radians
            // and scales are positive. These domains reject unrelated tables.
            (trees.colors.iter().all(|c| c >> 24 == u32::from(u8::MAX))
                && trees
                    .angles
                    .iter()
                    .all(|v| v.abs() <= std::f32::consts::TAU && (*v == 0. || v.is_normal()))
                && trees.multipliers.iter().all(|v| *v > 0. && v.is_normal()))
            .then_some(trees)
        })
    }
    fn related(&self, offset: usize, len: usize, fields: &[u32]) -> Result<&[u8], Absence> {
        let span = SourceSpan {
            offset: FileOffset(offset),
            len,
        };
        if !self.raw.contains_source(span) {
            return Err(Absence::Malformed);
        }
        if self.known.is_none() {
            let section = self
                .raw
                .sections()
                .iter()
                .find(|s| offset >= s.raw.offset.0 && offset + len <= s.raw.offset.0 + s.raw.len)
                .ok_or(Absence::Missing)?;
            let address = u64::from(self.raw.base().0)
                + u64::from(section.rva)
                + (offset - section.raw.offset.0) as u64;
            let address = u32::try_from(address).map_err(|_| Absence::Malformed)?;
            if !fields.iter().all(|field| {
                address
                    .checked_add(*field)
                    .is_some_and(|at| self.references().addresses.contains(&at))
            }) {
                return Err(Absence::Missing);
            }
        }
        self.raw.file_at(span).map_err(|_| Absence::Malformed)
    }
    fn lights(&self, trees: &Result<(Trees, usize), Absence>) -> Result<PulseLights, Absence> {
        let offset = trees
            .as_ref()
            .map_err(|e| *e)?
            .1
            .checked_sub(104)
            .ok_or(Absence::Malformed)?;
        // Drawing/scheduling refer to the first level and color, the later
        // colors and the last size. Adjacency alone cannot identify these rows.
        let bytes = self.related(offset, 96, &[8, 16, 2 * 24 + 16, 3 * 24 + 16, 3 * 24 + 20])?;
        decode_lights(bytes).ok_or(Absence::Malformed)
    }
    fn halos(&self, trees: &Result<(Trees, usize), Absence>) -> Result<LightHalos, Absence> {
        let offset = trees
            .as_ref()
            .map_err(|e| *e)?
            .1
            .checked_sub(136)
            .ok_or(Absence::Malformed)?;
        let bytes = self.related(offset, 16, &[0])?;
        Ok(LightHalos {
            thresholds: bytes.try_into().map_err(|_| Absence::Malformed)?,
        })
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
fn float(bytes: &[u8]) -> f32 {
    f32::from_bits(word(bytes))
}
fn decode_trees(bytes: &[u8]) -> Option<Trees> {
    let colors = std::array::from_fn(|i| word(&bytes[i * 4..]));
    let angles = std::array::from_fn(|i| float(&bytes[36 + i * 4..]));
    let multipliers = std::array::from_fn(|i| float(&bytes[68 + i * 4..]));
    if !angles.iter().chain(&multipliers).all(|v| v.is_finite()) {
        return None;
    }
    Some(Trees {
        colors,
        angles,
        multipliers,
    })
}
fn decode_lights(bytes: &[u8]) -> Option<PulseLights> {
    let rows = std::array::from_fn(|i| {
        let r = &bytes[i * 24..];
        PulseRow {
            counter: word(r),
            period: word(&r[4..]),
            level: word(&r[8..]) as i32,
            rising: r[12] != 0,
            color: word(&r[16..]),
            size: word(&r[20..]),
        }
    });
    (!rows
        .iter()
        .any(|r| r.period == 0 || r.level != 0 || r.color >> 24 != 0))
    .then_some(PulseLights { rows })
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
fn decode_stars(bytes: &[u8]) -> Option<Stars> {
    let records: [[f32; 4]; 584] =
        std::array::from_fn(|i| std::array::from_fn(|j| float(&bytes[i * 16 + j * 4..])));
    if !records.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    // Catalogue positions occupy one sphere. Compare rows to each other,
    // allowing rounding; no source radius or brightness is embedded.
    let norm = |r: &[f32; 4]| r[..3].iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    let first = norm(&records[0]);
    if first <= f64::from(f32::MIN_POSITIVE)
        || !records.iter().all(|r| (norm(r) / first - 1.).abs() < 0.001)
    {
        return None;
    }
    Some(Stars { records })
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
    let trees = source.trees();
    insert(builder, PULSE_LIGHTS, "Pulse lights", source.lights(&trees))?;
    let halos = source.halos(&trees);
    insert(builder, LIGHT_HALOS, "Road light halos", halos)?;
    insert(builder, TREES, "Trees", trees.map(|(v, _)| v))?;
    let pass = landing::discover(raw);
    insert(
        builder,
        FLASHING_LIGHTS,
        "Ambient lights",
        pass.as_ref()
            .map_err(|e| *e)
            .and_then(|pass| pass.flashing.clone().ok_or(Absence::Missing)),
    )?;
    insert(
        builder,
        LANDING_LIGHTS,
        "Landing lights",
        pass.map(|pass| pass.landing),
    )?;
    insert(
        builder,
        MATERIALS,
        "Building materials",
        source.locate(1, 45, &[0], decode_materials).map(|(v, _)| v),
    )?;
    insert(
        builder,
        STARS,
        "Stars",
        source
            .locate(2, 584 * 16, &[0, 4, 12], decode_stars)
            .map(|(v, _)| v),
    )?;
    insert(
        builder,
        APPEARANCE_MATERIALS,
        "Appearance materials",
        source
            .locate(3, 176, &[0, 44, 88, 132], decode_appearance)
            .map(|(v, _)| v),
    )
}

#[cfg(test)]
mod tests;

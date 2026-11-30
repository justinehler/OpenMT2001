//! Source-only resident projections. Locations are found by instruction roles
//! and relationships; payload values and short fingerprints are never anchors.
use super::{raw_pe::RawPe, schema::UserVa};
use crate::game_data::{self, Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder};
use game_data::residents::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

mod instructions;
use instructions::{FLOAT_LOAD, FLOAT_MULTIPLY, FLOAT_STORE, INTEGER_LOAD, LEA, WORD_LOAD, memory};

pub(super) fn extract(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let source = Source::new(raw);
    add(
        builder,
        CLASS_WEIGHTS,
        "Resident class weights",
        source.class_weights(),
    )?;
    add(
        builder,
        SPEED_DEFAULTS,
        "Resident movement",
        source.speeds(),
    )?;
    add(
        builder,
        MOVEMENT_BOUNDARY,
        "Resident movement",
        source.boundary(),
    )?;
    add(
        builder,
        ANIMATION_RANGES,
        "Resident animation",
        source.animation(),
    )?;
    add(
        builder,
        HOUSING_AFFORDABILITY,
        "Housing evaluation",
        source.affordability(),
    )?;
    add(
        builder,
        COMMODITY_DEFAULTS,
        "Commodity initialization",
        source.commodities(),
    )?;
    Ok(())
}
fn add<T: GameItem>(
    b: &mut StoreBuilder,
    key: ItemKey<T>,
    feature: &'static str,
    value: Result<T, Absence>,
) -> Result<(), String> {
    // These are consumed only by resident-enabled cities. Missing decoration
    // never blocks the menu; configuration constructors require their own inputs.
    b.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(feature)],
        vec![],
    )?;
    match value {
        Ok(value) => b.insert(key, value, false),
        Err(reason) => b.unavailable(key, reason),
    }
}

struct Source<'a, 'b> {
    raw: &'a RawPe<'b>,
    known: Option<super::resolver::Resolution>,
    reference: bool,
}
impl<'a, 'b> Source<'a, 'b> {
    fn new(raw: &'a RawPe<'b>) -> Self {
        Self {
            raw,
            known: super::known::resolve(raw.file_bytes()).ok().flatten(),
            // Authenticated whole-file metadata is only a fast path.
            reference: format!("{:x}", Sha256::digest(raw.file_bytes()))
                == "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        }
    }
    fn bytes(&self, canonical: u32, native: u32, len: usize) -> Result<&[u8], Absence> {
        use super::schema::{CanonicalSpan, CanonicalVa};
        if self.reference {
            return self
                .raw
                .at(UserVa(canonical), len)
                .map_err(|_| Absence::Malformed);
        }
        if let Some(known) = &self.known {
            let key = CanonicalSpan {
                start: CanonicalVa(canonical),
                len: len as u32,
            };
            if let Ok(span) = known.span(self.raw, key) {
                return Ok(span.bytes);
            }
        }
        self.raw
            .at(UserVa(native), len)
            .map_err(|_| Absence::Malformed)
    }
    fn scalar(&self, canonical: u32, native: u32) -> Result<f32, Absence> {
        // Preserve source bits; overrides may replace non-finite defaults.
        Ok(f32::from_bits(word(self.bytes(canonical, native, 4)?)))
    }

    // When metadata can supply this entire family, discovery need not inspect
    // code. Unknown copies must satisfy the structural grammar below.
    fn location(
        &self,
        canonical: u32,
        discover: impl FnOnce() -> Result<u32, Absence>,
    ) -> Result<u32, Absence> {
        use super::schema::{CanonicalSpan, CanonicalVa};
        if self.reference
            || self.known.as_ref().is_some_and(|k| {
                k.span(
                    self.raw,
                    CanonicalSpan {
                        start: CanonicalVa(canonical),
                        len: 4,
                    },
                )
                .is_ok()
            })
        {
            Ok(canonical)
        } else {
            discover()
        }
    }
    fn class_base(&self) -> Result<u32, Absence> {
        self.location(0x53a6d8, || {
            self.code_candidates(|bytes, i| {
                // 437ece..438033: five LEA target fields in the class record.
                // All encoded operands are decoded through wildcard masks.
                let base = memory(bytes.get(i..)?, LEA)?.address;
                let code = bytes.get(i..(i + 0x400).min(bytes.len()))?;
                let mut fields = 0;
                for at in 0..code.len() {
                    if memory(&code[at..], LEA)
                        .is_some_and(|m| base.checked_add(fields * 4) == Some(m.address))
                    {
                        fields += 1;
                        if fields == 5 {
                            break;
                        }
                    }
                }
                (fields == 5 && self.raw.at(UserVa(base), 2 * 84 + 20).is_ok()).then_some(base)
            })
        })
    }
    fn class_weights(&self) -> Result<ClassWeights, Absence> {
        let base = self.class_base()?;
        let mut rows = [[0.; 5]; 3];
        for (class, row) in rows.iter_mut().enumerate() {
            for (metric, offset) in [0, 8, 12, 4, 16].into_iter().enumerate() {
                row[metric] = self.scalar(
                    0x53a6d8 + class as u32 * 84 + offset,
                    base + class as u32 * 84 + offset,
                )?;
            }
        }
        Ok(ClassWeights { rows })
    }
    fn speeds(&self) -> Result<SpeedDefaults, Absence> {
        let base = self.location(0x53a5c0, || {
            self.code_candidates(|bytes, i| {
                // 43843d..4385af: six FSTP targets, one per default cell.
                let base = memory(bytes.get(i..)?, FLOAT_STORE)?.address;
                let code = bytes.get(i..(i + 0x300).min(bytes.len()))?;
                let stores: Vec<_> = (0..code.len())
                    .filter_map(|at| memory(&code[at..], FLOAT_STORE).map(|m| m.address))
                    .take(6)
                    .collect();
                (stores.len() == 6
                    && stores
                        .iter()
                        .enumerate()
                        .all(|(n, x)| base.checked_add(n as u32 * 4) == Some(*x))
                    && self.raw.at(UserVa(base), 24).is_ok())
                .then_some(base)
            })
        })?;
        let mut values = [0.; 6];
        for (n, v) in values.iter_mut().enumerate() {
            *v = self.scalar(0x53a5c0 + n as u32 * 4, base + n as u32 * 4)?;
        }
        Ok(SpeedDefaults {
            by_age: values[..5].try_into().map_err(|_| Absence::Malformed)?,
            variation: values[5],
        })
    }
    fn animation(&self) -> Result<AnimationRanges, Absence> {
        let base = self.location(0x53a5f4, || {
            self.code_candidates(|bytes, i| {
                // 45ce8a..45cecb: pairs of word loads identify endpoints.
                memory(bytes.get(i..)?, WORD_LOAD)?;
                let code = bytes.get(i..(i + 0x200).min(bytes.len()))?;
                let tables: Vec<_> = (0..code.len())
                    .filter_map(|at| {
                        let end = memory(&code[at..], WORD_LOAD)?;
                        let start = memory(code.get(at + end.len..)?, WORD_LOAD)?;
                        (start.address.checked_add(2) == Some(end.address)).then_some(start.address)
                    })
                    .take(4)
                    .collect();
                if tables.len() != 4 {
                    return None;
                }
                let base = tables[2];
                (tables
                    == [
                        base.checked_add(168)?,
                        base.checked_add(56)?,
                        base,
                        base.checked_add(112)?,
                    ]
                    && self.raw.at(UserVa(base), 224).is_ok())
                .then_some(base)
            })
        })?;
        let mut by_age = [[[0; 2]; 14]; 5];
        for (age, offset) in [168, 56, 0, 112, 0].into_iter().enumerate() {
            for (action, pair) in by_age[age].iter_mut().enumerate() {
                let delta = offset + action as u32 * 4;
                let bytes = self.bytes(0x53a5f4 + delta, base + delta, 4)?;
                *pair = [
                    u16::from_le_bytes([bytes[0], bytes[1]]),
                    u16::from_le_bytes([bytes[2], bytes[3]]),
                ];
            }
        }
        Ok(AnimationRanges { by_age })
    }
    fn boundary(&self) -> Result<MovementBoundary, Absence> {
        let base = self.location(0x53a814, || {
            self.code_candidates(|bytes, i| {
                // 45df99/45dffe: both axes load the same signed boundary;
                // their opposite edges negate a register loaded from it.
                let base = memory(bytes.get(i..)?, INTEGER_LOAD)?.address;
                let code = bytes.get(i..(i + 0x180).min(bytes.len()))?;
                let loads = (0..code.len())
                    .filter_map(|at| memory(&code[at..], INTEGER_LOAD))
                    .filter(|m| m.address == base)
                    .count();
                let negations = (0..code.len())
                    .filter(|&at| {
                        let Some(load) = instructions::register_load(&code[at..]) else {
                            return false;
                        };
                        load.address == base
                            && code.get(at + load.len..).and_then(instructions::negate)
                                == Some(load.register)
                    })
                    .count();
                (loads == 2 && negations == 2 && self.raw.at(UserVa(base), 4).is_ok())
                    .then_some(base)
            })
        })?;
        let distance = word(self.bytes(0x53a814, base, 4)?) as i32;
        Ok(MovementBoundary { distance })
    }
    fn affordability(&self) -> Result<HousingAffordability, Absence> {
        let base = self.location(0x53a54c, || {
            let class = self.class_base()?;
            self.code_candidates(|bytes, i| {
                // 45a522: scalar load, indexed multiplication from the
                // class record's welfare field, then the comparison opcode.
                let load = memory(bytes.get(i..)?, FLOAT_LOAD)?;
                let base = load.address;
                let code = bytes.get(i + load.len..(i + 96).min(bytes.len()))?;
                let found = (0..code.len()).any(|at| {
                    let Some(multiply) = memory(&code[at..], FLOAT_MULTIPLY) else {
                        return false;
                    };
                    multiply.address == class.saturating_add(32)
                        && code
                            .get(at + multiply.len..)
                            .is_some_and(instructions::compare_pop)
                });
                (found && self.raw.at(UserVa(base), 4).is_ok()).then_some(base)
            })
        })?;
        let factor = self.scalar(0x53a54c, base)?;
        if !factor.is_finite() {
            return Err(Absence::Malformed);
        }
        Ok(HousingAffordability { factor })
    }
    fn commodities(&self) -> Result<CommodityDefaults, Absence> {
        let ordinal_table = |bytes: &[u8]| {
            bytes.len() == 32 * 28
                && bytes
                    .as_chunks::<28>()
                    .0
                    .iter()
                    .enumerate()
                    .all(|(i, row)| word(row) == i as u32)
        };
        let bytes = if self.reference {
            self.bytes(0x53be98, 0x53be98, 32 * 28)?
        } else if let Some(known) = &self.known {
            use super::schema::{CanonicalSpan, CanonicalVa};
            match known.span(
                self.raw,
                CanonicalSpan {
                    start: CanonicalVa(0x53be98),
                    len: 32 * 28,
                },
            ) {
                Ok(span) => span.bytes,
                Err(_) => self.discover_commodities(ordinal_table)?,
            }
        } else {
            self.discover_commodities(ordinal_table)?
        };
        if !ordinal_table(bytes) {
            return Err(Absence::Malformed);
        }
        Ok(CommodityDefaults {
            rows: std::array::from_fn(|i| {
                let row = &bytes[i * 28..(i + 1) * 28];
                CommodityDefault {
                    ordinal: word(row),
                    reserved: [row[12], row[13], row[14], row[15]],
                    active: [row[16], row[17], row[18], row[19]],
                    value: f32::from_bits(word(&row[20..])),
                    markup: f32::from_bits(word(&row[24..])),
                }
            }),
        })
    }
    fn discover_commodities(&self, valid: impl Fn(&[u8]) -> bool) -> Result<&[u8], Absence> {
        // 4da440 registers exactly 32 records at stride 28. Ordinal fields
        // identify the complete table without inspecting any label or tuning.
        let mut found = None;
        let mut total = 0usize;
        for section in self.raw.sections() {
            total = total
                .checked_add(section.raw.len)
                .ok_or(Absence::Malformed)?;
            if total > 64 * 1024 * 1024 {
                return Err(Absence::Malformed);
            }
            let bytes = self
                .raw
                .file_at(section.raw)
                .map_err(|_| Absence::Malformed)?;
            let start =
                ((4 - (u64::from(self.raw.base().0) + u64::from(section.rva)) % 4) % 4) as usize;
            for at in (start..bytes.len().saturating_sub(32 * 28).saturating_add(1)).step_by(4) {
                let Some(candidate) = bytes.get(at..at + 32 * 28) else {
                    continue;
                };
                if valid(candidate) {
                    if found.is_some() {
                        return Err(Absence::Ambiguous);
                    }
                    found = Some(candidate);
                }
            }
        }
        found.ok_or(Absence::Missing)
    }
    fn code_candidates(
        &self,
        mut candidate: impl FnMut(&[u8], usize) -> Option<u32>,
    ) -> Result<u32, Absence> {
        let mut found = BTreeSet::new();
        let mut total = 0usize;
        for section in self
            .raw
            .sections()
            .iter()
            .filter(|s| s.characteristics & 0xa000_0000 == 0x2000_0000)
        {
            total = total
                .checked_add(section.raw.len)
                .ok_or(Absence::Malformed)?;
            if total > 32 * 1024 * 1024 {
                return Err(Absence::Malformed);
            }
            let bytes = self
                .raw
                .file_at(section.raw)
                .map_err(|_| Absence::Malformed)?;
            for i in 0..bytes.len() {
                if let Some(address) = candidate(bytes, i) {
                    found.insert(address);
                }
                if found.len() > 1 {
                    return Err(Absence::Ambiguous);
                }
            }
        }
        found.into_iter().next().ok_or(Absence::Missing)
    }
}
fn word(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

#[cfg(test)]
mod tests;

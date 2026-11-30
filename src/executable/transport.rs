//! Source-only transport decoders. Floating-point instruction roles and repeated
//! operand relationships locate scalar families; no payload/signature is embedded.
use super::{
    raw_pe::RawPe,
    schema::{CanonicalSpan, CanonicalVa, UserVa},
};
use crate::game_data::{
    Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, transport::*,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
pub(super) mod shapes;

const EXECUTE: u32 = 0x2000_0000;
const WRITE: u32 = 0x8000_0000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Load,
    Add,
    Multiply,
    Compare,
    ComparePop,
    Subtract,
}
use Op::{Add as A, Compare as C, ComparePop as P, Load as L, Multiply as M, Subtract as S};
#[derive(Clone, Copy)]
struct Operand {
    pc: u32,
    op: Op,
    source: u32,
}

struct Extractor<'a, 'b> {
    raw: &'a RawPe<'b>,
    operands: Vec<Operand>,
    known: Option<bool>,
}
impl<'a, 'b> Extractor<'a, 'b> {
    fn new(raw: &'a RawPe<'b>) -> Result<Self, Absence> {
        let hash: [u8; 32] = Sha256::digest(raw.file_bytes()).into();
        // Reviewed whole-file identities only. true = canonical layout;
        // false = the existing independently checked 1.3 raw-family metadata.
        let known = if hash == super::model_references::KNOWN_BUILDS[3] {
            Some(true)
        } else if hash == super::known::V13.sha256 {
            Some(false)
        } else {
            None
        };
        let mut operands = Vec::new();
        let mut size = 0usize;
        for section in raw
            .sections()
            .iter()
            .filter(|s| s.characteristics & EXECUTE != 0)
        {
            size = size
                .checked_add(section.raw.len)
                .ok_or(Absence::Malformed)?;
            if size > 32 * 1024 * 1024 {
                return Err(Absence::Malformed);
            }
            let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
            for (offset, b) in bytes.windows(6).enumerate() {
                if !shapes::X87_ABSOLUTE.matches(b) {
                    continue;
                }
                let op = match (b[0], b[1] >> 3 & 7) {
                    (0xd9, 0) => L,
                    (0xd8, 0) => A,
                    (0xd8, 1) => M,
                    (0xd8, 2) => C,
                    (0xd8, 3) => P,
                    (0xd8, 4) => S,
                    _ => continue,
                };
                let source = word(b, 2);
                if !readonly(raw, source, 4) {
                    continue;
                }
                operands.push(Operand {
                    pc: raw.base().0 + section.rva + offset as u32,
                    op,
                    source,
                });
            }
        }
        operands.sort_by_key(|v| v.pc);
        Ok(Self {
            raw,
            operands,
            known,
        })
    }
    fn bytes(&self, canonical: u32, len: usize) -> Result<Option<&[u8]>, Absence> {
        match self.known {
            Some(true) => self
                .raw
                .at(UserVa(canonical), len)
                .map(Some)
                .map_err(|_| Absence::Malformed),
            Some(false) => {
                let key = CanonicalSpan {
                    start: CanonicalVa(canonical),
                    len: len as u32,
                };
                let family = super::known::V13
                    .families
                    .iter()
                    .find(|f| key.start >= f.schema.span.start && key.end() <= f.schema.span.end())
                    .ok_or(Absence::Missing)?;
                let bytes = self
                    .raw
                    .file_at(family.source)
                    .map_err(|_| Absence::Malformed)?;
                let offset = (canonical - family.schema.span.start.0) as usize;
                bytes
                    .get(offset..offset + len)
                    .map(Some)
                    .ok_or(Absence::Malformed)
            }
            None => Ok(None),
        }
    }
    fn scalars<const N: usize>(
        &self,
        grammar: &[(Op, usize)],
        max_span: u32,
        canonical: [u32; N],
    ) -> Result<[f32; N], Absence> {
        if self.known.is_some() {
            let mut values = [0.; N];
            for (v, a) in values.iter_mut().zip(canonical) {
                let bytes = self.bytes(a, 4)?.ok_or(Absence::Missing)?;
                *v = f32::from_bits(word(bytes, 0));
            }
            return finite(values);
        }
        let refs = self.references::<N>(grammar, max_span)?;
        let mut values = [0.; N];
        for (v, a) in values.iter_mut().zip(refs) {
            *v = scalar(self.raw, a)?;
        }
        finite(values)
    }
    fn references<const N: usize>(
        &self,
        grammar: &[(Op, usize)],
        max_span: u32,
    ) -> Result<[u32; N], Absence> {
        let mut candidates = BTreeSet::new();
        for window in self.operands.windows(grammar.len()) {
            if window.last().ok_or(Absence::Malformed)?.pc - window[0].pc > max_span {
                continue;
            }
            let mut sources = [0; N];
            let mut valid = true;
            for (event, &(op, role)) in window.iter().zip(grammar) {
                if event.op != op || role >= N {
                    valid = false;
                    break;
                }
                if sources[role] == 0 {
                    sources[role] = event.source;
                }
                if sources[role] != event.source {
                    valid = false;
                    break;
                }
            }
            if valid
                && sources.iter().all(|&s| s != 0)
                && sources.iter().copied().collect::<BTreeSet<_>>().len() == N
            {
                candidates.insert(sources);
            }
        }
        unique(candidates)
    }
    fn projection(&self) -> Result<RoadProjection, Absence> {
        // 0044d340: three midpoint products, angle conversion/offset,
        // slope comparison, then the same angle conversion again.
        let [midpoint, degrees, heading_offset, slope_threshold] = self.scalars(
            &[(M, 0), (M, 0), (M, 0), (M, 1), (A, 2), (P, 3), (M, 1)],
            256,
            [0x52502c, 0x525b70, 0x5251dc, 0x52508c],
        )?;
        Ok(RoadProjection {
            midpoint,
            degrees,
            heading_offset,
            slope_threshold,
        })
    }
    fn train(&self) -> Result<TrainMotion, Absence> {
        // 0044e230: braking scale, step subtraction, zero test, the same
        // step on acceleration, and the terminal speed comparison.
        let [speed_scale, step, zero, max_distance] = self.scalars(
            &[(M, 0), (S, 1), (P, 2), (A, 1), (P, 3)],
            512,
            [0x525248, 0x525b74, 0x525040, 0x525028],
        )?;
        Ok(TrainMotion {
            speed_scale,
            step,
            zero,
            max_distance,
        })
    }
    fn motion(&self) -> Result<RoadMotion, Absence> {
        // 0044c7f0: sentinel and lookahead, crossing entry space, spacing,
        // node fraction and the paired compare/reload speed/response caps.
        let [
            unbounded,
            end_offset,
            lookahead,
            entry_space,
            _zero,
            spacing,
            node_fraction,
            distance_scale,
            maximum_speed,
            response,
            acceleration,
            minimum_speed,
        ] = self.scalars(
            &[
                (L, 0),
                (S, 1),
                (P, 2),
                (M, 3),
                (L, 0),
                (P, 4),
                (S, 5),
                (M, 6),
                (M, 7),
                (C, 8),
                (L, 8),
                (M, 9),
                (C, 10),
                (L, 10),
                (P, 5),
                (P, 8),
                (P, 11),
            ],
            1600,
            [
                0x525154, 0x525b3c, 0x525064, 0x525b6c, 0x525040, 0x52502c, 0x525044, 0x525b68,
                0x525b64, 0x525150, 0x525b60, 0x525b5c,
            ],
        )?;
        Ok(RoadMotion {
            unbounded,
            end_offset,
            lookahead,
            entry_space,
            spacing,
            node_fraction,
            distance_scale,
            maximum_speed,
            response,
            acceleration,
            minimum_speed,
        })
    }
    fn construction(&self) -> Result<RoadConstruction, Absence> {
        // 0044ab20's four orientations share two lane offsets; construction
        // subsequently loads the unit and scales node spacing.
        let [lane_offset, lane_end, unit, node_fraction] = self.scalars(
            &[
                (A, 0),
                (S, 1),
                (S, 0),
                (S, 1),
                (S, 0),
                (A, 1),
                (A, 0),
                (A, 1),
                (A, 1),
                (A, 0),
                (A, 1),
                (S, 0),
                (S, 1),
                (S, 0),
                (S, 1),
                (A, 0),
                (L, 2),
                (M, 3),
            ],
            1200,
            [0x525098, 0x52516c, 0x525034, 0x525044],
        )?;
        // 0044a270: the four inner and four outer connector products.
        let [connector_inner, connector_outer, connector_unit] = self.scalars(
            &[
                (M, 0),
                (M, 0),
                (M, 0),
                (M, 0),
                (M, 1),
                (M, 1),
                (M, 1),
                (M, 1),
                (L, 2),
            ],
            300,
            [0x525b3c, 0x525958, 0x525034],
        )?;
        // 0044a4a0's four ramp orientations; repeated slots must agree.
        let [
            ramp_end,
            ramp_lateral,
            ramp_longitudinal,
            ramp_unit,
            ramp_control,
            ramp_drop,
            ramp_depth,
            gate_height,
        ] = self.scalars(
            &[
                (S, 0),
                (S, 1),
                (S, 2),
                (S, 1),
                (S, 1),
                (L, 3),
                (S, 4),
                (S, 5),
                (S, 5),
                (S, 6),
                (S, 6),
                (L, 3),
                (A, 0),
                (S, 1),
                (A, 1),
                (A, 2),
                (S, 1),
                (L, 3),
                (A, 4),
                (S, 5),
                (A, 6),
                (A, 5),
                (S, 6),
                (L, 3),
                (A, 7),
            ],
            1500,
            [
                0x525110, 0x525030, 0x5250a4, 0x525034, 0x525094, 0x525064, 0x5250a0, 0x525b40,
            ],
        )?;
        if unit.to_bits() != connector_unit.to_bits() || unit.to_bits() != ramp_unit.to_bits() {
            return Err(Absence::Malformed);
        }
        Ok(RoadConstruction {
            lane_offset,
            lane_end,
            unit,
            node_fraction,
            connector_inner,
            connector_outer,
            ramp_end,
            ramp_lateral,
            ramp_longitudinal,
            ramp_control,
            ramp_drop,
            ramp_depth,
            gate_height,
        })
    }
    fn signals(&self) -> Result<RoadSignals, Absence> {
        if let (Some(a), Some(b)) = (self.bytes(0x539b80, 32)?, self.bytes(0x539ba4, 32)?) {
            return Ok(RoadSignals {
                patterns: [
                    a.try_into().map_err(|_| Absence::Malformed)?,
                    b.try_into().map_err(|_| Absence::Malformed)?,
                ],
            });
        }
        let mut candidates = BTreeSet::new();
        for code in code_sections(self.raw) {
            // Indexed byte load of phase A, followed by indexed comparisons
            // of phase B for the two signal states already understood by Signals.
            for (offset, b) in code.windows(6).enumerate() {
                if !shapes::BYTE_INDEXED.matches(b) || b[1] & 7 == 4 {
                    continue;
                }
                let a = word(b, 2);
                let mut comparisons: BTreeMap<u32, BTreeSet<u8>> = BTreeMap::new();
                for c in code[offset..code.len().min(offset + 96)].windows(7) {
                    if shapes::BYTE_COMPARE.matches(c) && c[1] & 7 == b[1] & 7 {
                        comparisons.entry(word(c, 2)).or_default().insert(c[6]);
                    }
                }
                for (other, states) in comparisons {
                    // The source uses two distinct comparisons of the second
                    // phase table. Their immediate values are never signatures.
                    if states.len() >= 2
                        && a != other
                        && data(self.raw, a, 32)
                        && data(self.raw, other, 32)
                    {
                        candidates.insert([a, other]);
                    }
                }
            }
        }
        let [a, b] = unique(candidates)?;
        Ok(RoadSignals {
            patterns: [
                self.raw
                    .at(UserVa(a), 32)
                    .map_err(|_| Absence::Malformed)?
                    .try_into()
                    .map_err(|_| Absence::Malformed)?,
                self.raw
                    .at(UserVa(b), 32)
                    .map_err(|_| Absence::Malformed)?
                    .try_into()
                    .map_err(|_| Absence::Malformed)?,
            ],
        })
    }
    fn geometry(&self) -> Result<RoadGeometry, Absence> {
        let table = |canonical, addition| -> Result<[[u32; 4]; 12], Absence> {
            let bytes = if let Some(bytes) = self.bytes(canonical, 192)? {
                bytes
            } else {
                let mut candidates = BTreeSet::new();
                for code in code_sections(self.raw) {
                    // Crossing_available / reserve: four indexed dword loads,
                    // one per lane component, followed by AND or ADD respectively.
                    for (offset, b) in code.windows(6).enumerate() {
                        if !shapes::DWORD_INDEXED.matches(b) || b[1] & 7 == 4 {
                            continue;
                        }
                        let base = word(b, 2);
                        if !data(self.raw, base, 192) {
                            continue;
                        }
                        let end = code.len().min(offset + 64);
                        let loads: Vec<_> = code[offset..end]
                            .windows(6)
                            .filter(|c| shapes::DWORD_INDEXED.matches(c) && c[1] & 7 == b[1] & 7)
                            .map(|c| word(c, 2))
                            .collect();
                        if [0, 4, 8, 12].into_iter().all(|delta| {
                            base.checked_add(delta).is_some_and(|v| loads.contains(&v))
                        }) {
                            let op = if addition { 0x03 } else { 0x23 };
                            if code[offset..end]
                                .windows(2)
                                .filter(|c| shapes::register_operation(c, op))
                                .count()
                                >= 3
                            {
                                candidates.insert(base);
                            }
                        }
                    }
                }
                self.raw
                    .at(UserVa(unique(candidates)?), 192)
                    .map_err(|_| Absence::Malformed)?
            };
            Ok(std::array::from_fn(|row| {
                std::array::from_fn(|col| word(bytes, row * 16 + col * 4))
            }))
        };
        Ok(RoadGeometry {
            masks: table(0x539bc8, false)?,
            reservations: table(0x539c88, true)?,
        })
    }
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn readonly(raw: &RawPe<'_>, a: u32, len: usize) -> bool {
    section(raw, a, len).is_some_and(|flags| flags & (EXECUTE | WRITE) == 0)
}
fn data(raw: &RawPe<'_>, a: u32, len: usize) -> bool {
    section(raw, a, len).is_some_and(|flags| flags & EXECUTE == 0)
}
fn section(raw: &RawPe<'_>, a: u32, len: usize) -> Option<u32> {
    raw.sections().iter().find_map(|s| {
        a.checked_sub(raw.base().0)?
            .checked_sub(s.rva)
            .filter(|&d| d as u64 + len as u64 <= s.raw.len as u64)
            .map(|_| s.characteristics)
    })
}
fn scalar(raw: &RawPe<'_>, a: u32) -> Result<f32, Absence> {
    raw.at(UserVa(a), 4)
        .map(|b| f32::from_bits(word(b, 0)))
        .map_err(|_| Absence::Malformed)
}
fn finite<const N: usize>(v: [f32; N]) -> Result<[f32; N], Absence> {
    if v.iter().all(|v| v.is_finite()) {
        Ok(v)
    } else {
        Err(Absence::Malformed)
    }
}
fn unique<T: Ord>(mut candidates: BTreeSet<T>) -> Result<T, Absence> {
    match candidates.len() {
        0 => Err(Absence::Missing),
        1 => candidates.pop_first().ok_or(Absence::Missing),
        _ => Err(Absence::Ambiguous),
    }
}
fn code_sections<'a>(raw: &'a RawPe<'_>) -> impl Iterator<Item = &'a [u8]> {
    raw.sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
        .filter_map(|s| raw.file_at(s.raw).ok())
}
fn install<T: GameItem>(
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
        Ok(value) => builder.insert(key, value, false),
        Err(reason) => builder.unavailable(key, reason),
    }
}
pub(super) fn extract(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let source = Extractor::new(raw);
    install(
        builder,
        ROAD_SIGNALS,
        "Road traffic",
        source.as_ref().map_err(|e| *e).and_then(|s| s.signals()),
    )?;
    install(
        builder,
        ROAD_GEOMETRY,
        "Road traffic",
        source.as_ref().map_err(|e| *e).and_then(|s| s.geometry()),
    )?;
    install(
        builder,
        ROAD_MOTION,
        "Road traffic",
        source.as_ref().map_err(|e| *e).and_then(|s| s.motion()),
    )?;
    install(
        builder,
        ROAD_CONSTRUCTION,
        "Road traffic",
        source
            .as_ref()
            .map_err(|e| *e)
            .and_then(|s| s.construction()),
    )?;
    install(
        builder,
        ROAD_PROJECTION,
        "Road traffic",
        source.as_ref().map_err(|e| *e).and_then(|s| s.projection()),
    )?;
    install(
        builder,
        TRAIN_MOTION,
        "Train motion",
        source.as_ref().map_err(|e| *e).and_then(|s| s.train()),
    )?;
    install(
        builder,
        AMBIENT_DEFAULTS,
        "Ambient transport",
        super::model_references::ambient_defaults(raw),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;

//! Economy extraction: source-only locations, never game-facing lookup keys.
use crate::executable::{
    known,
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use crate::{
    game_data::{Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, economy::*},
    pe::PeImage,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

mod locate;
mod residual;

struct Source<'a, 'b> {
    raw: &'a RawPe<'b>,
    known: Option<&'static known::KnownBuild>,
    identity: bool,
    locations: BTreeMap<u32, Result<u32, Absence>>,
}
impl<'a, 'b> Source<'a, 'b> {
    fn new(raw: &'a RawPe<'b>) -> Self {
        let hash: [u8; 32] = Sha256::digest(raw.file_bytes()).into();
        // Whole-file identity only. Unknown files use structural discovery.
        let identity = hash
            == [
                0x14, 0x01, 0xbe, 0x71, 0x32, 0x10, 0xee, 0xc3, 0x7f, 0x2e, 0xdd, 0xfe, 0xdb, 0x49,
                0xaf, 0xb3, 0x58, 0xcc, 0x25, 0x2a, 0x56, 0x6c, 0x6b, 0xb0, 0xe0, 0xd6, 0xa6, 0x4e,
                0x1c, 0x7d, 0x4e, 0x2b,
            ];
        Self {
            raw,
            identity,
            known: known::find(&hash),
            locations: if identity
                || known::find(&hash).is_some_and(|build| build.sha256 == known::V13.sha256)
            {
                BTreeMap::new()
            } else {
                locate::discover(raw)
            },
        }
    }
    fn bytes(&self, canonical: u32, len: usize) -> Result<&[u8], Absence> {
        if self.identity {
            return self
                .raw
                .at(UserVa(canonical), len)
                .map_err(|_| Absence::Malformed);
        }
        if let Some(build) = self.known {
            for family in build.families {
                let start = family.schema.span.start.0;
                if canonical >= start
                    && u64::from(canonical) + len as u64
                        <= u64::from(start) + u64::from(family.schema.span.len)
                {
                    return self
                        .raw
                        .file_at(SourceSpan {
                            offset: FileOffset(
                                family.source.offset.0 + (canonical - start) as usize,
                            ),
                            len,
                        })
                        .map_err(|_| Absence::Malformed);
                }
            }
        }
        let native = self
            .locations
            .get(&canonical)
            .copied()
            .unwrap_or(Err(Absence::Missing))?;
        self.raw
            .at(UserVa(native), len)
            .map_err(|_| Absence::Malformed)
    }
    fn f32(&self, at: u32) -> Result<f32, Absence> {
        let value = f32::from_le_bytes(
            self.bytes(at, 4)?
                .try_into()
                .map_err(|_| Absence::Malformed)?,
        );
        Ok(value)
    }
    fn f64(&self, at: u32) -> Result<f64, Absence> {
        let value = f64::from_le_bytes(
            self.bytes(at, 8)?
                .try_into()
                .map_err(|_| Absence::Malformed)?,
        );
        Ok(value)
    }
}
fn add<T: GameItem>(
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
pub(super) fn extract(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let source = Source::new(image.raw());
    add(
        builder,
        CONSTRUCTION_PARAMETERS,
        "building construction and rent",
        (|| {
            Ok(ConstructionParameters {
                volume_scale: source.f64(0x525b08)?,
                volume_bias: source.f64(0x525b00)?,
                category_scale: source.f32(0x52502c)?,
                category_bias: source.f32(0x525034)?,
                quality: [
                    source.f32(0x525034)?,
                    source.f32(0x525b10)?,
                    source.f32(0x5251e8)?,
                ],
                rent_unit: source.f64(0x525c40)?,
            })
        })(),
    )?;
    add(
        builder,
        BUILDING_DEFAULTS,
        "building defaults",
        (|| {
            let bytes = image
                .located_family(0x5365d0, 3 * 46)
                .unwrap_or_else(|| source.bytes(0x5365d0, 3 * 46))?;
            let mut names = std::array::from_fn(|_| Vec::new());
            let mut rows = [[0; 3]; 3];
            for (index, record) in bytes.as_chunks::<46>().0.iter().enumerate() {
                let end = record[..32]
                    .iter()
                    .position(|b| *b == 0)
                    .ok_or(Absence::Malformed)?;
                if end == 0 || !record[..end].iter().all(u8::is_ascii_graphic) {
                    return Err(Absence::Malformed);
                }
                names[index] = record[..end].to_vec();
                for (value, bytes) in rows[index]
                    .iter_mut()
                    .zip(record[32..38].as_chunks::<2>().0)
                {
                    *value = u16::from_le_bytes(*bytes);
                }
            }
            Ok(BuildingDefaults { names, rows })
        })(),
    )?;
    add(
        builder,
        PLACEMENT_PARAMETERS,
        "building placement",
        (|| {
            Ok(PlacementParameters {
                origin_shift: source.f32(0x525098)?,
                grid_scale: source.f32(0x5250a0)?,
                midpoint_scale: source.f32(0x52502c)?,
            })
        })(),
    )?;
    add(
        builder,
        BUSINESS_INITIALIZATION,
        "business initialization",
        (|| {
            Ok(BusinessInitialization {
                rent_multiplier: source.f32(0x525214)?,
                special_rent_multiplier: source.f32(0x525084)?,
                price_bias: source.f64(0x525c38)?,
                price_scale: source.f32(0x5250a0)?,
                price_inverse_scale: source.f32(0x52524c)?,
            })
        })(),
    )?;
    add(
        builder,
        BUSINESS_CONVERSION,
        "business script conversion",
        (|| {
            Ok(BusinessConversion {
                percentage_scale: source.f64(0x5267e0)?,
            })
        })(),
    )?;
    add(
        builder,
        CONSTRUCTION_ALLOWANCE,
        "construction allowance",
        (|| {
            Ok(ConstructionAllowance {
                amount: i32::from_le_bytes(
                    source
                        .bytes(0x541c7c, 4)?
                        .try_into()
                        .map_err(|_| Absence::Malformed)?,
                ),
                discount: source.f32(0x53be78)?,
            })
        })(),
    )?;
    add(
        builder,
        BUSINESS_DEFINITIONS,
        "business definitions",
        (|| {
            let mut rows = [[0; 116]; 45];
            let bytes = image
                .located_family(0x53a960, 45 * 116)
                .unwrap_or_else(|| source.bytes(0x53a960, 45 * 116))?;
            for (row, bytes) in rows.iter_mut().zip(bytes.as_chunks::<116>().0) {
                row.copy_from_slice(bytes);
                // Labels are a separate named product. Keep their source
                // row numbers out of the mechanical record entirely.
                row[4..12].fill(0);
            }
            Ok(BusinessDefinitions { rows })
        })(),
    )?;
    add(
        builder,
        DEMOLITION_PARAMETERS,
        "demolition dust",
        (|| {
            let parameters = DemolitionParameters {
                random_scale: source.f32(0x52aef0)?,
                velocity_center: source.f32(0x52502c)?,
                drift: source.f32(0x52508c)?,
                rise: source.f32(0x525b60)?,
                point_size: source.f32(0x525210)?,
            };
            // Dust is optional; invalid motion inputs must disable it before
            // the live x87 update can propagate a failure into city ticking.
            if [
                parameters.random_scale,
                parameters.velocity_center,
                parameters.drift,
                parameters.rise,
                parameters.point_size,
            ]
            .into_iter()
            .all(f32::is_finite)
            {
                Ok(parameters)
            } else {
                Err(Absence::Malformed)
            }
        })(),
    )?;
    residual::extract(&source, builder)?;
    Ok(())
}

#[cfg(test)]
mod tests;

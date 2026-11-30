//! Explicit products for authored legacy-layout tests and native observations.
//! Production extraction must always validate and discover complete families.
use super::*;

mod scoring;

/// These tests deliberately supply selected fields rather than admissible
/// executable catalogs/code. Transfer those supplied fields to the named seam;
/// never turn this into an implicit production fallback.
pub fn authored_ai(bytes: &[u8]) -> Result<GameDataStore, String> {
    use ai::*;
    use world::*;
    let image = crate::pe::PeImage::parse(bytes)?;
    // Retain every unrelated declaration from the source projection, including
    // explicit absence, before replacing only this fixture's authored inputs.
    let mut builder = StoreBuilder {
        store: crate::executable::game_data::extract(&image, Report::default())?,
    };
    // Finish reports availability for the resulting authored fixture rather
    // than retaining notices about the products it explicitly replaces.
    builder.store.capabilities = Report::default();
    fn insert<T: GameItem>(
        builder: &mut StoreBuilder,
        key: ItemKey<T>,
        value: Result<T, String>,
    ) -> Result<(), String> {
        builder.store.entries.remove(&key.id());
        builder.declare(key, SourceId(0), 0, vec![], vec![])?;
        match value {
            Ok(value) => builder.insert(key, value, false),
            Err(_) => builder.unavailable(key, Absence::Missing),
        }
    }
    insert(
        &mut builder,
        OFFER_VALUATION,
        (|| {
            Ok(OfferValuation {
                prestige_scale: image.f32_at(0x52502c)?,
                prestige_offset: image.f32_at(0x525034)?,
                property_scale: image.f32_at(0x525b20)?,
                value_scale: image.f32_at(0x525b1c)?,
                rounding_offset: f64::from_le_bytes(
                    image
                        .at(0x5250e8, 8)?
                        .try_into()
                        .map_err(|_| "test double width")?,
                ),
                integer_scale: image.f32_at(0x525248)?,
            })
        })(),
    )?;
    insert(
        &mut builder,
        NEIGHBOR_PARAMETERS,
        (|| {
            Ok(NeighborParameters {
                padding: image.f32_at(0x5251c0)?,
                maximum_category: image.f32_at(0x525d70)?,
            })
        })(),
    )?;
    insert(
        &mut builder,
        SCRIPT_CALLBACKS,
        (|| {
            let mut hourly = Vec::new();
            for address in [0x5414fc, 0x5414f0, 0x5414e4] {
                let bytes = image.at(address, 32)?;
                let end = bytes
                    .iter()
                    .position(|byte| *byte == 0)
                    .ok_or("test callback unterminated")?;
                hourly.push(
                    std::str::from_utf8(&bytes[..end])
                        .map_err(|error| error.to_string())?
                        .to_owned(),
                );
            }
            Ok(ScriptCallbacks {
                hourly: hourly.try_into().map_err(|_| "test callback count")?,
            })
        })(),
    )?;
    let mut kinds = [0; 52];
    for (i, kind) in kinds.iter_mut().enumerate() {
        *kind = image.at(0x5385a4 + i as u32 * 88, 1)?[0];
    }
    insert(
        &mut builder,
        CATEGORY_CATALOG,
        Ok(crate::executable::world::testing::category_kinds(
            kinds,
            matches!(image.at(0x53854c, 1)?[0], 10 | 11),
        )),
    )?;
    let mut categories = [[0; 4]; 12];
    for (i, group) in categories.iter_mut().enumerate() {
        let bytes = image.at(0x5397ac + i as u32 * 60, 16)?;
        for (j, id) in group.iter_mut().enumerate() {
            *id = i32::from_le_bytes(
                bytes[j * 4..j * 4 + 4]
                    .try_into()
                    .map_err(|_| "test group width")?,
            );
        }
    }
    insert(
        &mut builder,
        GROUP_MEMBERSHIP,
        Ok(GroupMembership { categories }),
    )?;
    insert(&mut builder, VALUATION_CLASSES, scoring::classes(&image))?;
    insert(&mut builder, VALUATION_LIMITS, scoring::limits(&image))?;
    insert(&mut builder, VALUATION_SCORES, scoring::scores(&image))?;
    insert(&mut builder, TARGET_PARAMETERS, scoring::targets(&image))?;
    insert(
        &mut builder,
        CANDIDATE_PARAMETERS,
        scoring::candidates(&image),
    )?;
    insert(&mut builder, STRATEGY_TEMPLATES, scoring::templates(&image))?;
    use economy::*;
    insert(
        &mut builder,
        BUSINESS_VALUATION,
        (|| {
            Ok(BusinessValuation {
                profit_factor: f64::from_le_bytes(
                    image
                        .at(0x5250e8, 8)?
                        .try_into()
                        .map_err(|_| "test double width")?,
                ),
                sale_scale: image.f32_at(0x525c50)?,
                prestige_scale: image.f32_at(0x52502c)?,
                prestige_offset: image.f32_at(0x525034)?,
                age_scale: image.f32_at(0x5250e0)?,
                monopoly_scale: image.f32_at(0x525af4)?,
                empty_value: image.f32_at(0x525040)?,
                liquidation_cash_goal: image.f32_at(0x525058)?,
            })
        })(),
    )?;
    builder.finish()
}

/// Native observations that set their own category kinds. Every other input is
/// still discovered from the original executable they were made with.
pub fn original_with_category_kinds(
    original: &[u8],
    kinds: [u8; 52],
) -> Result<GameDataStore, String> {
    use world::CATEGORY_CATALOG;
    let image = crate::pe::PeImage::parse(original)?;
    let mut builder = StoreBuilder {
        store: crate::executable::game_data::extract(&image, Report::default())?,
    };
    let sentinel = builder
        .store
        .get(CATEGORY_CATALOG)
        .map_err(|e| e.to_string())?
        .sentinel_is_utility
        .ok_or("original sentinel classification missing")?;
    builder.store.entries.remove(&CATEGORY_CATALOG.id());
    builder.declare(CATEGORY_CATALOG, SourceId(0), 0, vec![], vec![])?;
    builder.insert(
        CATEGORY_CATALOG,
        crate::executable::world::testing::category_kinds(kinds, sentinel),
        false,
    )?;
    builder.finish()
}

/// Only category districts and district membership, for readers of those two
/// whose fixtures must not carry them at any executable address.
pub fn authored_membership(
    districts: [u8; 52],
    categories: [[i32; 4]; 12],
) -> Result<GameDataStore, String> {
    use world::*;
    let mut builder = StoreBuilder::new(Report::default());
    builder.declare(CATEGORY_CATALOG, SourceId(0), 0, vec![], vec![])?;
    builder.insert(
        CATEGORY_CATALOG,
        crate::executable::world::testing::category_kinds(districts, false),
        false,
    )?;
    builder.declare(GROUP_MEMBERSHIP, SourceId(0), 0, vec![], vec![])?;
    builder.insert(GROUP_MEMBERSHIP, GroupMembership { categories }, false)?;
    builder.finish()
}

/// Card records, their money scale and, when given, the effect values, for
/// tests of the effects themselves.
pub fn authored_cards(
    records: cards::CardRecords,
    effects: Option<cards::EffectParameters>,
) -> Result<GameDataStore, String> {
    let mut builder = StoreBuilder::new(Report::default());
    builder.declare(cards::RECORDS, SourceId(0), 0, vec![], vec![])?;
    builder.insert(cards::RECORDS, records, false)?;
    builder.declare(cards::AMOUNTS, SourceId(0), 0, vec![], vec![])?;
    builder.insert(cards::AMOUNTS, cards::CardAmounts { scale: 1. }, false)?;
    builder.declare(cards::EFFECT_PARAMETERS, SourceId(0), 0, vec![], vec![])?;
    match effects {
        Some(effects) => builder.insert(cards::EFFECT_PARAMETERS, effects, false)?,
        None => builder.unavailable(cards::EFFECT_PARAMETERS, Absence::Missing)?,
    }
    builder.finish()
}

/// Constructor/identity tests supply preimages through an explicit resolved
/// mapping rather than a discoverable executable. Keep that fixture seam here.
pub fn authored_ai_reset(image: &crate::pe::PeImage<'_>) -> Result<GameDataStore, String> {
    use player::*;
    use world::*;
    let mut builder = StoreBuilder {
        store: crate::executable::game_data::extract(image, Report::default())?,
    };
    builder.store.capabilities = Report::default();
    builder.store.entries.remove(&AI_RESET_TEMPLATES.id());
    builder.declare(AI_RESET_TEMPLATES, SourceId(0), 0, vec![], vec![])?;
    let bytes = image.at(0x53edb8, 260)?;
    let end = bytes
        .iter()
        .position(|b| *b == 0)
        .ok_or("test name unterminated")?;
    builder.insert(
        AI_RESET_TEMPLATES,
        AiResetTemplates {
            name: bytes[..=end].to_vec(),
            strategy: image
                .at(0x53fa18, 264)?
                .try_into()
                .map_err(|_| "test strategy width")?,
            finance: image
                .at(0x540570, 264)?
                .try_into()
                .map_err(|_| "test finance width")?,
        },
        false,
    )?;
    builder.store.entries.remove(&GROUP_MEMBERSHIP.id());
    builder.declare(GROUP_MEMBERSHIP, SourceId(0), 0, vec![], vec![])?;
    let mut categories = [[0; 4]; 12];
    for (group, row) in categories.iter_mut().enumerate() {
        for (slot, value) in row.iter_mut().enumerate() {
            *value = i32::from_le_bytes(
                image
                    .at(0x5397ac + group as u32 * 60 + slot as u32 * 4, 4)?
                    .try_into()
                    .map_err(|_| "test group width")?,
            );
        }
    }
    builder.insert(GROUP_MEMBERSHIP, GroupMembership { categories }, false)?;
    builder.finish()
}

/// Keep the other authored AI inputs available while removing valuation, so
/// controller tests exercise that feature's production absence boundary alone.
pub fn authored_ai_without_business_valuation(
    bytes: &[u8],
    report: Report,
) -> Result<GameDataStore, String> {
    use economy::BUSINESS_VALUATION;
    let mut builder = StoreBuilder {
        store: authored_ai(bytes)?,
    };
    builder.store.capabilities = report;
    builder.store.entries.remove(&BUSINESS_VALUATION.id());
    builder.declare(
        BUSINESS_VALUATION,
        SourceId(0),
        0,
        vec![Requirement::Optional("business valuation")],
        vec![],
    )?;
    builder.unavailable(BUSINESS_VALUATION, Absence::Missing)?;
    builder.finish()
}

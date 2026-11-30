//! Explicit products for authored legacy-layout tests and native observations.
//! Production extraction must always validate and discover complete families.
use super::*;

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
    builder.finish()
}

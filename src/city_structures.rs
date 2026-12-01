//! Fixed city structures built by v1.4 004891f0, outside the Lua building pool.
use crate::{
    board::Board,
    build_file::{BuildFile, ModelQuery},
    scene::{BuildingSpec, SceneBuilding},
};

/// Presentation-only kind, outside the three Lua building kinds.
pub const FIXED_KIND: u8 = 3;

/// Search sizes are tried in order; the last match of the first nonempty
/// search wins (00489312..004893a1). The transpose marker is discarded by
/// 004d4a20, and these models never pass through 00488230's lot rotation.
fn select(file: &BuildFile<'_>, category: u8) -> Result<(usize, usize), String> {
    for [width, depth] in [[7, 7], [7, 3], [3, 7]] {
        let matches = file.search(ModelQuery {
            width,
            depth,
            height: 1,
            quality: 0,
            placement: 1,
            category,
            limit: 20,
        })?;
        if let Some(selected) = matches.last() {
            return Ok((selected.index, matches.len()));
        }
    }
    Err(format!(
        "missing original fixed city model category {category}"
    ))
}

/// These are presentation objects, not rentable buildings or businesses.
/// 004891f0 pairs model categories with board properties and places the raw
/// profile at (property X - 35, .5, property Z + 35 + offset).
pub fn buildings(board: &Board, file: &BuildFile<'_>) -> Result<Vec<SceneBuilding>, String> {
    buildings_for_blocks(&board.blocks, file)
}

fn buildings_for_blocks(
    blocks: &[crate::board::Block],
    file: &BuildFile<'_>,
) -> Result<Vec<SceneBuilding>, String> {
    crate::gameplay_values::world::FIXED_BUILDINGS
        .into_iter()
        .map(|row| {
            let property = row.property;
            let category = row.category;
            let z_offset = row.z_offset;
            let variation = row.variation;
            let block = blocks
                .iter()
                .find(|block| block.id == property)
                .ok_or_else(|| format!("missing fixed city property {property}"))?;
            let (index, model_variants) = select(file, category)?;
            Ok(SceneBuilding {
                spec: BuildingSpec {
                    block: block.name.clone(),
                    lot: [0, 0, 7, 7],
                    height: 1,
                    kind: FIXED_KIND,
                    variation,
                    quality: 0,
                    businesses: Vec::new(),
                },
                block_id: property,
                center: [block.center[0], block.center[1] + z_offset],
                selected: crate::build_file::ModelMatch {
                    index,
                    transposed: false,
                },
                model_variants,
                angle: 0.,
                mirror: false,
                canonical_size: [7, 7],
                layers: file.profile(index, 1)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_file(models: &[u8]) -> BuildFile<'_> {
        BuildFile {
            header: [0; 25],
            points: &[],
            point_attributes: &[],
            polygons: &[],
            attribute_ranges: &[],
            layers: &[],
            models,
            details: &[],
        }
    }

    #[test]
    fn fixed_model_search_uses_last_match_and_ordered_size_fallbacks() {
        let mut models = Vec::new();
        for (width, depth, height, quality, placement) in [
            (7, 3, 1, 1, 1),
            (7, 7, 1, 1, 1),
            (7, 7, 1, 3, 1),
            (7, 7, 2, 1, 1),
            (7, 7, 1, 1, 2),
        ] {
            let mut row = [0; 28];
            row[21..28].copy_from_slice(&[width, depth, 1, 7, quality, height, placement]);
            models.extend(row);
        }
        assert_eq!(select(&model_file(&models), 7).unwrap(), (2, 2));
        assert_eq!(select(&model_file(&models[..28]), 7).unwrap(), (0, 1));
        assert!(select(&model_file(&models), 8).is_err());
        // A square search's 20-match cap also applies to fixed structures.
        let repeated = models[28..56].repeat(21);
        assert_eq!(select(&model_file(&repeated), 7).unwrap(), (19, 20));
    }

    #[test]
    fn fixed_buildings_match_gameplay_values() {
        use crate::gameplay_values::world::FIXED_BUILDINGS;
        let blocks: Vec<crate::board::Block> = FIXED_BUILDINGS
            .iter()
            .enumerate()
            .map(|(i, row)| crate::board::Block {
                id: row.property,
                name: format!("Test Block {i}"),
                text_id: 0,
                kind: 0,
                center: [10.0 * i as f32, 20.0 * i as f32],
                size: [7.0, 7.0],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            })
            .collect();
        let mut models = Vec::new();
        for row in FIXED_BUILDINGS {
            let mut entry = [0; 28];
            entry[21..28].copy_from_slice(&[7, 7, 1, row.category, 1, 1, 1]);
            models.extend(entry);
        }
        let placed = buildings_for_blocks(&blocks, &model_file(&models)).unwrap();
        assert_eq!(placed.len(), FIXED_BUILDINGS.len());
        for (i, (building, expected)) in placed.iter().zip(FIXED_BUILDINGS).enumerate() {
            assert_eq!(building.block_id, expected.property);
            assert_eq!(building.spec.variation, expected.variation);
            assert_eq!(building.selected.index, i);
            assert_eq!(
                building.center,
                [10.0 * i as f32, 20.0 * i as f32 + expected.z_offset]
            );
        }
    }
}

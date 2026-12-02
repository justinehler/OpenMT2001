//! Invented geometry and seeds exercise demolition through dust retirement.
use super::*;
use crate::{
    build_file::{BuildingLayer, ModelMatch, OutlinePoint},
    demolition_effect::Manager,
    game_data::{economy::*, test_support},
    pending_world::{Controls, Event, State},
};

fn building(facade_height: f32) -> SceneBuilding {
    let facade = BuildingLayer {
        base: 0.,
        height: facade_height,
        repetitions: 1,
        kind: 1,
        surface: 1,
        repeat_weight: 1,
        flags: 0,
        parameters: [0; 2],
        outline: [[0.5, 4.5], [1.5, 4.5], [1.5, 6.5], [0.5, 6.5], [0.5, 4.5]]
            .map(|position| OutlinePoint {
                position,
                attributes: [0; 2],
            })
            .to_vec(),
    };
    let roof = BuildingLayer {
        base: facade_height,
        height: 3.75,
        kind: 0x20,
        ..facade.clone()
    };
    SceneBuilding {
        spec: crate::scene::BuildingSpec {
            block: "Invented demolition lot".into(),
            lot: [0, 0, 2, 3],
            height: 2,
            kind: 0,
            variation: 0,
            quality: 0,
            businesses: vec![],
        },
        block_id: 0,
        center: [0.; 2],
        selected: ModelMatch {
            index: 0,
            transposed: false,
        },
        model_variants: 1,
        angle: 0.,
        mirror: false,
        canonical_size: [2, 3],
        layers: vec![facade, roof],
    }
}

fn image_bytes() -> Vec<u8> {
    // Inert PE headers only; all dust inputs are authored in the named store.
    let mut bytes = vec![0; 0x200];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    bytes
}

#[test]
fn demolition_dust_draws_end_at_refreshed_facade_height() {
    let bytes = image_bytes();
    let mut data = test_support::session_defaults();
    test_support::author(
        &mut data,
        DEMOLITION_PARAMETERS,
        DemolitionParameters {
            random_scale: 0.000021,
            velocity_center: 0.375,
            drift: 0.0625,
            rise: 0.03125,
            point_size: 0.125,
        },
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &data).unwrap();
    for (height, seed, removal_tick, draw_count) in [
        (7.25, 0x2468_ace1, 153, 510),
        (12.75, 0x75ab_9137, 171, 600),
    ] {
        let mut models = Models::default();
        let registered = models.register(&building(height)).unwrap();
        let model = &models.models[registered.handle as usize - 1];
        assert!(model.positions.iter().any(|p| p[1] > height));
        // Session ticks reattach the retained definition, rather than keeping
        // the return value of the initial registration.
        let retained =
            RegisteredModel::from_definition(registered.handle, &model.definition).unwrap();
        let combined_bytes: Vec<_> = model
            .positions
            .iter()
            .flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes()))
            .collect();
        assert_eq!(
            model.definition,
            crate::mesh::model_definition(&combined_bytes).unwrap()
        );
        assert!(retained.max_y > height);
        let mut records = [[0u8; 0x394]; 1];
        let record = &mut records[0];
        record[4..8].copy_from_slice(&[0, 0, 1, 2]);
        record[8] = 2;
        record[0x14..0x18].copy_from_slice(&4u32.to_le_bytes());
        record[0x5c..0x60].copy_from_slice(&(-2.75f32).to_le_bytes());
        let mut pending = State::default();
        assert!(pending.demolish(0, record).unwrap());
        let mut controls = Controls {
            network_enabled: false,
            network_override: false,
            effect_model_reference: 1,
        };
        let mut dust = Manager::new(seed);
        let mut removed = None;
        let mut expected_random = seed;
        let mut draws = 0;
        for tick in 1..=400 {
            // 0x481680 advances dust before pending transitions. Creation
            // starts emission next tick; removal permits its last emission.
            dust.advance(&image).unwrap();
            pending
                .advance(
                    &mut records,
                    &mut controls,
                    |event, _, records, _| match event {
                        Event::ModelHeight { .. } => {
                            Ok(models.demolition_height(retained)?.to_bits())
                        }
                        Event::CreateEffect { arguments } => dust.create(arguments),
                        Event::Remove { building_id, .. } => {
                            let record = &records[building_id as usize];
                            let index = u32::from_le_bytes(record[0x7c..0x80].try_into().unwrap());
                            dust.release(index).unwrap();
                            removed = Some(tick);
                            Ok(0)
                        }
                        _ => Ok(0),
                    },
                )
                .unwrap();
            if (52..=removal_tick).contains(&tick) {
                // Position X/Z and velocity X/Y/Z each consume one draw.
                for _ in 0..5 {
                    expected_random = expected_random.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
                    draws += 1;
                }
            }
            assert_eq!(dust.random, expected_random, "height {height}, tick {tick}");
        }
        assert_eq!(removed, Some(removal_tick));
        assert_eq!(draws, draw_count);
        assert_eq!(pending.count, 0);
        assert!(!dust.allocated());
        assert_eq!(registered.max_y, retained.max_y);
        assert_eq!(models.demolition_height(retained).unwrap(), height);
    }
}

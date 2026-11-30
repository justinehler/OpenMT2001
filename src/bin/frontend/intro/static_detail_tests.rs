use super::*;
use openmt2001::{build_file::BuildFile, save::appearance, scene::SceneBuilding};

fn scale(row: &appearance::RendererTemplate) -> [f32; 3] {
    std::array::from_fn(|axis| {
        f32::from_le_bytes(row.row[24 + axis * 4..28 + axis * 4].try_into().unwrap())
    })
}

#[test]
#[ignore = "requires original Scenario9 scripts, BuildFile, executable and scenery assets"]
fn scenario9_static_detail_scale_reaches_live_city() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("STATIC_DETAIL");
            let inputs = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
            let mut setup = camera_producer_live_tests::setup(&inputs);
            setup.preview = crate::singleplayer::Preview::Scenario(200009);
            let camera = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            let mut cache = SnapshotCache::default();
            let (_loaded, session) = inputs.fresh_preview(setup, camera, &mut cache).unwrap();
            let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
            let board = inputs.styled_board(&image).unwrap();
            let file = BuildFile::parse(&inputs.build_file).unwrap();
            let scene = cache.city.as_ref().unwrap();
            let mut active = 0;
            let mut sized_active = 0;
            let mut rooftop = None;
            for inspection in &scene.inspection_buildings {
                let slot = inspection.runtime_slot.unwrap();
                let source = openmt2001::save::SavedBuilding {
                    slot,
                    category: inspection.category,
                    bytes: session.world.buildings[slot][..64].try_into().unwrap(),
                };
                let building = SceneBuilding::from_saved(&source, &board, &file).unwrap();
                let identity =
                    appearance::model_identity(&file, building.selected, source.height()).unwrap();
                for row in &identity.renderer_templates {
                    if u32::from_le_bytes(row.row[..4].try_into().unwrap()) == 1 {
                        assert_eq!(scale(row), [1.; 3], "active detail {:08x}", row.descriptor);
                        active += 1;
                        if [44, 48].into_iter().any(|at| {
                            f32::from_le_bytes(row.row[at..at + 4].try_into().unwrap()) != 10.
                        }) {
                            sized_active += 1;
                        }
                    }
                }
                if building.spec.block == "MARVIN_GARDENS" && building.spec.lot == [2, 0, 3, 4] {
                    assert_eq!(building.selected.index, 1959);
                    assert_eq!(source.height(), 9);
                    let row = identity
                        .renderer_templates
                        .iter()
                        .find(|row| row.detail_slot == 4 && row.descriptor == 0x0200_000f)
                        .unwrap()
                        .clone();
                    assert_eq!(scale(&row), [1., 3., 1.]);
                    rooftop = Some((building, row));
                }
            }
            assert!(active > 0, "city must exercise active detail classes too");
            assert!(
                sized_active > 0,
                "active detail inputs must include non-unit dimensions"
            );
            let (building, row) = rooftop.expect("Scenario9 Marvin Gardens rooftop11");
            let resources = cache.static_details.as_ref().unwrap();
            let draws = resources
                .draws(
                    &[(&building, &row)],
                    &inputs.suncols,
                    session.world.clock.hour(),
                )
                .unwrap();
            let vertices: Vec<_> = draws.iter().flat_map(|draw| &draw.vertices).collect();
            assert!(!vertices.is_empty());
            // Verify the actual city submission, including the shared row producer,
            // static TM loader and model transform, rather than an isolated helper.
            for vertex in &vertices {
                assert!(
                    cache.static_detail_ranges.iter().any(|range| {
                        scene.draws[range.clone()]
                            .iter()
                            .any(|draw| draw.vertices.contains(vertex))
                    }),
                    "scaled rooftop vertex missing from live city"
                );
            }
            let mut unit = row.clone();
            for axis in 0..3 {
                unit.row[24 + axis * 4..28 + axis * 4].copy_from_slice(&1f32.to_le_bytes());
            }
            let unit_draws = resources
                .draws(
                    &[(&building, &unit)],
                    &inputs.suncols,
                    session.world.clock.hour(),
                )
                .unwrap();
            let height = |draws: &[openmt2001::render_scene::OwnedDraw]| {
                let ys = draws.iter().flat_map(|draw| &draw.vertices).map(|v| v[1]);
                ys.clone().fold(f32::NEG_INFINITY, f32::max) - ys.fold(f32::INFINITY, f32::min)
            };
            assert!((height(&draws) - 3. * height(&unit_draws)).abs() < 0.0001);
            eprintln!(
                "Scenario9: {} scaled rooftop vertices, {active} active unit-scale rows ({sized_active} with non-unit input dimensions)",
                vertices.len()
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

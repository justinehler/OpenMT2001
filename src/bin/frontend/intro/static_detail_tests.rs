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
            let root = openmt2001::fixtures::unique_scratch("STATIC_DETAIL");
            let inputs = camera_producer_live_tests::inputs(root.join("profiles"));
            let mut setup = camera_producer_live_tests::setup(&inputs);
            setup.preview = crate::singleplayer::Preview::Scenario(200009);
            let camera = CameraSample {
                eye: [0., 180., 220.], target: [0.; 3],
                up: [0., 1., 0.], vertical_fov: 45.,
            };
            let mut cache = SnapshotCache::default();
            let (_loaded, mut session) = inputs.fresh_preview(setup, camera, &mut cache).unwrap();
            let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
            let board = inputs.styled_board(&image).unwrap();
            let file = BuildFile::parse(&inputs.build_file).unwrap();
            let scene = cache.city.as_ref().unwrap();
            let mut active = 0;
            let mut rooftop = None;
            for inspection in &scene.inspection_buildings {
                let slot = inspection.runtime_slot.unwrap();
                let source = openmt2001::save::SavedBuilding {
                    slot, category: inspection.category,
                    bytes: session.world.buildings[slot][..64].try_into().unwrap(),
                };
                let building = SceneBuilding::from_saved(&source, &board, &file).unwrap();
                let identity = appearance::model_identity(&file, building.selected, source.height()).unwrap();
                for row in &identity.renderer_templates {
                    if u32::from_le_bytes(row.row[..4].try_into().unwrap()) == 1 {
                        assert_eq!(scale(row), [1.; 3], "active detail {:08x}", row.descriptor);
                        active += 1;
                    }
                }
                if building.selected.index == 1959 {
                    assert_eq!(building.spec.block, "MARVIN_GARDENS");
                    assert_eq!(source.height(), 9);
                    let row = identity.renderer_templates.iter()
                        .find(|row| row.detail_slot == 4 && row.descriptor == 0x0200_000f)
                        .unwrap().clone();
                    assert_eq!(scale(&row), [1., 3., 1.]);
                    rooftop = Some((building, row));
                }
            }
            assert!(active > 0, "city must exercise active detail classes too");
            let (building, row) = rooftop.expect("Scenario9 Marvin Gardens rooftop11");
            let resources = cache.static_details.as_ref().unwrap();
            let draws = resources.draws(&[(&building, &row)], &inputs.suncols, session.world.clock.hour()).unwrap();
            let vertices: Vec<_> = draws.iter().flat_map(|draw| &draw.vertices).collect();
            assert!(!vertices.is_empty());
            // Verify the actual city submission, including the shared row producer,
            // static TM loader and model transform, rather than an isolated helper.
            for vertex in &vertices {
                assert!(cache.static_detail_ranges.iter().any(|range| {
                    scene.draws[range.clone()].iter().any(|draw| draw.vertices.contains(vertex))
                }), "scaled rooftop vertex missing from live city");
            }
            let mut unit = row.clone();
            for axis in 0..3 {
                unit.row[24 + axis * 4..28 + axis * 4].copy_from_slice(&1f32.to_le_bytes());
            }
            let unit_draws = resources.draws(&[(&building, &unit)], &inputs.suncols, session.world.clock.hour()).unwrap();
            let height = |draws: &[openmt2001::render_scene::OwnedDraw]| {
                let ys = draws.iter().flat_map(|draw| &draw.vertices).map(|v| v[1]);
                ys.clone().fold(f32::NEG_INFINITY, f32::max) - ys.fold(f32::INFINITY, f32::min)
            };
            assert!((height(&draws) - 3. * height(&unit_draws)).abs() < 0.0001);

            // Retain a private save with a close camera for paired window checks.
            let origin = crate::save_appearance::saved_detail_origin(&building, &row).unwrap();
            let close = CameraSample {
                eye: [origin[0] + 32., origin[1] + 20., origin[2] + 40.],
                target: origin, ..camera
            };
            let save = session.save_v2(&image, crate::save_menu::cameras(None, close).unwrap(), 1).unwrap();
            let path = root.join("scenario9-rooftop.sav");
            fs::write(&path, save).unwrap();
            eprintln!("Scenario9: {} rooftop vertices, {active} active unit-scale rows; paired capture save {}", vertices.len(), path.display());
        })
        .unwrap().join().unwrap();
}

//! A scene rebuild that reuses the host's retained game-data store must draw
//! exactly what one that extracts the executable's data itself draws.
use super::*;
use std::hash::{Hash, Hasher};

fn fingerprint(scene: &Scene) -> Vec<u64> {
    scene
        .draws
        .iter()
        .map(|draw| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            for vertex in &draw.vertices {
                vertex.map(f32::to_bits).hash(&mut hasher);
            }
            for specular in draw.specular.iter().flatten() {
                specular.map(f32::to_bits).hash(&mut hasher);
            }
            draw.diffuse_alpha.hash(&mut hasher);
            format!("{:?}", draw.mode).hash(&mut hasher);
            draw.view_projection
                .map(|m| m.map(f32::to_bits))
                .hash(&mut hasher);
            [draw.width, draw.height].hash(&mut hasher);
            draw.rgba.hash(&mut hasher);
            draw.mipmaps.hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}

fn build(
    inputs: &SceneInputs,
    session: &crate::fresh_city::Session<'_>,
    camera: CameraSample,
    retained: bool,
) -> (Scene, std::time::Duration) {
    let started = Instant::now();
    let scene = session
        .scene_with_style_data(
            &inputs.build_file,
            OriginalAssets {
                executable: &inputs.executable,
                directory: &inputs.directory,
                archive: &inputs.archive,
            },
            &inputs.suncols,
            Some(camera),
            true,
            Some(&inputs.style),
            retained.then(|| &*inputs.game_data),
        )
        .unwrap();
    (scene, started.elapsed())
}

#[test]
#[ignore = "requires original fresh scenario, developed save and graphics assets"]
fn retained_game_data_rebuild_matches_cold_rebuild_for_two_cities() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("SCENE_REBUILD");
            let inputs = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
            let camera = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            // A fresh city, then a different (saved, developed) city in the
            // same process: nothing from the first may leak into the second.
            let (_, fresh) = inputs
                .fresh_preview(
                    camera_producer_live_tests::setup(&inputs),
                    camera,
                    &mut SnapshotCache::default(),
                )
                .unwrap();
            let path = scratch.0.join("developed.sav");
            fs::copy(openmt2001::fixtures::path("DEVELOPED_2010_SAVE"), &path).unwrap();
            let (_, developed) = inputs
                .saved_preview(&path, camera, &mut SnapshotCache::default())
                .unwrap();
            for (label, session) in [("fresh", &fresh), ("developed", &developed), ("fresh again", &fresh)] {
                let (cold, cold_time) = build(&inputs, session, camera, false);
                let (warm, warm_time) = build(&inputs, session, camera, true);
                let (warm_again, _) = build(&inputs, session, camera, true);
                assert_eq!(cold.draws.len(), warm.draws.len(), "{label}");
                assert_eq!(fingerprint(&cold), fingerprint(&warm), "{label}");
                assert_eq!(fingerprint(&cold), fingerprint(&warm_again), "{label}");
                assert_eq!(cold.vertex_count, warm.vertex_count, "{label}");
                assert_eq!(cold.diagnostics, warm.diagnostics, "{label}");
                assert_eq!(
                    cold.inspection_buildings.len(),
                    warm.inspection_buildings.len(),
                    "{label}"
                );
                eprintln!(
                    "REBUILD {label}: scene assembly without retained store {cold_time:?}, with {warm_time:?} ({} draws)",
                    warm.draws.len()
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original fresh scenario, developed save and graphics assets"]
fn snapshot_rebuild_timing_by_trigger() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("SCENE_REBUILD_TIMING");
            let inputs = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
            let camera = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            let path = scratch.0.join("developed.sav");
            fs::copy(openmt2001::fixtures::path("DEVELOPED_2010_SAVE"), &path).unwrap();
            let mut cache = SnapshotCache::default();
            let (_, mut session) = inputs.saved_preview(&path, camera, &mut cache).unwrap();
            let time = |label: &str,
                        session: &mut crate::fresh_city::Session<'_>,
                        cache: &mut SnapshotCache| {
                let started = Instant::now();
                let loaded = inputs.inspect_fresh(session, camera, cache).unwrap();
                eprintln!(
                    "REBUILD developed {label}: snapshot {:?}, reuse_city={}",
                    started.elapsed(),
                    loaded.reuse_city
                );
                loaded.reuse_city
            };
            let business = session
                .world
                .buildings
                .iter()
                .position(|record| {
                    record[0x3f] != 0
                        && u32::from_le_bytes(record[0x1c..0x20].try_into().unwrap()) != u32::MAX
                })
                .unwrap();
            let linked = u32::from_le_bytes(
                session.world.buildings[business][0x1c..0x20]
                    .try_into()
                    .unwrap(),
            ) as usize;
            let slot = session
                .world
                .buildings
                .iter()
                .position(|record| record[0x3f] != 0)
                .unwrap();
            assert!(time("unchanged", &mut session, &mut cache));
            for cold in [true, false] {
                cache.cold_extraction = cold;
                let mode = if cold {
                    "BEFORE (cold extraction)"
                } else {
                    "AFTER (retained store)"
                };
                session.world.clock.calendar[0] = (session.world.clock.calendar[0] + 1) % 24;
                assert!(!time(
                    &format!("{mode} hour change"),
                    &mut session,
                    &mut cache
                ));
                session.world.buildings[slot][0x2d] ^= 1;
                assert!(!time(
                    &format!("{mode} building record change"),
                    &mut session,
                    &mut cache
                ));
                session.world.buildings[slot][0x2d] ^= 1;
                session.world.ledgers.businesses[linked][0x6c] ^= 1;
                assert!(!time(
                    &format!("{mode} business state change"),
                    &mut session,
                    &mut cache
                ));
                session.world.ledgers.businesses[linked][0x6c] ^= 1;
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

//! A scene rebuild that reuses the host's retained game-data store must draw
//! exactly what one that extracts the executable's data itself draws.
use super::*;
use std::hash::{Hash, Hasher};

fn fingerprint(scene: &Scene) -> Vec<u64> {
    fingerprint_with(scene, true)
}

/// `stars_count == false` leaves out the submitted-vertex count of the star
/// draw: a cold assembly submits all of them until its first `advance_daylight`
/// (the window runs one on every loaded snapshot) while a relit city already
/// holds the count for the hour, so that one word differs only before the
/// window's own update.
fn fingerprint_with(scene: &Scene, stars_count: bool) -> Vec<u64> {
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
            if stars_count || format!("{:?}", draw.mode) != "Stars" {
                draw.active_vertex_count().hash(&mut hasher);
            }
            if let Some(secondary) = &draw.secondary {
                for uv in &secondary.uv {
                    uv.map(f32::to_bits).hash(&mut hasher);
                }
                (secondary.diffuse_alpha, secondary.width, secondary.height).hash(&mut hasher);
                secondary.rgba.hash(&mut hasher);
                secondary.mipmaps.hash(&mut hasher);
            }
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
                cache.cold_static_assembly = cold;
                let mode = if cold {
                    "BEFORE (cold extraction)"
                } else {
                    "AFTER (retained store)"
                };
                session.world.clock.calendar[0] = (session.world.clock.calendar[0] + 1) % 24;
                // Since the hour relight, an hour change alone reuses the city.
                assert!(time(
                    &format!("{mode} hour change (relight)"),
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
                // Resynchronise the retained city with the restored records.
                time("restored records", &mut session, &mut cache);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

/// What the window does with a freshly loaded snapshot scene (loading.rs):
/// keep the previous scene's water/cloud motion, advance the environment and
/// the daylight to the snapshot's clock, then reframe to the camera.
fn as_window_shows(
    mut scene: Scene,
    previous: &Scene,
    hour: u32,
    counter: u32,
    tick: u32,
    camera: CameraSample,
) -> Vec<u64> {
    scene.retain_environment(previous).unwrap();
    scene.advance_environment(tick, camera.eye).unwrap();
    scene.advance_daylight(hour, counter, camera).unwrap();
    scene.reframe(camera).unwrap();
    fingerprint(&scene)
}

fn differing(a: &[u64], b: &[u64]) -> Vec<usize> {
    assert_eq!(a.len(), b.len(), "draw count");
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// Hour N reached by relighting the retained city must draw exactly what a
/// cold full rebuild at hour N draws, for every hour of the day in order
/// (dusk, night, dawn included), in a fresh city and in the developed save.
#[test]
#[ignore = "requires original fresh scenario, developed save and graphics assets"]
fn hour_relight_matches_cold_rebuild_through_a_day() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("HOUR_RELIGHT");
            let inputs = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
            let camera = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            let path = scratch.0.join("developed.sav");
            fs::copy(openmt2001::fixtures::path("DEVELOPED_2010_SAVE"), &path).unwrap();
            // `moved`: the retained city was built from another camera than the
            // later snapshots use (the window reframes every loaded scene).
            for (label, moved) in [
                ("fresh", false),
                ("developed", false),
                ("fresh, camera moved", true),
                ("developed, camera moved", true),
            ] {
                let first_camera = if moved {
                    CameraSample {
                        eye: [90., 140., -60.],
                        target: [10., 0., 30.],
                        ..camera
                    }
                } else {
                    camera
                };
                let mut warm_cache = SnapshotCache::default();
                let mut session = if label.starts_with("fresh") {
                    inputs
                        .fresh_preview(
                            camera_producer_live_tests::setup(&inputs),
                            camera,
                            &mut warm_cache,
                        )
                        .unwrap()
                        .1
                } else {
                    inputs.saved_preview(&path, camera, &mut warm_cache).unwrap().1
                };
                // The first build may have used another camera (saved view);
                // start the retained city from this test's camera.
                warm_cache.city = None;
                inputs
                    .inspect_fresh(&mut session, first_camera, &mut warm_cache)
                    .unwrap();
                let first = session.world.clock.hour();
                let mut previous = warm_cache.city.clone().unwrap();
                let (mut base_equal, mut shown_equal) = (0, 0);
                for step in 1..=24u32 {
                    let hour = (first + step) % 24;
                    session.world.clock.calendar[0] = hour;
                    let loaded = inputs
                        .inspect_fresh(&mut session, camera, &mut warm_cache)
                        .unwrap();
                    assert!(loaded.reuse_city, "{label} hour {hour} must reuse the city");
                    let relit = warm_cache.city.clone().unwrap();
                    let mut cold_cache = SnapshotCache::default();
                    inputs
                        .inspect_fresh(&mut session, camera, &mut cold_cache)
                        .unwrap();
                    let cold = cold_cache.city.clone().unwrap();
                    let counter = 137;
                    let tick = 77 + step;
                    let mut why = Vec::new();
                    let base = differing(
                        &fingerprint_with(&relit, false),
                        &fingerprint_with(&cold, false),
                    );
                    if base.is_empty() {
                        base_equal += 1;
                    } else {
                        why.push(format!("base differs in draws {base:?}"));
                    }
                    for frame in 0..2 {
                        let shown = differing(
                            &as_window_shows(
                                relit.clone(),
                                &previous,
                                hour,
                                counter + frame,
                                tick + frame,
                                camera,
                            ),
                            &as_window_shows(
                                cold.clone(),
                                &previous,
                                hour,
                                counter + frame,
                                tick + frame,
                                camera,
                            ),
                        );
                        if shown.is_empty() {
                            shown_equal += 1;
                        } else {
                            why.push(format!("shown frame {frame} differs in draws {shown:?}"));
                        }
                    }
                    eprintln!("HOUR {label} hour {hour}: {}", if why.is_empty() { "identical".into() } else { why.join("; ") });
                    previous = relit;
                }
                eprintln!("HOUR {label}: base identical {base_equal}/24, as shown identical {shown_equal}/48");
                assert_eq!(shown_equal, 48, "{label}: window-visible draws differ");
                if !moved {
                    assert_eq!(base_equal, 24, "{label}: retained base differs from a cold build");
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Static assembly caches (setup/board, FontPanels atlas, sky/star tables,
/// halo assets, scenery meshes) must produce bit-identical snapshots to a cold
/// rebuild across building-record, business-state, hour, era, and camera
/// reframe changes, while cutting building/business-change rebuild time.
#[test]
#[ignore = "requires original developed save and graphics assets"]
fn static_assembly_caches_rebuild_matches_cold_and_reduces_wall_time() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("STATIC_CACHE_REBUILD");
            let inputs = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
            let camera_a = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            let camera_b = CameraSample {
                eye: [95., 145., -75.],
                target: [10., 0., 20.],
                up: [0., 1., 0.],
                vertical_fov: 53.,
            };
            let path = scratch.0.join("developed.sav");
            fs::copy(openmt2001::fixtures::path("DEVELOPED_2010_SAVE"), &path).unwrap();

            let mut warm_cache = SnapshotCache::default();
            let (initial, mut session) = inputs
                .saved_preview(&path, camera_a, &mut warm_cache)
                .unwrap();
            let previous = initial.scene;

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

            let mut cold_cache = SnapshotCache {
                cold_static_assembly: true,
                ..Default::default()
            };
            // Prime cold_cache's non-assembly SnapshotCache resources (appearance,
            // static details, trees, actors, scaffolds, medallions) so the timing
            // isolates the five static assembly caches directly.
            inputs
                .inspect_fresh(&mut session, camera_a, &mut cold_cache)
                .unwrap();
            let stats_before = warm_cache.static_assembly.stats();

            for (label, hour, era, cam, mutate) in [
                (
                    "building change (day, era 2000)",
                    11u32,
                    2000u32,
                    camera_a,
                    0usize,
                ),
                (
                    "business change (night, era 1930)",
                    22u32,
                    1930u32,
                    camera_b,
                    1usize,
                ),
                (
                    "building change (dusk, era 1960)",
                    19u32,
                    1960u32,
                    camera_b,
                    0usize,
                ),
            ] {
                session.world.clock.calendar[0] = hour;
                session.world.clock.calendar[2] = era;
                if mutate == 0 {
                    session.world.buildings[slot][0x2d] ^= 1;
                } else {
                    session.world.ledgers.businesses[linked][0x6c] ^= 1;
                }

                let cold_started = Instant::now();
                let cold_loaded = inputs
                    .inspect_fresh(&mut session, cam, &mut cold_cache)
                    .unwrap();
                let cold_elapsed = cold_started.elapsed();
                assert!(!cold_loaded.reuse_city, "{label}: cold must rebuild");

                let warm_started = Instant::now();
                let warm_loaded = inputs
                    .inspect_fresh(&mut session, cam, &mut warm_cache)
                    .unwrap();
                let warm_elapsed = warm_started.elapsed();
                assert!(!warm_loaded.reuse_city, "{label}: warm must rebuild");

                let base_diff = differing(
                    &fingerprint(&cold_loaded.scene),
                    &fingerprint(&warm_loaded.scene),
                );
                assert!(
                    base_diff.is_empty(),
                    "{label}: cached rebuild differs from cold in draws {base_diff:?}"
                );
                let shown_diff = differing(
                    &as_window_shows(cold_loaded.scene, &previous, hour, 137, 99, camera_b),
                    &as_window_shows(warm_loaded.scene, &previous, hour, 137, 99, camera_b),
                );
                assert!(
                    shown_diff.is_empty(),
                    "{label}: post-reframe/daylight scene differs in draws {shown_diff:?}"
                );
                eprintln!(
                    "STATIC_CACHE_REBUILD {label}: cold={cold_elapsed:?} -> warm={warm_elapsed:?}"
                );
            }

            let stats_after = warm_cache.static_assembly.stats();
            assert_eq!(
                stats_after.setup_board_hits - stats_before.setup_board_hits,
                3,
                "setup/board cache must hit on all 3 rebuilds"
            );
            assert_eq!(
                stats_after.font_panels_hits - stats_before.font_panels_hits,
                3,
                "font_panels cache must hit on all 3 rebuilds"
            );
            assert_eq!(
                stats_after.sky_stars_hits - stats_before.sky_stars_hits,
                3,
                "sky/stars cache must hit on all 3 rebuilds"
            );
            assert_eq!(
                stats_after.halos_hits - stats_before.halos_hits,
                3,
                "halos cache must hit on all 3 rebuilds"
            );
            assert_eq!(
                stats_after.scenery_hits - stats_before.scenery_hits,
                3,
                "scenery cache must hit on all 3 rebuilds"
            );
            assert_eq!(
                stats_after.setup_board_misses, stats_before.setup_board_misses,
                "unexpected setup/board miss"
            );
            assert_eq!(
                stats_after.font_panels_misses, stats_before.font_panels_misses,
                "unexpected font_panels miss"
            );
            assert_eq!(
                stats_after.sky_stars_misses, stats_before.sky_stars_misses,
                "unexpected sky_stars miss"
            );
            assert_eq!(
                stats_after.halos_misses, stats_before.halos_misses,
                "unexpected halos miss"
            );
            assert_eq!(
                stats_after.scenery_misses, stats_before.scenery_misses,
                "unexpected scenery miss"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

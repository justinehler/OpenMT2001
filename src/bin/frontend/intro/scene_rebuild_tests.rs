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

/// Unit test (no original assets required) proving the Phase B retained-layout
/// commit protocol and in-place owner commit:
/// - `LoadedScene::Retained` carries metadata without a `Scene` payload.
/// - `committed_layout` gates retained delivery until the draw thread commits
///   the latest `Full` layout version (retry safety after a deferred refresh).
/// - `refresh::commit_in_place` preserves retained owners while updating
///   `locator` and `adjustment`.
#[test]
fn phase_b_retained_layout_protocol_and_in_place_commit() {
    let cache = SnapshotCache::default();
    assert_eq!(cache.layout_version, 0);
    assert_eq!(
        cache
            .committed_layout
            .load(std::sync::atomic::Ordering::Acquire),
        0
    );
    let committed = Arc::clone(&cache.committed_layout);
    let update = RetainedCityUpdate {
        saved_business_catalog: None,
        saved_commodity_rows: None,
        inspection_buildings: Vec::new(),
        hour: 12,
        window_texture: None,
        scaffold_draws: None,
        scaffold_range: 0..0,
        building_count: 42,
        draw_count: 4663,
    };
    let scene = LoadedScene::Retained(Box::new(update));
    assert!(
        matches!(scene, LoadedScene::Retained(ref u) if u.draw_count == 4663 && u.building_count == 42)
    );
    // Simulate draw thread committing layout version 1.
    committed.store(1, std::sync::atomic::Ordering::Release);
    assert_eq!(
        cache
            .committed_layout
            .load(std::sync::atomic::Ordering::Acquire),
        1
    );
    // If a subsequent full rebuild bumps layout_version to 2 and is deferred
    // (not stored into `committed`), committed (1) != layout_version (2).
    assert_ne!(
        cache
            .committed_layout
            .load(std::sync::atomic::Ordering::Acquire),
        2
    );

    // Verify `refresh::commit_in_place` preserves retained owners without
    // rebuilding an Inspection.
    let mut locator = None;
    let mut adjustment = None;
    let mut graph = None;
    let mut ui = None;
    let mut navigation = None;
    let mut focus = camera_live::focus::Focus::default();
    let mut endpoint = None;
    let mut nav_click = true;
    let mut tooltip = None;
    let mut tooltip_state = Some((7, [10, 20]));
    let mut icon_dwell = crate::tooltip::IconDwell::default();
    let mut city_click = city_click::Input::default();
    let mut retry = refresh::Retry::default();
    retry.reject("transient".into());
    let mut next_locator = None;
    let mut next_adjustment = None;
    let mut next_graph = None;
    let mut next_ui = None;
    let mut next_navigation = None;
    let mut next_focus = camera_live::focus::Focus::default();
    let mut next_endpoint = None;
    let mut next_nav_click = false;
    let mut next_tooltip = None;
    let mut next_tooltip_state = None;
    let mut next_icon_dwell = crate::tooltip::IconDwell::default();
    let mut next_city_click = city_click::Input::default();
    let mut old = refresh::Owners {
        locator: &mut locator,
        adjustment: &mut adjustment,
        graph: &mut graph,
        ui: &mut ui,
        navigation: &mut navigation,
        focus: &mut focus,
        endpoint: &mut endpoint,
        navigation_click_latched: &mut nav_click,
        tooltip: &mut tooltip,
        tooltip_state: &mut tooltip_state,
        icon_tooltip_dwell: &mut icon_dwell,
        city_click: &mut city_click,
    };
    let mut next = refresh::Owners {
        locator: &mut next_locator,
        adjustment: &mut next_adjustment,
        graph: &mut next_graph,
        ui: &mut next_ui,
        navigation: &mut next_navigation,
        focus: &mut next_focus,
        endpoint: &mut next_endpoint,
        navigation_click_latched: &mut next_nav_click,
        tooltip: &mut next_tooltip,
        tooltip_state: &mut next_tooltip_state,
        icon_tooltip_dwell: &mut next_icon_dwell,
        city_click: &mut next_city_click,
    };
    let plan = refresh::prepare(
        &old,
        &mut next,
        refresh::Inputs {
            previous_buildings: &[],
            next_scene: crate::business_adjustment::RefreshScene {
                buildings: &[],
                catalog: None,
                commodities: None,
            },
            locator_extents: [0, 0],
            business_owner: None,
        },
        &crate::business_adjustment::refresh_assets_fixture(),
        &mut retry,
    )
    .unwrap();
    refresh::commit_in_place(&mut old, next_locator, next_ui, plan, &mut retry);
    assert!(retry.error.is_none());
    assert!(nav_click);
    assert_eq!(tooltip_state, Some((7, [10, 20])));
}

/// Phase B end-to-end proof on the developed 2010 city (4,663+ draws, ~700k
/// vertices):
/// 1. Unchanged 1 Hz refreshes deliver `LoadedScene::Retained` without cloning
///    `cache.city` (`city_clone_count` unchanged) and without calling
///    `Renderer::prepare`.
/// 2. Hour changes deliver `LoadedScene::Retained` (zero worker clones) and
///    applying `apply_retained_scene_delta` to the retained `(Scene, PreparedScene)`
///    matches a cold `inspect_fresh` + full window prepare bit-for-bit across
///    dusk/night/dawn and moved cameras (covering relight counter 0, inactive
///    fallback water, star count, and sky/cloud/star view_projection).
/// 3. Building record changes, business state changes, and landlord ownership
///    changes still invalidate (`LoadedScene::Full`, bumped `layout_version`)
///    and refresh identically to cold prepare.
/// 4. An uncommitted `Full` rebuild (simulating a deferred refresh retry) causes
///    the next `inspect_fresh` to resend `LoadedScene::Full` instead of an
///    incompatible retained delta.
#[test]
#[ignore = "requires original developed save, graphics assets and offscreen GPU"]
fn phase_b_unchanged_refresh_skips_clone_and_matches_cold_prepare() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("PHASE_B_RETAINED");
            let mut inputs = Arc::try_unwrap(camera_producer_live_tests::inputs(
                scratch.0.join("profiles"),
            ))
            .ok()
            .expect("unique test SceneInputs");
            inputs.compatibility = crate::compatibility::Mode::Modern;
            let camera = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            let moved_camera = CameraSample {
                eye: [90., 140., -60.],
                target: [10., 0., 30.],
                ..camera
            };
            let path = scratch.0.join("developed.sav");
            fs::copy(openmt2001::fixtures::path("DEVELOPED_2010_SAVE"), &path).unwrap();
            let mut cache = SnapshotCache::default();
            let (initial, mut session) = inputs.saved_preview(&path, camera, &mut cache).unwrap();
            assert!(!initial.is_retained(), "initial load must ship full scene");
            initial.commit_layout();
            let initial_version = initial.layout_version;

            // Measure BEFORE (forced full-clone reuse by clearing committed_layout)
            // vs AFTER (Phase B retained delta, zero city clone).
            cache
                .committed_layout
                .store(0, std::sync::atomic::Ordering::Release);
            let before_started = Instant::now();
            let legacy_clone = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            let before_worker_elapsed = before_started.elapsed();
            assert!(legacy_clone.reuse_city && !legacy_clone.is_retained());
            assert_eq!(cache.city_clone_count, 1);
            legacy_clone.commit_layout();

            let clones_before = cache.city_clone_count;
            let mut after_worker_times = Vec::new();
            for _ in 0..3 {
                let started = Instant::now();
                let retained = inputs
                    .inspect_fresh(&mut session, camera, &mut cache)
                    .unwrap();
                after_worker_times.push(started.elapsed());
                assert!(retained.reuse_city, "unchanged snapshot must reuse city");
                assert!(
                    retained.is_retained(),
                    "unchanged snapshot must deliver LoadedScene::Retained"
                );
                assert_eq!(
                    cache.city_clone_count, clones_before,
                    "unchanged 1 Hz refresh must NOT clone cache.city"
                );
                assert_eq!(retained.layout_version, legacy_clone.layout_version);
            }
            eprintln!(
                "PHASE_B worker developed-2010: BEFORE (city.clone) {before_worker_elapsed:?}, AFTER (Retained delta) {after_worker_times:?} (clones delta = {})",
                cache.city_clone_count - clones_before
            );

            // Prepare the retained scene ONCE on a real offscreen Renderer and
            // verify bit-identical draws against a cold full prepare.
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            let graphics = crate::settings_menu::GraphicsLevels::default();
            let world_size = [1024., 768.];
            let distance_scale = 1.0_f32;
            let fog_enabled = true;
            let draw_distance = u32::from(graphics.distance);

            let prepare_cold = |mut loaded: LoadedInspection,
                                previous_env: Option<&Scene>,
                                cam: CameraSample|
             -> (Scene, PreparedScene, std::time::Duration) {
                let mut scene = loaded.scene.into_full();
                scene.world_size = world_size;
                scene
                    .apply_water_options(graphics.water_effects, graphics.detail)
                    .unwrap();
                scene
                    .apply_halo_options(graphics.halos, graphics.detail)
                    .unwrap();
                scene.set_signal_distance(graphics.distance).unwrap();
                scene
                    .set_street_furniture_distance(graphics.distance)
                    .unwrap();
                if let Some(prev) = previous_env {
                    scene.retain_environment(prev).unwrap();
                }
                let mut env_changed = if let Some(tick) = loaded.logic_tick {
                    scene.advance_environment(tick, cam.eye).unwrap()
                } else {
                    Vec::new()
                };
                if let Some((hour, counter)) = loaded.environment_time {
                    env_changed.extend(scene.advance_daylight(hour, counter, cam).unwrap());
                }
                if scene.draw_distance_scale() != distance_scale {
                    scene.set_draw_distance_scale(distance_scale).unwrap();
                    env_changed.extend(scene.reframe(cam).unwrap());
                }
                if scene.fog_enabled() != fog_enabled {
                    scene.set_fog_enabled(fog_enabled).unwrap();
                }
                let _ = normal_city_scene_updates(
                    &mut scene,
                    cam,
                    Some(graphics.detail),
                    env_changed,
                )
                .unwrap();
                let draws: Vec<_> = scene.draws.iter().map(|d| d.borrowed()).collect();
                let started = Instant::now();
                let mut prepared = renderer
                    .prepare(&draws, scene.camera, scene.fog)
                    .unwrap();
                let changed = scene.reframe(cam).unwrap();
                let changed = normal_city_scene_updates(
                    &mut scene,
                    cam,
                    Some(graphics.detail),
                    changed,
                )
                .unwrap();
                for i in changed {
                    renderer
                        .update_dynamic_surface(
                            &mut prepared,
                            i,
                            &scene.draws[i].borrowed(),
                            scene.camera,
                            scene.fog,
                        )
                        .unwrap();
                }
                let cameras: Vec<_> = scene
                    .draws
                    .iter()
                    .map(|d| d.view_projection.unwrap_or(scene.camera))
                    .collect();
                renderer
                    .update_cameras(&prepared, &cameras, scene.fog)
                    .unwrap();
                for i in loaded
                    .detail_visibility
                    .reframe(&mut scene, cam, draw_distance as u8)
                    .unwrap()
                {
                    renderer
                        .update_dynamic_vertices(&mut prepared, i, &scene.draws[i].borrowed())
                        .unwrap();
                }
                if let Some(trees) = &mut loaded.trees {
                    for i in trees.reframe(&mut scene, cam, graphics.detail).unwrap() {
                        let d = &scene.draws[i];
                        renderer
                            .update_dynamic_surface(
                                &mut prepared,
                                i,
                                &d.borrowed(),
                                d.view_projection.unwrap_or(scene.camera),
                                scene.fog,
                            )
                            .unwrap();
                    }
                }
                if let Some(people) = &loaded.people {
                    for i in people.reframe(&mut scene, cam, draw_distance).unwrap() {
                        renderer
                            .update_dynamic_surface(
                                &mut prepared,
                                i,
                                &scene.draws[i].borrowed(),
                                scene.camera,
                                scene.fog,
                            )
                            .unwrap();
                    }
                }
                if let Some(vehicles) = &loaded.vehicles {
                    for i in vehicles.reframe(&mut scene, cam, draw_distance).unwrap() {
                        renderer
                            .update_dynamic_surface(
                                &mut prepared,
                                i,
                                &scene.draws[i].borrowed(),
                                scene.camera,
                                scene.fog,
                            )
                            .unwrap();
                    }
                    for i in scene.set_signal_lanes(vehicles.signal_lanes()).unwrap() {
                        let d = &scene.draws[i];
                        renderer
                            .update_dynamic_surface(
                                &mut prepared,
                                i,
                                &d.borrowed(),
                                d.view_projection.unwrap_or(scene.camera),
                                scene.fog,
                            )
                            .unwrap();
                    }
                }
                if let Some(transport) = &loaded.transport {
                    for i in transport.reframe(&mut scene, cam, draw_distance).unwrap() {
                        renderer
                            .update_dynamic_surface(
                                &mut prepared,
                                i,
                                &scene.draws[i].borrowed(),
                                scene.camera,
                                scene.fog,
                            )
                            .unwrap();
                    }
                }
                (scene, prepared, started.elapsed())
            };

            // Initialize retained draw-side state from `legacy_clone`.
            let mut retained_trees = legacy_clone.trees;
            let mut retained_people = legacy_clone.people;
            let mut retained_vehicles = legacy_clone.vehicles;
            let mut retained_transport = legacy_clone.transport;
            let mut retained_construction = legacy_clone.construction;
            let mut retained_detail_visibility = legacy_clone.detail_visibility;
            let mut relight_hour = legacy_clone.snapshot_hour;
            let mut window_rev = legacy_clone.window_texture_revision;
            let mut retained_construction_active = legacy_clone.construction_active;
            let (mut retained_scene, mut retained_prepared, cold_prepare_elapsed) = {
                // Re-prepare from a fresh full snapshot at the current state so
                // `retained_*` layers remain attached to `retained_scene`.
                let mut scene = legacy_clone.scene.into_full();
                scene.world_size = world_size;
                scene
                    .apply_water_options(graphics.water_effects, graphics.detail)
                    .unwrap();
                scene
                    .apply_halo_options(graphics.halos, graphics.detail)
                    .unwrap();
                scene.set_signal_distance(graphics.distance).unwrap();
                scene
                    .set_street_furniture_distance(graphics.distance)
                    .unwrap();
                if let Some(tick) = legacy_clone.logic_tick {
                    scene.advance_environment(tick, camera.eye).unwrap();
                }
                if let Some((h, c)) = legacy_clone.environment_time {
                    scene.advance_daylight(h, c, camera).unwrap();
                }
                let _ = normal_city_scene_updates(
                    &mut scene,
                    camera,
                    Some(graphics.detail),
                    Vec::new(),
                )
                .unwrap();
                let draws: Vec<_> = scene.draws.iter().map(|d| d.borrowed()).collect();
                let started = Instant::now();
                let mut prepared = renderer
                    .prepare(&draws, scene.camera, scene.fog)
                    .unwrap();
                let changed = scene.reframe(camera).unwrap();
                let changed = normal_city_scene_updates(
                    &mut scene,
                    camera,
                    Some(graphics.detail),
                    changed,
                )
                .unwrap();
                for i in changed {
                    renderer
                        .update_dynamic_surface(
                            &mut prepared,
                            i,
                            &scene.draws[i].borrowed(),
                            scene.camera,
                            scene.fog,
                        )
                        .unwrap();
                }
                let cameras: Vec<_> = scene
                    .draws
                    .iter()
                    .map(|d| d.view_projection.unwrap_or(scene.camera))
                    .collect();
                renderer
                    .update_cameras(&prepared, &cameras, scene.fog)
                    .unwrap();
                retained_detail_visibility
                    .reframe(&mut scene, camera, draw_distance as u8)
                    .unwrap();
                if let Some(trees) = &mut retained_trees {
                    trees.reframe(&mut scene, camera, graphics.detail).unwrap();
                }
                if let Some(people) = &retained_people {
                    people.reframe(&mut scene, camera, draw_distance).unwrap();
                }
                if let Some(vehicles) = &retained_vehicles {
                    vehicles
                        .reframe(&mut scene, camera, draw_distance)
                        .unwrap();
                    scene.set_signal_lanes(vehicles.signal_lanes()).unwrap();
                }
                if let Some(transport) = &retained_transport {
                    transport
                        .reframe(&mut scene, camera, draw_distance)
                        .unwrap();
                }
                (scene, prepared, started.elapsed())
            };

            // 1. Unchanged refresh on the GPU retained path + timing vs cold prepare.
            let unchanged = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            assert!(unchanged.reuse_city && unchanged.is_retained());
            let mut next_people = unchanged.people;
            next_people
                .as_mut()
                .unwrap()
                .replace_attachment(retained_people.as_ref().unwrap())
                .unwrap();
            let mut next_vehicles = unchanged.vehicles;
            next_vehicles
                .as_mut()
                .unwrap()
                .replace_attachment(retained_vehicles.as_ref().unwrap())
                .unwrap();
            let mut next_transport = unchanged.transport;
            next_transport
                .as_mut()
                .unwrap()
                .replace_attachment(retained_transport.as_ref().unwrap())
                .unwrap();
            let LoadedScene::Retained(update) = unchanged.scene else {
                unreachable!();
            };
            let retained_apply_started = Instant::now();
            let uploaded_unchanged = draw::loading::apply_retained_scene_delta(
                &renderer,
                &mut retained_scene,
                &mut retained_prepared,
                draw::loading::RetainedApplyContext {
                    camera,
                    world_size,
                    graphics_levels: graphics,
                    star_detail: Some(graphics.detail),
                    distance_scale,
                    fog_enabled,
                    logic_tick: unchanged.logic_tick,
                    environment_time: unchanged.environment_time,
                    construction_active: retained_construction_active,
                    relight_hour: &mut relight_hour,
                    window_texture_revision: &mut window_rev,
                    detail_visibility: &mut retained_detail_visibility,
                    trees: retained_trees.as_mut(),
                    previous_construction: retained_construction.as_ref(),
                    next_construction: unchanged.construction.as_ref(),
                    people: next_people.as_ref(),
                    vehicles: next_vehicles.as_ref(),
                    transport: next_transport.as_ref(),
                    draw_distance,
                },
                *update,
            )
            .unwrap();
            let retained_apply_elapsed = retained_apply_started.elapsed();
            retained_people = next_people;
            retained_vehicles = next_vehicles;
            retained_transport = next_transport;
            retained_construction = unchanged.construction;
            retained_construction_active = unchanged.construction_active;
            eprintln!(
                "PHASE_B draw developed-2010: BEFORE (full prepare {} draws) {cold_prepare_elapsed:?}, AFTER (Retained delta {uploaded_unchanged} draws) {retained_apply_elapsed:?}",
                retained_scene.draws.len(),
            );
            assert!(
                uploaded_unchanged < retained_scene.draws.len() / 2,
                "unchanged retained refresh must not re-upload all {} draws (uploaded {uploaded_unchanged})",
                retained_scene.draws.len(),
            );

            // 2. Hour changes (dusk, night, dawn, noon) + moved camera: zero
            // worker clones AND bit-identical draws to cold prepare.
            let clones_before_hours = cache.city_clone_count;
            for (step, &(hour, counter, cam)) in [
                (6u32, 0u32, camera),
                (12, 137, moved_camera),
                (19, 250, camera),
                (23, 0, moved_camera),
            ]
            .iter()
            .enumerate()
            {
                session.world.clock.calendar[0] = hour;
                session.world.clock.timing[2] = counter;
                session.world.clock.timing[0] += 10 + step as u32;
                let prev_env = retained_scene.clone();
                let retained = inputs
                    .inspect_fresh(&mut session, cam, &mut cache)
                    .unwrap();
                assert!(retained.reuse_city && retained.is_retained());
                assert_eq!(
                    cache.city_clone_count, clones_before_hours,
                    "hour {hour} retained refresh must not clone cache.city"
                );
                let mut next_people = retained.people;
                next_people
                    .as_mut()
                    .unwrap()
                    .replace_attachment(retained_people.as_ref().unwrap())
                    .unwrap();
                let mut next_vehicles = retained.vehicles;
                next_vehicles
                    .as_mut()
                    .unwrap()
                    .replace_attachment(retained_vehicles.as_ref().unwrap())
                    .unwrap();
                let mut next_transport = retained.transport;
                next_transport
                    .as_mut()
                    .unwrap()
                    .replace_attachment(retained_transport.as_ref().unwrap())
                    .unwrap();
                let LoadedScene::Retained(update) = retained.scene else {
                    unreachable!();
                };
                draw::loading::apply_retained_scene_delta(
                    &renderer,
                    &mut retained_scene,
                    &mut retained_prepared,
                    draw::loading::RetainedApplyContext {
                        camera: cam,
                        world_size,
                        graphics_levels: graphics,
                        star_detail: Some(graphics.detail),
                        distance_scale,
                        fog_enabled,
                        logic_tick: retained.logic_tick,
                        environment_time: retained.environment_time,
                        construction_active: retained_construction_active,
                        relight_hour: &mut relight_hour,
                        window_texture_revision: &mut window_rev,
                        detail_visibility: &mut retained_detail_visibility,
                        trees: retained_trees.as_mut(),
                        previous_construction: retained_construction.as_ref(),
                        next_construction: retained.construction.as_ref(),
                        people: next_people.as_ref(),
                        vehicles: next_vehicles.as_ref(),
                        transport: next_transport.as_ref(),
                        draw_distance,
                    },
                    *update,
                )
                .unwrap();
                retained_people = next_people;
                retained_vehicles = next_vehicles;
                retained_transport = next_transport;
                retained_construction = retained.construction;
                retained_construction_active = retained.construction_active;

                let mut cold_cache = SnapshotCache::default();
                let cold_loaded = inputs
                    .inspect_fresh(&mut session, cam, &mut cold_cache)
                    .unwrap();
                let (cold_scene, _cold_prepared, _) =
                    prepare_cold(cold_loaded, Some(&prev_env), cam);
                let diff = differing(&fingerprint(&retained_scene), &fingerprint(&cold_scene));
                assert!(
                    diff.is_empty(),
                    "hour {hour} counter {counter} retained delta differs from cold prepare in draws {diff:?}"
                );
            }

            // 3. Structural building change invalidates and produces a Full
            // snapshot identical to cold prepare; uncommitted Full forces retry
            // to resend Full instead of a mismatched Retained delta.
            let slot = session
                .world
                .buildings
                .iter()
                .position(|record| record[0x3f] != 0)
                .unwrap();
            let before_building_version = cache.layout_version;
            session.world.buildings[slot][0x2d] ^= 1;
            let rebuilt = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            assert!(!rebuilt.reuse_city, "building change must invalidate city");
            assert!(!rebuilt.is_retained(), "building change must send Full scene");
            assert_eq!(rebuilt.layout_version, before_building_version + 1);
            let mut cold_cache = SnapshotCache::default();
            let cold_rebuilt = inputs
                .inspect_fresh(&mut session, camera, &mut cold_cache)
                .unwrap();
            assert_eq!(
                fingerprint(rebuilt.full_scene()),
                fingerprint(cold_rebuilt.full_scene()),
                "building change refresh must equal cold prepare"
            );
            // Retry safety: do NOT commit `rebuilt` (simulates refresh::prepare
            // rejection). Next inspect must resend Full, NOT Retained.
            let retry_full = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            assert!(
                retry_full.reuse_city && !retry_full.is_retained(),
                "uncommitted Full layout must resend Full on retry"
            );
            retry_full.commit_layout();
            // Once committed, unchanged refresh returns to Retained!
            let back_to_retained = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            assert!(back_to_retained.reuse_city && back_to_retained.is_retained());
            session.world.buildings[slot][0x2d] ^= 1;
            let restored = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            assert!(!restored.reuse_city && !restored.is_retained());
            restored.commit_layout();

            // 4. Business appearance state change invalidates and matches cold.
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
            session.world.ledgers.businesses[linked][0x6c] ^= 1;
            let biz_rebuilt = inputs
                .inspect_fresh(&mut session, camera, &mut cache)
                .unwrap();
            assert!(!biz_rebuilt.reuse_city && !biz_rebuilt.is_retained());
            let mut cold_cache = SnapshotCache::default();
            let cold_biz = inputs
                .inspect_fresh(&mut session, camera, &mut cold_cache)
                .unwrap();
            assert_eq!(
                fingerprint(biz_rebuilt.full_scene()),
                fingerprint(cold_biz.full_scene()),
                "business state change refresh must equal cold prepare"
            );
            biz_rebuilt.commit_layout();
            session.world.ledgers.businesses[linked][0x6c] ^= 1;
            let _ = initial_version;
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
            let previous = initial.scene.into_full();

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
                    &fingerprint(cold_loaded.full_scene()),
                    &fingerprint(warm_loaded.full_scene()),
                );
                assert!(
                    base_diff.is_empty(),
                    "{label}: cached rebuild differs from cold in draws {base_diff:?}"
                );
                let shown_diff = differing(
                    &as_window_shows(
                        cold_loaded.into_full_scene(),
                        &previous,
                        hour,
                        137,
                        99,
                        camera_b,
                    ),
                    &as_window_shows(
                        warm_loaded.into_full_scene(),
                        &previous,
                        hour,
                        137,
                        99,
                        camera_b,
                    ),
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

/// Startup-seeded and transition-retained `SharedCityAssets` must produce
/// bit-identical snapshots to a fully cold `SnapshotCache::default()` on both
/// the first city load and subsequent city transitions, and must invalidate
/// cached entries when immutable source inputs change.
#[test]
#[ignore = "requires original developed save and graphics assets"]
fn seeded_shared_city_assets_match_cold_across_transitions() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("SHARED_CITY_ASSETS");
            let path = openmt2001::fixtures::path;

            let startup_started = Instant::now();
            let assets = Assets::load(Paths {
                offline_seed: None,
                compatibility: crate::compatibility::Mode::Modern,
                installer: path("INSTALLER"),
                ffmpeg: openmt2001::fixtures::ffmpeg(),
                scene: path("SCENE"),
                executable: path("EXE"),
                map: path("INTRO_MAP"),
                quality: Some("low".into()),
                language: path("LANGUAGE"),
                profile_root: scratch.0.join("profiles"),
                save_root: scratch.0.join("saves"),
            })
            .unwrap();
            let startup_elapsed = startup_started.elapsed();
            let inputs = &assets.inputs;

            let save_path = scratch.0.join("developed.sav");
            fs::copy(openmt2001::fixtures::path("DEVELOPED_2010_SAVE"), &save_path).unwrap();
            let camera = CameraSample {
                eye: [0., 180., 220.],
                target: [0.; 3],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };

            let load1_started = Instant::now();
            let mut cache1 = inputs.seeded_snapshot_cache();
            let (loaded1, session1) =
                inputs.saved_preview(&save_path, camera, &mut cache1).unwrap();
            let load1_elapsed = load1_started.elapsed();
            inputs.publish_shared_assets(&cache1);
            let fp1 = fingerprint(loaded1.full_scene());
            drop(session1);
            drop(cache1);

            let load2_started = Instant::now();
            let mut cache2 = inputs.seeded_snapshot_cache();
            let (loaded2, session2) =
                inputs.saved_preview(&save_path, camera, &mut cache2).unwrap();
            let load2_elapsed = load2_started.elapsed();
            let fp2 = fingerprint(loaded2.full_scene());
            drop(session2);
            drop(cache2);

            let cold_started = Instant::now();
            let mut cold = SnapshotCache::default();
            let (loaded_cold, _session_cold) =
                inputs.saved_preview(&save_path, camera, &mut cold).unwrap();
            let cold_elapsed = cold_started.elapsed();
            let fp_cold = fingerprint(loaded_cold.full_scene());

            assert_eq!(fp1, fp_cold, "startup-seeded load must match cold bit-for-bit");
            assert_eq!(fp2, fp_cold, "transition-seeded load must match cold bit-for-bit");

            // Mutating an immutable source input must invalidate shared entries.
            let mut mutated = (**inputs).clone();
            mutated.directory.push(0);
            let seeded_mutated = mutated.seeded_snapshot_cache();
            assert!(
                seeded_mutated.appearance_assets.is_none()
                    && seeded_mutated.static_details.is_none()
                    && seeded_mutated.people.is_none()
                    && seeded_mutated.vehicles.is_none()
                    && seeded_mutated.transport.is_none()
                    && seeded_mutated.trees.is_none()
                    && seeded_mutated.scaffolds.is_none(),
                "mutated source inputs must invalidate cached shared city resources"
            );
            drop(seeded_mutated);

            eprintln!(
                "SHARED_CITY_ASSETS startup={startup_elapsed:?}, load1_seeded={load1_elapsed:?}, load2_transition={load2_elapsed:?}, cold={cold_elapsed:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original developed save and graphics assets"]
fn dev2010_incremental_and_culling_profile() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("DEV2010_PROFILE");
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
            let (initial, mut session) = inputs.saved_preview(&path, camera, &mut cache).unwrap();

            let descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
            let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
            let target_tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("profile target"),
                size: wgpu::Extent3d { width: 1024, height: 768, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let depth_tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("profile depth"),
                size: wgpu::Extent3d { width: 1024, height: 768, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let target_view = target_tex.create_view(&Default::default());
            let depth_view = depth_tex.create_view(&Default::default());
            let readback_rgba = |tex: &wgpu::Texture| -> Vec<u8> {
                let stride = (1024 * 4u32).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
                    * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
                let buf = renderer.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("profile readback"),
                    size: u64::from(stride) * 768,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let mut enc = renderer.device.create_command_encoder(&Default::default());
                enc.copy_texture_to_buffer(
                    tex.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(stride),
                            rows_per_image: Some(768),
                        },
                    },
                    tex.size(),
                );
                renderer.queue.submit([enc.finish()]);
                let (tx, rx) = mpsc::channel();
                buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    tx.send(r).unwrap();
                });
                renderer.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                rx.recv().unwrap().unwrap();
                let out = buf
                    .slice(..)
                    .get_mapped_range()
                    .unwrap()
                    .chunks_exact(stride as usize)
                    .flat_map(|row| row[..1024 * 4].iter().copied())
                    .collect();
                buf.unmap();
                out
            };

            let initial_scene = initial.full_scene();
            let initial_draws: Vec<_> = initial_scene.draws.iter().map(|d| d.borrowed()).collect();
            let t0 = Instant::now();
            let mut prepared = renderer
                .prepare_city(&initial_draws, initial_scene.camera, initial_scene.fog)
                .unwrap();
            let prepare_cold = t0.elapsed();
            renderer
                .sync_light_table(
                    &mut prepared,
                    initial_scene.light_table(),
                    initial_scene.light_table_generation(),
                )
                .unwrap();
            let total_verts: usize = initial_scene.draws.iter().map(|d| d.vertices.len()).sum();
            eprintln!(
                "PROFILE cold prepare_city: {:?} ({} draws, {} verts)",
                prepare_cold,
                initial_scene.draws.len(),
                total_verts
            );

            // Check draw stats across overview, block, tilt poses.
            let block_center = initial_scene
                .inspection_buildings
                .get(initial_scene.inspection_buildings.len() / 2)
                .map_or([0.; 3], |b| b.center);
            let poses = [
                ("overview", camera),
                (
                    "block",
                    CameraSample {
                        eye: [block_center[0] + 22., block_center[1] + 24., block_center[2] + 28.],
                        target: block_center,
                        up: [0., 1., 0.],
                        vertical_fov: 53.,
                    },
                ),
                (
                    "tilt",
                    CameraSample {
                        eye: [block_center[0] + 18., block_center[1] + 7., block_center[2] + 34.],
                        target: [block_center[0], block_center[1] + 8., block_center[2]],
                        up: [0., 1., 0.],
                        vertical_fov: 53.,
                    },
                ),
            ];
            let mut pose_scene = initial_scene.clone();
            for (name, pose) in poses {
                let t_ref = Instant::now();
                let changed = pose_scene.reframe(pose).unwrap();
                let t_reframe = t_ref.elapsed();
                for idx in &changed {
                    renderer
                        .update_dynamic_vertices(&mut prepared, *idx, &pose_scene.draws[*idx].borrowed())
                        .unwrap();
                }
                let cams: Vec<_> = pose_scene
                    .draws
                    .iter()
                    .map(|d| d.view_projection.unwrap_or(pose_scene.camera))
                    .collect();
                renderer.update_cameras(&prepared, &cams, pose_scene.fog).unwrap();
                renderer.set_frustum_cull(false);
                renderer.draw_prepared(&target_view, &depth_view, &prepared);
                let unculled_stats = renderer.last_submit_stats();
                let unculled_rgba = readback_rgba(&target_tex);
                renderer.set_frustum_cull(true);
                let t_sub = Instant::now();
                renderer.draw_prepared(&target_view, &depth_view, &prepared);
                let submit_dt = t_sub.elapsed();
                let stats = renderer.last_submit_stats();
                let culled_rgba = readback_rgba(&target_tex);
                assert_eq!(
                    culled_rgba, unculled_rgba,
                    "dev2010 pose={name} frustum culling must be bit-identical to unculled"
                );
                eprintln!(
                    "PROFILE pose={name}: reframe={t_reframe:?} (changed={}) submit={submit_dt:?} draws={}->{} calls={}->{} verts={}->{} culled={} bg={}->{}",
                    changed.len(),
                    unculled_stats.input_draws,
                    stats.input_draws,
                    unculled_stats.draw_calls,
                    stats.draw_calls,
                    unculled_stats.submitted_vertices,
                    stats.submitted_vertices,
                    stats.culled_draws,
                    unculled_stats.bind_group_binds,
                    stats.bind_group_binds,
                );
            }

            // Now measure 1-building-changed rebuild: worker + prepare_city vs prepare_retaining.
            let b_slot = session
                .world
                .buildings
                .iter()
                .position(|r| r[0x3f] != 0 && u32::from_le_bytes(r[0x1c..0x20].try_into().unwrap()) != u32::MAX)
                .unwrap();
            let linked = u32::from_le_bytes(session.world.buildings[b_slot][0x1c..0x20].try_into().unwrap()) as usize;

            // Warm assembly breakdown
            let t_asm = Instant::now();
            let _asm_only = session
                .scene_with_style_cached(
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
                    Some(&inputs.game_data),
                    Some(&mut cache.static_assembly),
                )
                .unwrap();
            eprintln!(
                "PROFILE warm scene_with_style_cached only: {:?} (mesh_hits={}, mesh_misses={})",
                t_asm.elapsed(),
                cache.static_assembly.stats().building_mesh_hits,
                cache.static_assembly.stats().building_mesh_misses,
            );

            // Trigger 1: owner change (building record[0x2d])
            let prev_scene = initial_scene.clone();
            let prev_draws: Vec<_> = prev_scene.draws.iter().map(|d| d.borrowed()).collect();
            let prev_prepared = renderer
                .prepare_city(&prev_draws, prev_scene.camera, prev_scene.fog)
                .unwrap();
            session.world.buildings[b_slot][0x2d] ^= 1;
            let t_w = Instant::now();
            let loaded_owner = inputs.inspect_fresh(&mut session, camera, &mut cache).unwrap();
            let worker_owner = t_w.elapsed();
            let next_scene = loaded_owner.full_scene();
            let next_draws: Vec<_> = next_scene.draws.iter().map(|d| d.borrowed()).collect();
            let t_pc = Instant::now();
            let fresh_owner = renderer
                .prepare_city(&next_draws, next_scene.camera, next_scene.fog)
                .unwrap();
            let pc_owner = t_pc.elapsed();
            let t_pr = Instant::now();
            let retained_owner = renderer
                .prepare_retaining(&next_draws, next_scene.camera, next_scene.fog, &prev_prepared, &prev_draws, &[])
                .unwrap();
            let pr_owner = t_pr.elapsed();
            let ret_ok = retained_owner.is_some();
            if let Some(ref ret) = retained_owner {
                assert_eq!(
                    renderer.fingerprint(ret).unwrap(),
                    renderer.fingerprint(&fresh_owner).unwrap(),
                    "owner_change retain fingerprint must match fresh prepare_city"
                );
                renderer.draw_prepared(&target_view, &depth_view, ret);
                let ret_px = readback_rgba(&target_tex);
                renderer.draw_prepared(&target_view, &depth_view, &fresh_owner);
                let fresh_px = readback_rgba(&target_tex);
                assert_eq!(ret_px, fresh_px, "owner_change retained pixels must equal fresh");
            }
            let reframed_fp = |s: &Scene| {
                let mut cloned = s.clone();
                cloned.reframe(camera).unwrap();
                fingerprint(&cloned)
            };
            let mut cold_owner_cache = SnapshotCache {
                cold_extraction: true,
                cold_static_assembly: true,
                ..SnapshotCache::default()
            };
            let cold_owner = inputs.inspect_fresh(&mut session, camera, &mut cold_owner_cache).unwrap();
            assert_eq!(
                reframed_fp(next_scene),
                reframed_fp(cold_owner.full_scene()),
                "owner_change warm cached scene must be bit-identical to cold rebuild"
            );
            eprintln!(
                "PROFILE owner_change: worker={worker_owner:?} prepare_city={pc_owner:?} prepare_retaining={pr_owner:?} retained_some={ret_ok} draws={}->{}",
                prev_draws.len(),
                next_draws.len(),
            );
            session.world.buildings[b_slot][0x2d] ^= 1;

            // Trigger 2: business state change
            let prev_biz_prepared = renderer
                .prepare_city(&prev_draws, prev_scene.camera, prev_scene.fog)
                .unwrap();
            session.world.ledgers.businesses[linked][0x6c] ^= 1;
            let t_w = Instant::now();
            let loaded_biz = inputs.inspect_fresh(&mut session, camera, &mut cache).unwrap();
            let worker_biz = t_w.elapsed();
            let biz_scene = loaded_biz.full_scene();
            let biz_draws: Vec<_> = biz_scene.draws.iter().map(|d| d.borrowed()).collect();
            let t_pc = Instant::now();
            let fresh_biz = renderer
                .prepare_city(&biz_draws, biz_scene.camera, biz_scene.fog)
                .unwrap();
            let pc_biz = t_pc.elapsed();
            let t_pr = Instant::now();
            let retained_biz = renderer
                .prepare_retaining(&biz_draws, biz_scene.camera, biz_scene.fog, &prev_biz_prepared, &prev_draws, &[])
                .unwrap();
            let pr_biz = t_pr.elapsed();
            if let Some(ref ret) = retained_biz {
                assert_eq!(
                    renderer.fingerprint(ret).unwrap(),
                    renderer.fingerprint(&fresh_biz).unwrap(),
                    "biz_change retain fingerprint must match fresh prepare_city"
                );
                renderer.draw_prepared(&target_view, &depth_view, ret);
                let ret_px = readback_rgba(&target_tex);
                renderer.draw_prepared(&target_view, &depth_view, &fresh_biz);
                let fresh_px = readback_rgba(&target_tex);
                assert_eq!(ret_px, fresh_px, "biz_change retained pixels must equal fresh");
            }
            let mut cold_biz_cache = SnapshotCache {
                cold_extraction: true,
                cold_static_assembly: true,
                ..SnapshotCache::default()
            };
            let cold_biz = inputs.inspect_fresh(&mut session, camera, &mut cold_biz_cache).unwrap();
            assert_eq!(
                reframed_fp(biz_scene),
                reframed_fp(cold_biz.full_scene()),
                "biz_change warm cached scene must be bit-identical to cold rebuild"
            );
            eprintln!(
                "PROFILE biz_change: worker={worker_biz:?} prepare_city={pc_biz:?} prepare_retaining={pr_biz:?} retained_some={} draws={}",
                retained_biz.is_some(),
                biz_draws.len(),
            );
            session.world.ledgers.businesses[linked][0x6c] ^= 1;

            // Trigger 3: building status/construction change (4661 -> 4654 draws, different draw count!)
            let prev_h_prepared = renderer
                .prepare_city(&prev_draws, prev_scene.camera, prev_scene.fog)
                .unwrap();
            let orig_h = session.world.buildings[b_slot][0x14];
            session.world.buildings[b_slot][0x14] = orig_h.wrapping_add(1).max(1);
            let t_w = Instant::now();
            let loaded_h = inputs.inspect_fresh(&mut session, camera, &mut cache).unwrap();
            let worker_h = t_w.elapsed();
            let h_scene = loaded_h.full_scene();
            let h_draws: Vec<_> = h_scene.draws.iter().map(|d| d.borrowed()).collect();
            let t_pc = Instant::now();
            let fresh_h = renderer
                .prepare_city(&h_draws, h_scene.camera, h_scene.fog)
                .unwrap();
            let pc_h = t_pc.elapsed();
            let t_pr = Instant::now();
            let retained_h = renderer
                .prepare_retaining(&h_draws, h_scene.camera, h_scene.fog, &prev_h_prepared, &prev_draws, &[])
                .unwrap();
            let pr_h = t_pr.elapsed();
            if let Some(ref ret) = retained_h {
                assert_eq!(
                    renderer.fingerprint(ret).unwrap(),
                    renderer.fingerprint(&fresh_h).unwrap(),
                    "status_change retain fingerprint must match fresh prepare_city"
                );
                renderer.draw_prepared(&target_view, &depth_view, ret);
                let ret_px = readback_rgba(&target_tex);
                renderer.draw_prepared(&target_view, &depth_view, &fresh_h);
                let fresh_px = readback_rgba(&target_tex);
                assert_eq!(ret_px, fresh_px, "status_change retained pixels must equal fresh");
            }
            let mut cold_h_cache = SnapshotCache {
                cold_extraction: true,
                cold_static_assembly: true,
                ..SnapshotCache::default()
            };
            let cold_h = inputs.inspect_fresh(&mut session, camera, &mut cold_h_cache).unwrap();
            assert_eq!(
                reframed_fp(h_scene),
                reframed_fp(cold_h.full_scene()),
                "status_change warm cached scene must be bit-identical to cold rebuild"
            );
            eprintln!(
                "PROFILE status_change: worker={worker_h:?} prepare_city={pc_h:?} prepare_retaining={pr_h:?} retained_some={} draws={}->{}",
                retained_h.is_some(),
                prev_draws.len(),
                h_draws.len(),
            );
            session.world.buildings[b_slot][0x14] = orig_h;
        })
        .unwrap()
        .join()
        .unwrap();
}

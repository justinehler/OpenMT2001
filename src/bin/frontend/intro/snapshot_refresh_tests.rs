//! Snapshot upload parity with the real saved-session actor layers and ticks.
use super::*;
use openmt2001::render::snapshot_refresh_tests::{assert_same, capture};

#[test]
#[ignore = "requires developed-city assets and a GPU; complete snapshot upload parity"]
fn developed_city_snapshot_uploads_match_fresh_preparation() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}

fn run() {
    let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let exe_path = openmt2001::fixtures::path("EXE");
    let language = exe_path
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let map = openmt2001::fixtures::path("MAP");
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let inputs = SceneInputs {
        game_data: test_game_data(&executable),
        capabilities: openmt2001::executable::notice::Report::current(),
        process_runtime: None,
        compatibility: crate::compatibility::Mode::StrictV14,
        style: super::tests::test_board_style(&executable),
        time_runtime: Default::default(),
        profile_root: openmt2001::fixtures::scratch("snapshot-refresh-profile"),
        character_names: crate::fresh_city::character_names(
            &openmt2001::pe::PeImage::parse(&executable).unwrap(),
            &language,
        )
        .unwrap(),
        installer: parameter.parent().unwrap().parent().unwrap().to_path_buf(),
        language,
        maps: map.parent().unwrap().to_path_buf(),
        build_file: read("BUILD_FILE"),
        executable,
        directory: read("ARCHIVE_DIR"),
        archive: read("ARCHIVE_BIN"),
        suncols: read("SUNCOLS"),
    };
    let cameras = [
        ([600., 400., 600.], [0.; 3]),
        ([-250., 150., 100.], [0.; 3]),
        ([100., 80., -200.], [0.; 3]),
    ]
    .map(|(eye, target)| CameraSample {
        eye,
        target,
        up: [0., 1., 0.],
        vertical_fov: 45.,
    });
    let mut cache = SnapshotCache::default();
    let (_, mut session) = inputs
        .saved_preview(
            &openmt2001::fixtures::path("DEVELOPED_2010_SAVE"),
            cameras[0],
            &mut cache,
        )
        .unwrap();
    let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
    let board = inputs.styled_board(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&inputs.build_file).unwrap();
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    eprintln!("FRONTEND_SNAPSHOT adapter={}", renderer.adapter_name);
    let mut prepared = PreparedScene::default();
    let mut previous_scene: Option<Scene> = None;
    for hour in [9, 21] {
        for (camera_index, camera) in cameras.into_iter().enumerate() {
            let mut host = crate::live_host::Host::new(camera.eye);
            host.running = true;
            host.restore_player_pause(&session.world.pause);
            for (step, counter) in [100, 100, 140, 140].into_iter().enumerate() {
                if step == 3 {
                    if host.player_paused() {
                        host.toggle_player_pause(
                            &mut session.world.pause,
                            &mut session.hooks.timers,
                            |_, _| Ok(()),
                        )
                        .unwrap();
                    }
                    let before = session.world.clock.timing[0];
                    host.tick(&mut session, &assets);
                    assert!(host.failure.is_none(), "{:?}", host.failure);
                    assert_eq!(
                        session.world.clock.timing[0],
                        before + 1,
                        "real simulation tick"
                    );
                }
                let loaded = inputs
                    .inspect_fresh(&mut session, camera, &mut cache)
                    .unwrap();
                assert!(
                    loaded.trees.is_some()
                        && loaded.people.is_some()
                        && loaded.vehicles.is_some()
                        && loaded.transport.is_some()
                );
                let mut scene = loaded.scene;
                scene
                    .advance_environment(session.world.clock.timing[0], camera.eye)
                    .unwrap();
                scene.advance_daylight(hour, counter, camera).unwrap();
                scene.reframe(camera).unwrap();
                let draws = scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>();
                let previous_draws = previous_scene
                    .as_ref()
                    .map(|s| s.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>())
                    .unwrap_or_default();
                renderer
                    .refresh_prepared_from(
                        &mut prepared,
                        &previous_draws,
                        &draws,
                        scene.camera,
                        scene.fog,
                    )
                    .unwrap();
                let fresh = renderer.prepare(&draws, scene.camera, scene.fog).unwrap();
                let digest = assert_same(&renderer, &fresh, &prepared);
                eprintln!(
                    "FRONTEND_SNAPSHOT_IDENTITY hour={hour} camera={camera_index} step={step} counter={counter} tick={} draws={} sha256={digest}",
                    session.world.clock.timing[0],
                    draws.len()
                );
                if camera_index == 0 && step == 3 {
                    let before = capture(&renderer, &fresh, 1024, 768);
                    let after = capture(&renderer, &prepared, 1024, 768);
                    assert!(before == after, "frozen full snapshot pixels hour={hour}");
                    let directory = openmt2001::fixtures::scratch("frontend-snapshot-refresh");
                    for (name, pixels) in [("before", before), ("after", after)] {
                        let path = directory.join(format!("{hour}-{name}.png"));
                        let mut encoder =
                            png::Encoder::new(std::fs::File::create(&path).unwrap(), 1024, 768);
                        encoder.set_color(png::ColorType::Rgba);
                        encoder.set_depth(png::BitDepth::Eight);
                        encoder
                            .write_header()
                            .unwrap()
                            .write_image_data(&pixels)
                            .unwrap();
                        eprintln!("FRONTEND_SNAPSHOT_CAPTURE {}", path.display());
                    }
                }
                previous_scene = Some(scene);
            }
        }
    }
}

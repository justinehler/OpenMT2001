use super::*;

#[test]
#[ignore = "requires supplied original city assets"]
fn original_city_halos_follow_clock_camera_and_option() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let exe = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let build = read("BUILD_FILE");
    let suncols = read("SUNCOLS");
    let map = read("MAP");
    let camera = crate::flyby::CameraSample {
        eye: crate::gameplay_values::camera::WORLD_RESET_EYE,
        target: crate::gameplay_values::camera::WORLD_RESET_TARGET,
        up: [0., 1., 0.],
        vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
    };
    let mut scene = assemble(Request {
        build_file: &build,
        source: Source::Map(std::str::from_utf8(&map).unwrap()),
        original: Some(OriginalAssets {
            executable: &exe,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(12),
        camera: Some(camera),
        width: 1024,
        height: 768,
        animated: true,
    })
    .unwrap();
    // The junction signal glows have no night or option gate (0x44dbe0), and
    // the airport landing lights (004b56c0) have neither as well.
    let halo_count = |scene: &Scene| {
        let layer = scene.halos.as_ref().unwrap();
        let signals = layer.signal_draw();
        let landing = layer.landing_draw().map(|(draw, _)| draw);
        scene
            .draws
            .iter()
            .enumerate()
            .filter(|&(i, d)| {
                d.mode == SurfaceMode::LightHalos && Some(i) != signals && Some(i) != landing
            })
            .map(|(_, d)| d)
            .map(|d| d.borrowed().vertices.len() / 6)
            .sum::<usize>()
    };
    assert_eq!(halo_count(&scene), 0);
    let groups = &scene.halos.as_ref().unwrap().groups;
    assert!(!groups[0].1.is_empty());
    assert!(groups[1].1.len() > 100);
    let mut midnight_count = 0;
    for (hour, minute, visible) in [
        (21, 50, true),
        (2, 35, true),
        (6, 0, true),
        (12, 0, false),
        (18, 14, false),
        (8, 10, false),
    ] {
        let updates = scene
            .advance_daylight(hour, minute * 625 / 60, camera)
            .unwrap();
        assert!(
            scene
                .halos
                .as_ref()
                .unwrap()
                .groups
                .iter()
                .all(|(i, _)| updates.contains(i))
        );
        assert_eq!(halo_count(&scene) > 0, visible, "{hour}:{minute}");
        if hour == 2 {
            midnight_count = halo_count(&scene);
        }
        scene.set_halos_enabled(false).unwrap();
        assert_eq!(halo_count(&scene), 0);
        scene.set_halos_enabled(true).unwrap();
        assert_eq!(halo_count(&scene) > 0, visible);
    }
    scene.advance_daylight(2, 0, camera).unwrap();
    assert_eq!(halo_count(&scene), midnight_count);
    scene.apply_halo_options(true, 0).unwrap();
    let groups = &scene.halos.as_ref().unwrap().groups;
    assert!(scene.draws[groups[0].0].vertices.is_empty());
    assert!(!scene.draws[groups[1].0].vertices.is_empty());
    scene.apply_halo_options(true, 2).unwrap();
    assert_eq!(halo_count(&scene), midnight_count);
    let before = scene.draws[scene.halos.as_ref().unwrap().groups[1].0]
        .vertices
        .clone();
    let turned = crate::flyby::CameraSample {
        eye: [100., camera.eye[1], camera.eye[2]],
        ..camera
    };
    scene.reframe(turned).unwrap();
    assert_ne!(
        scene.draws[scene.halos.as_ref().unwrap().groups[1].0].vertices,
        before
    );
    scene.reframe(camera).unwrap();
    assert_eq!(halo_count(&scene), midnight_count);
}

#[test]
#[ignore = "requires supplied original city assets"]
fn original_city_landing_lights_follow_only_detail_and_survive_missing_art() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let exe = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let build = read("BUILD_FILE");
    let suncols = read("SUNCOLS");
    let map = read("MAP");
    let index = crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let positions = crate::city_light_locators::landing(&index, &archive).unwrap();
    // Look down at the middle of the file's own points.
    let middle: [f32; 3] = std::array::from_fn(|axis| {
        positions.iter().map(|p| p[axis]).sum::<f32>() / positions.len() as f32
    });
    let target = [middle[0], middle[1], -middle[2]];
    let camera = crate::flyby::CameraSample {
        eye: [target[0], target[1] + 900., target[2] - 700.],
        target,
        up: [0., 1., 0.],
        vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
    };
    let city = |directory: &[u8]| {
        assemble(Request {
            build_file: &build,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &exe,
                directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(12),
            camera: Some(camera),
            width: 1024,
            height: 768,
            animated: true,
        })
        .unwrap()
    };
    let mut scene = city(&directory);
    let (draw, halos) = scene.halos.as_ref().unwrap().landing_draw().unwrap();
    assert_eq!(halos.len(), positions.len());
    let quads = |scene: &Scene| scene.draws[draw].borrowed().vertices.len() / 6;
    assert_eq!(scene.draws[draw].mode, SurfaceMode::LightHalos);
    assert_eq!(quads(&scene), positions.len(), "lit at noon");
    for (hour, minute) in [(2, 35), (12, 0), (21, 50)] {
        scene
            .advance_daylight(hour, minute * 625 / 60, camera)
            .unwrap();
        for halos_option in [false, true] {
            scene.set_halos_enabled(halos_option).unwrap();
            assert_eq!(quads(&scene), positions.len(), "{hour}:{minute}");
        }
    }
    scene.apply_halo_options(true, 0).unwrap();
    assert_eq!(quads(&scene), 0);
    for detail in [1, 2] {
        scene.apply_halo_options(true, detail).unwrap();
        assert_eq!(quads(&scene), positions.len());
    }

    // Hide only the landing-light entry; the city still assembles.
    let name = index
        .find(crate::city_light_locators::LANDING_PATH)
        .unwrap()
        .path
        .as_bytes();
    let at = directory
        .windows(name.len())
        .position(|bytes| bytes == name)
        .unwrap();
    let mut hidden = directory.clone();
    hidden[at] = b'x';
    let scene = city(&hidden);
    assert!(scene.halos.as_ref().unwrap().landing_draw().is_none());
}

#[test]
#[ignore = "requires supplied original city assets"]
fn original_city_pools_follow_close_camera_and_night_option() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let exe = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let build = read("BUILD_FILE");
    let suncols = read("SUNCOLS");
    let map = read("MAP");
    let mut scene = assemble(Request {
        build_file: &build,
        source: Source::Map(std::str::from_utf8(&map).unwrap()),
        original: Some(OriginalAssets {
            executable: &exe,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(12),
        camera: None,
        width: 640,
        height: 480,
        animated: true,
    })
    .unwrap();
    let lamp = scene.halos.as_ref().unwrap().groups[1].1[0];
    let camera = crate::flyby::CameraSample {
        eye: [lamp.position[0], 40., lamp.position[2] - 70.],
        target: [lamp.position[0], 0., lamp.position[2]],
        up: [0., 1., 0.],
        vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
    };
    let count = |scene: &Scene| {
        scene
            .draws
            .iter()
            .filter(|d| {
                matches!(
                    d.mode,
                    SurfaceMode::LightPoolVolume | SurfaceMode::LightPoolGlow
                )
            })
            .map(|d| d.borrowed().vertices.len())
            .sum::<usize>()
    };
    scene.advance_daylight(2, 0, camera).unwrap();
    assert!(count(&scene) > 0);
    scene.set_halos_enabled(false).unwrap();
    assert_eq!(count(&scene), 0);
    scene.apply_halo_options(true, 0).unwrap();
    assert!(count(&scene) > 0, "lamp pools survive low detail");
    scene.advance_daylight(12, 0, camera).unwrap();
    assert_eq!(count(&scene), 0);
    scene.advance_daylight(2, 0, camera).unwrap();
    assert!(count(&scene) > 0);
}

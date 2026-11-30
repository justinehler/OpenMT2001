use super::*;
#[test]
fn navigator_release_and_leave_do_not_activate() {
    let mut armed = false;
    assert!(button(&mut armed, true, true));
    assert!(armed);
    assert!(button(&mut armed, false, false));
    assert!(!armed);
    assert!(!button(&mut armed, true, false));
    assert!(!armed);
}

#[test]
fn navigator_selection_preserves_expanded_and_packed_report_states() {
    // An authored square supplies the unused Scene carrier. Neither the
    // selection transaction nor these empty audio owners prepare any output.
    let mut build = [0; 204];
    for (index, value) in [
        (0, 0x4c6d4266u32),
        (1, 9),
        (2, 204),
        (11, 4),
        (12, 100),
        (13, 4),
        (14, 132),
        (15, 1),
        (16, 136),
        (17, 1),
        (18, 140),
        (19, 1),
        (20, 144),
        (21, 1),
        (22, 176),
    ] {
        build[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (i, point) in [[-2f32, -2.], [2., -2.], [2., 2.], [-2., 2.]]
        .into_iter()
        .enumerate()
    {
        for (axis, value) in point.into_iter().enumerate() {
            let at = 100 + i * 8 + axis * 4;
            build[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    build[136..140].copy_from_slice(&(4u32 << 24).to_le_bytes());
    build[156..160].copy_from_slice(&8f32.to_le_bytes());
    build[160] = 1;
    build[180..184].copy_from_slice(&1u32.to_le_bytes());
    let scene = openmt2001::render_scene::assemble(openmt2001::render_scene::Request {
        build_file: &build,
        source: openmt2001::render_scene::Source::Model {
            index: 0,
            height: 4,
            variation: 0,
        },
        original: None,
        suncols: None,
        phase: None,
        camera: None,
        width: 640,
        height: 480,
        animated: false,
    })
    .unwrap();
    let mut view = camera_live::host_primary_containing_tests::inspection_products(
        scene,
        [0.; 4],
        [0.; 4],
        [0.; 4],
        Default::default(),
        Default::default(),
        Default::default(),
        Default::default(),
    );
    let selection = crate::selection::Assets::descriptor_test_assets(
        vec![openmt2001::board::Block {
            id: 7,
            name: "Authored property".into(),
            text_id: 0,
            kind: 0,
            center: [15., 25.],
            size: [40.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }],
        [0; 116],
    );
    let initial =
        camera_producer::Initial::prepare(None, Some(0), camera_producer::Controls::read(&view))
            .unwrap();
    let (publisher, _reader) =
        crate::save_menu::camera_source::channel(super::super::citizen::test_epoch());
    let mut parked = Some(camera_producer::new_process_owner().unwrap());
    view.camera_producer =
        Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
    for expanded in [true, false] {
        view.details_visible = expanded;
        for _ in 0..2 {
            view.apply_navigator_input(7, Default::default(), vec![], &selection)
                .unwrap();
            assert_eq!(view.details_visible, expanded);
            assert_eq!(
                view.selected,
                Some(crate::selection::Hit {
                    category: 0,
                    building: None,
                }),
            );
            assert!(view.main_panel_visible());
            assert!(view.reframe_pending);
            assert_eq!(view.camera_producer.as_ref().unwrap().kind(), 12);
        }
    }
    view.camera_producer.take().unwrap().retire().1.unwrap();
}

#[test]
#[ignore = "supplied v1.4 Tutorial 1 files; CPU report and navigator selection, no window"]
fn original_navigator_selection_retains_nonempty_property_report_and_expansion() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
            let inputs =
                super::super::camera_producer_live_tests::inputs(scratch.0.join("profiles"));
            let mut setup = super::super::camera_producer_live_tests::setup(&inputs);
            setup.preview = crate::singleplayer::Preview::Scenario(100000);
            setup.character_index = 0;
            setup.profile_name = b"Report test".to_vec();
            let (camera, controls) = fresh_city_camera();
            let (loaded, session) = inputs
                .fresh_preview(setup, camera, &mut SnapshotCache::default())
                .unwrap();
            let index = openmt2001::archive::ArchiveIndex::parse(
                &inputs.directory,
                inputs.archive.len() as u64,
            )
            .unwrap();
            let selection = crate::selection::Assets::load(
                &openmt2001::pe::PeImage::parse(&inputs.executable).unwrap(),
                &index,
                &inputs.archive,
            )
            .unwrap();
            let navigation =
                crate::navigation::Navigation::load(&index, &inputs.archive, &inputs.executable)
                    .unwrap();
            let initial = camera_producer::Initial::from_loaded(
                &loaded,
                camera_producer::Controls {
                    camera,
                    controls,
                    inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
                    saved: false,
                    building: false,
                    building_angle: 0.,
                    selected: None,
                },
            )
            .unwrap();
            let (publisher, _reader) =
                crate::save_menu::camera_source::channel(session.world.topology.epoch());
            let mut parked = Some(camera_producer::new_process_owner().unwrap());
            let producer =
                camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap();
            let mut view =
                Inspection::camera_refresh_test_fixture(&inputs, loaded.scene, &navigation);
            view.block_information = loaded.block_information;
            view.camera_producer = Some(producer);
            initial.active.put(&mut view);
            let mut checked = 0;
            // The mini-map admits active pavement descriptors only.
            for block in selection.blocks.iter().filter(|block| block.flags & 1 == 0) {
                let report = view.block_information.as_ref().unwrap();
                let Some(rows) = report.categories[block.id].as_ref() else {
                    continue;
                };
                assert!(!rows.is_empty(), "real property report rows exist");
                let before_rows = rows.clone();
                for expanded in [true, false] {
                    view.details_visible = expanded;
                    for _ in 0..2 {
                        view.apply_navigator_input(
                            block.id as u32,
                            Default::default(),
                            vec![],
                            &selection,
                        )
                        .unwrap();
                        assert_eq!(view.details_visible, expanded);
                        assert!(view.main_panel_visible());
                        let hit = view.selected.unwrap();
                        assert_eq!(selection.blocks[hit.category].id, block.id);
                        assert!(hit.building.is_none());
                        assert_eq!(
                            view.block_information.as_ref().unwrap().categories[block.id],
                            Some(before_rows.clone()),
                        );
                    }
                }
                checked += 1;
            }
            assert!(checked > 0, "supplied city has ordinary report categories");
            view.camera_producer.take().unwrap().retire().1.unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

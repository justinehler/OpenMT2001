//! Issue #20 acceptance probes through the production saved worker and the
//! same interim camera handoff used by Intro. No window or renderer is exercised.
//! The supplied normal save is read only; the strategic case changes only the
//! timing mode in an owned scratch copy, leaving camera records independent.
use super::*;

fn saved_mode_boundary(mode: u32, saved_strategic_camera: bool) {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let (inputs, owner) = inputs(scratch.0.join("profiles"));
    let process = inputs.process_runtime.clone().unwrap();
    let mut bytes = fs::read(openmt2001::fixtures::path("SAVE_ONE")).unwrap();
    let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
    assert_eq!(save.clock().unwrap().timing[4], 0);
    let timing = save.sections.iter().find(|s| s.tag == 0x400).unwrap();
    // The full stream reaches the mode callback AFTER these camera copies.
    // An admitted strategic callback must therefore change the active camera,
    // rather than letting its earlier kind override the requested mode.
    for tag in [0x100, 0x100000] {
        assert!(save.sections.iter().find(|s| s.tag == tag).unwrap().offset < timing.offset);
    }
    let mode_at = timing.offset + 8 + 4 * 4;
    bytes[mode_at..mode_at + 4].copy_from_slice(&mode.to_le_bytes());
    if saved_strategic_camera {
        let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
        let capture =
            openmt2001::camera::bank::Capture::from_records(save.cameras().unwrap().map(|r| *r));
        let (camera, controls) = fresh_city_camera();
        let initial = Initial::prepare(
            Some(capture),
            None,
            Controls {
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
        let mut owner = camera_producer::new_process_owner().unwrap();
        owner.restore(capture);
        let mut core = camera_producer::Core::new(owner);
        let mut state = camera_producer::View {
            active: initial.active,
            normal_return: None,
            strategic: false,
        };
        let mut strategic = crate::navigation::strategic_camera(0.75);
        strategic.eye[0] += 17.; // Invented saved pose, distinct from the default.
        core.event(
            &mut state,
            camera_producer::Event::Compass { strategic },
            camera_producer::Resolved::Local,
            &crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]),
        )
        .unwrap();
        let offsets = [0x100, 0x100000]
            .map(|tag| save.sections.iter().find(|s| s.tag == tag).unwrap().offset + 8);
        for (at, record) in offsets.into_iter().zip(core.capture().records()) {
            bytes[at..at + record.len()].copy_from_slice(record);
        }
    }
    let path = scratch.0.join("mode-boundary.sav");
    fs::write(&path, bytes).unwrap();
    let mut run = Running::start(inputs, owner.clone(), WorkerStart::Saved(path, None));
    let loaded = run.loaded.as_ref().unwrap();
    let (camera, controls) = fresh_city_camera();
    let initial = Initial::from_loaded(
        loaded,
        Controls {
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
    let state = run.camera_state.unwrap();
    let strategic = state.strategic;
    let producer = run.producer.as_ref().unwrap();
    let expected = loaded.imported_cameras.unwrap();
    if mode == openmt2001::gameplay_values::saved_view::CITY || saved_strategic_camera {
        assert_eq!(producer.capture(), expected);
        assert_eq!(state.active.camera.eye, initial.active.camera.eye);
    } else {
        assert_eq!(producer.capture().records()[1], expected.records()[0]);
        assert_eq!(
            state.normal_return.unwrap().camera.eye,
            initial.active.camera.eye
        );
    }
    let completion = process.scene_available();
    eprintln!(
        "load boundary: requested mode={mode}, attached strategic={strategic}, provenance={:?}, source completion={completion:?}",
        initial.provenance,
    );
    // Join before asserting so a reproduced failure leaves no worker behind.
    let custody = run.finish().unwrap();
    owner.borrow_mut().return_custody(custody).unwrap();
    assert_eq!(
        strategic,
        mode == 3,
        "saved timing mode must drive the attached view"
    );
    assert!(
        completion.is_err(),
        "the interim handoff must not certify original ordered presentation"
    );
}

#[test]
#[ignore = "requires supplied SAVE_ONE; interim live handoff, no window"]
fn interim_normal_saved_worker_preserves_camera_without_certifying_source_order() {
    saved_mode_boundary(openmt2001::gameplay_values::saved_view::CITY, false);
}

#[test]
#[ignore = "requires supplied SAVE_ONE; interim live handoff, no window"]
fn interim_strategic_saved_worker_changes_mode_after_camera_records() {
    saved_mode_boundary(openmt2001::gameplay_values::saved_view::STRATEGIC, false);
}

#[test]
#[ignore = "requires supplied SAVE_ONE and joined CPU worker"]
fn interim_auction_refusal_returns_menu_custody_and_allows_next_load() {
    use openmt2001::gameplay_values::saved_view as values;
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let (inputs, owner) = inputs(scratch.0.join("profiles"));
    let source = openmt2001::fixtures::path("SAVE_ONE");
    let mut bytes = fs::read(&source).unwrap();
    let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
    let at = save
        .sections
        .iter()
        .find(|s| s.tag == 0x400)
        .unwrap()
        .offset
        + 8;
    bytes[at + 16..at + 20].copy_from_slice(&values::AUCTION_INTERFACE.to_le_bytes());
    bytes[at + 20..at + 24].copy_from_slice(&values::AUCTION_LOGIC.to_le_bytes());
    let path = scratch.0.join("auction-boundary.sav");
    fs::write(&path, bytes).unwrap();
    let custody = owner.borrow_mut().take_custody(false).unwrap();
    let before = (custody.pause.clone(), custody.tasks.clone(), custody.epoch);
    let (tx, rx) = mpsc::channel();
    let mut worker = camera_producer::spawn_session_joined(
        "interim-auction-refusal",
        inputs.clone(),
        WorkerStart::Saved(path, None),
        fresh_city_camera().0,
        tx,
        None,
        true,
        Some(custody),
    )
    .unwrap();
    let result = rx.recv_timeout(Duration::from_secs(45)).unwrap();
    assert!(matches!(
        result,
        Err(crate::load::Failure::UnsupportedAuction)
    ));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(result) = worker.poll() {
            result.unwrap();
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let custody = worker.take_custody().unwrap();
    assert_eq!(
        (custody.pause.clone(), custody.tasks.clone(), custody.epoch),
        before
    );
    owner.borrow_mut().return_custody(custody).unwrap();
    assert_eq!(owner.borrow().phase, Phase::Menu);
    owner.borrow_mut().menu_event1_steps().unwrap();
    let mut run = Running::start(inputs, owner.clone(), WorkerStart::Saved(source, None));
    let custody = run.finish().unwrap();
    owner.borrow_mut().return_custody(custody).unwrap();
}

#[test]
#[ignore = "requires supplied SAVE_ONE; authored strategic camera in scratch copy"]
fn interim_strategic_saved_worker_keeps_saved_pose_and_return_record() {
    saved_mode_boundary(openmt2001::gameplay_values::saved_view::STRATEGIC, true);
}

#[test]
#[ignore = "requires supplied SAVE_ONE; authored camera with ordinary interface"]
fn interim_normal_saved_worker_keeps_camera_independent_of_interface_mode() {
    saved_mode_boundary(openmt2001::gameplay_values::saved_view::CITY, true);
}

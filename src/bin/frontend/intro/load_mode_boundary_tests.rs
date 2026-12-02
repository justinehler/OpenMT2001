//! Issue #20 acceptance probes through the production saved worker and the
//! same camera attachment used by Intro. No window or renderer is exercised.
//! The supplied normal save is read only; the strategic case changes only the
//! timing mode in an owned scratch copy, leaving camera records independent.
use super::*;

fn saved_mode_boundary(mode: u32) {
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
    let strategic = initial.strategic();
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
        completion.is_ok(),
        "load returned without its ordered presentation consumer: {completion:?}"
    );
}

#[test]
#[ignore = "issue #20 unresolved: requires supplied SAVE_ONE and synchronous load presentation"]
fn normal_saved_worker_completes_ordered_presentation() {
    saved_mode_boundary(0);
}

#[test]
#[ignore = "issue #20 unresolved: requires supplied SAVE_ONE and synchronous load presentation"]
fn strategic_saved_worker_changes_mode_after_camera_records() {
    saved_mode_boundary(3);
}

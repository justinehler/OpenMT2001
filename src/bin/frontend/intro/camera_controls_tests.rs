use super::*;
use process_frontend::{PhysicalSample, project_camera_sample};
use winit::{
    event::MouseButton,
    keyboard::{KeyCode, PhysicalKey},
};

fn physical(keys: &[KeyCode], buttons: [bool; 2], motion: [f64; 2]) -> camera_live::PhysicalInput {
    let mut input = camera_live::PhysicalInput::default();
    for &key in keys {
        project_camera_sample(
            &mut input,
            None,
            PhysicalSample::Key {
                key: PhysicalKey::Code(key),
                down: true,
                repeat: false,
            },
        )
        .unwrap();
    }
    for (button, down) in [MouseButton::Left, MouseButton::Right]
        .into_iter()
        .zip(buttons)
    {
        project_camera_sample(&mut input, None, PhysicalSample::Button { button, down }).unwrap();
    }
    project_camera_sample(&mut input, None, PhysicalSample::Motion(motion)).unwrap();
    input
}
fn controls() -> openmt2001::camera::BlockCamera {
    openmt2001::camera::BlockCamera {
        center: [23., 4., -37.],
        angle: 0.37,
        height: 93.,
        radius: 67.,
    }
}
fn callback(
    controls: &mut openmt2001::camera::BlockCamera,
    input: &camera_live::PhysicalInput,
    build_visible: bool,
    building: bool,
) {
    let (keys, buttons, drag) = input.snapshot().unwrap();
    let mut angle = controls.angle;
    let mut inertia = openmt2001::camera::BlockCameraInertia::new([0.; 3], [0.; 3]);
    legacy_camera_callback(
        LegacyCamera {
            controls,
            building_angle: &mut angle,
            building_camera: building,
            build_visible,
            saved_camera: false,
            inertia: &mut inertia,
        },
        CameraCallbackInput {
            keys,
            buttons,
            drag,
        },
        43,
        false,
        false,
    )
    .unwrap();
}
#[test]
fn build_vetoes_block_translation_but_retains_rotation_zoom_and_building_pan() {
    for input in [
        physical(&[KeyCode::ArrowRight], [false; 2], [0.; 2]),
        physical(&[], [true; 2], [9., -7.]),
    ] {
        let mut blocked = controls();
        let before = blocked;
        callback(&mut blocked, &input, true, false);
        assert_eq!(
            blocked.center, before.center,
            "Build must veto block translation"
        );
        let mut allowed = controls();
        callback(&mut allowed, &input, false, false);
        assert_ne!(allowed.center, before.center);
        let mut building = controls();
        callback(&mut building, &input, true, true);
        assert_ne!(building.center, before.center);
    }
    let mut outside = controls();
    outside.center[0] = 703.;
    callback(
        &mut outside,
        &physical(&[], [false; 2], [0.; 2]),
        true,
        false,
    );
    assert_eq!(
        outside.center[0], 703.,
        "Build also skips the translation clamp"
    );
    let mut orbit = controls();
    let before = orbit;
    callback(
        &mut orbit,
        &physical(&[], [false, true], [9., -7.]),
        true,
        false,
    );
    assert_eq!(orbit.center[0], before.center[0]);
    assert_eq!(orbit.center[2], before.center[2]);
    assert_ne!(orbit.angle, before.angle);
    assert_ne!(orbit.height, before.height);
}

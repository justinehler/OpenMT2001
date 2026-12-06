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

pub(super) fn inspection() -> Inspection {
    camera_live::host_primary_containing_tests::inspection_products(
        openmt2001::render_scene::Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    )
}
#[test]
fn prompt_keeps_physical_camera_keys_and_drag_with_independent_tutorial_gate() {
    for building in [false, true] {
        for tutorial_disabled in [false, true] {
            let mut view = inspection();
            view.camera_ui = None;
            view.prompts.submit(crate::prompt::Request {
                script: None,
                title: 71,
                body: 72,
                dismissal_id: 73,
                card: None,
                dialog: None,
            });
            assert!(view.prompts.blocks_controls());
            let mut physical = camera_live::PhysicalInput::default();
            for sample in [
                PhysicalSample::Key {
                    key: PhysicalKey::Code(KeyCode::ArrowRight),
                    down: true,
                    repeat: false,
                },
                PhysicalSample::Button {
                    button: MouseButton::Right,
                    down: true,
                },
                PhysicalSample::Motion([9., -7.]),
            ] {
                project_camera_sample(&mut physical, Some(&mut view), sample).unwrap();
            }
            assert_eq!(
                view.drag,
                [9, -7],
                "prompt must not swallow relative camera motion"
            );
            let disabled = camera_input_disabled(Some(crate::live_host::TutorialControls {
                camera_disabled: tutorial_disabled,
                ..Default::default()
            }));
            assert_eq!(disabled, tutorial_disabled);
            let mut controls = controls();
            let before = controls;
            let mut building_angle = controls.angle;
            let mut inertia = openmt2001::camera::BlockCameraInertia::new([0.; 3], [0.; 3]);
            legacy_camera_callback(
                LegacyCamera {
                    controls: &mut controls,
                    building_angle: &mut building_angle,
                    building_camera: building,
                    build_visible: false,
                    saved_camera: false,
                    inertia: &mut inertia,
                },
                CameraCallbackInput {
                    keys: view.keys,
                    drag: view.drag,
                    buttons: physical.snapshot().unwrap().1,
                }
                .gated(disabled),
                43,
                false,
                false,
            )
            .unwrap();
            assert_eq!(controls.center == before.center, tutorial_disabled);
            assert_eq!(controls.height == before.height, tutorial_disabled);
        }
    }
}

/// The 3D view rotation lesson calls `Interface.DisableAllControls` and
/// `Interface.DisableAll3DPicking` but not `Interface.DisableCameraControl`, so
/// the player's right-button drag must still reach the camera.
#[test]
fn disable_all_controls_leaves_the_right_button_drag_for_the_camera() {
    for (all_disabled, camera_disabled) in [(false, false), (true, false), (true, true)] {
        let mut view = inspection();
        view.camera_ui = None;
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.tutorial_session = true;
        status.tutorial_controls.all_disabled = all_disabled;
        status.tutorial_controls.picking_disabled = all_disabled;
        status.tutorial_controls.camera_disabled = camera_disabled;
        view.live_status = Some(status);
        let mut physical = camera_live::PhysicalInput::default();
        for sample in [
            PhysicalSample::Button {
                button: MouseButton::Right,
                down: true,
            },
            PhysicalSample::Motion([9., -7.]),
        ] {
            project_camera_sample(&mut physical, Some(&mut view), sample).unwrap();
        }
        assert_eq!(
            view.drag == [9, -7],
            !camera_disabled,
            "all_disabled={all_disabled} camera_disabled={camera_disabled}"
        );
        let disabled =
            camera_input_disabled(view.live_status.as_ref().map(|s| s.tutorial_controls));
        assert_eq!(disabled, camera_disabled);
        let mut controls = controls();
        let before = controls;
        let mut building_angle = controls.angle;
        let mut inertia = openmt2001::camera::BlockCameraInertia::new([0.; 3], [0.; 3]);
        legacy_camera_callback(
            LegacyCamera {
                controls: &mut controls,
                building_angle: &mut building_angle,
                building_camera: false,
                build_visible: false,
                saved_camera: false,
                inertia: &mut inertia,
            },
            CameraCallbackInput {
                keys: view.keys,
                drag: view.drag,
                buttons: physical.snapshot().unwrap().1,
            }
            .gated(disabled),
            43,
            false,
            false,
        )
        .unwrap();
        // Right button alone rotates and tilts the block camera.
        assert_eq!(controls.angle == before.angle, camera_disabled);
        assert_eq!(controls.height == before.height, camera_disabled);
    }
}

#[test]
fn flight_keeps_physical_controls_through_chat_text_focus_and_modals_but_ctrl_stops_it() {
    for ui in 0..5 {
        let mut view = inspection();
        match ui {
            0 => view.chat_panel.open = true,
            1 => {
                view.prompts.submit(crate::prompt::Request {
                    script: None,
                    title: 81,
                    body: 82,
                    dismissal_id: 83,
                    card: None,
                    dialog: None,
                });
            }
            2 => {
                let mut graph = camera_live::ui_graph::refresh_fixture([0; 600]);
                graph
                    .group_mut(camera_live::navigation::Group::Primary)
                    .key_target = Some(camera_live::ui_graph::WidgetId {
                    panel: camera_live::ui_graph::PanelId::F,
                    kind: camera_live::ui_graph::WidgetKind::Panel,
                });
                view.ui_graph = Some(graph);
            }
            3 => view.stats_requested = true,
            _ => view.game_options.open = true,
        }
        let mut owner = camera_producer::new_process_owner().unwrap();
        owner.set_kind(0);
        let mut input = physical(&[KeyCode::ArrowUp, KeyCode::PageUp], [false; 2], [9., 7.]);
        let before = owner.capture();
        owner
            .flight_central(camera_live::flight::input(&view, &input).unwrap())
            .unwrap();
        let moved = owner.capture();
        assert_ne!(
            &moved.records()[0][0x34..0x4c],
            &before.records()[0][0x34..0x4c],
            "UI state {ui} must leave flight controls active"
        );
        assert_ne!(
            &moved.records()[0][0x7c..0x80],
            &before.records()[0][0x7c..0x80]
        );
        for ctrl in [KeyCode::ControlLeft, KeyCode::ControlRight] {
            input.key(PhysicalKey::Code(ctrl), true);
            let before = owner.capture();
            owner
                .flight_central(camera_live::flight::input(&view, &input).unwrap())
                .unwrap();
            assert_eq!(
                &owner.capture().records()[0][0x34..0x4c],
                &before.records()[0][0x34..0x4c]
            );
            input.key(PhysicalKey::Code(ctrl), false);
        }
    }
}

#[test]
fn district_camera_services_held_radius_and_height_keys_only_when_enabled() {
    use openmt2001::camera::{bank::Capture, primary::Primary};
    for (code, radius_direction, height_direction) in [
        (KeyCode::Period, 1., 0.),
        (KeyCode::Comma, -1., 0.),
        (KeyCode::PageDown, -1., -1.),
        (KeyCode::PageUp, 1., 1.),
    ] {
        let mut owner = camera_producer::new_process_owner().unwrap();
        let mut rows = owner.capture().into_records();
        rows[0][..4].copy_from_slice(&11_u32.to_le_bytes());
        for (at, value) in [(0x38, 93_f32), (0xb0, 67.), (0xb4, 23.), (0xbc, -37.)] {
            rows[0][at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        owner.restore(Capture::from_records(rows));
        let mut physical = physical(&[code], [false; 2], [0.; 2]);
        let initial = Primary::decode(owner.capture().records()[0])
            .unwrap()
            .view();
        for enabled in [false, true, true] {
            let (keys, buttons, drag) = physical.snapshot().unwrap();
            let mut input = camera_producer::script::input(
                CameraCallbackInput {
                    keys,
                    buttons,
                    drag,
                },
                enabled,
                43,
                false,
                false,
            );
            input.mode13.district_keys = physical.district_keys();
            let before = Primary::decode(owner.capture().records()[0])
                .unwrap()
                .view();
            owner.central(input).unwrap();
            let after = Primary::decode(owner.capture().records()[0])
                .unwrap()
                .view();
            let sign = if enabled { radius_direction } else { 0. };
            assert_eq!(
                (after.radius - before.radius).partial_cmp(&0.),
                sign.partial_cmp(&0.),
                "{code:?} radius"
            );
            let sign = if enabled { height_direction } else { 0. };
            assert_eq!(
                (after.desired[0][1] - before.desired[0][1]).partial_cmp(&0.),
                sign.partial_cmp(&0.),
                "{code:?} height"
            );
            // Consuming one poll clears taps but preserves the held key.
            physical.consumed();
        }
        let after = Primary::decode(owner.capture().records()[0])
            .unwrap()
            .view();
        assert_ne!(after.radius, initial.radius);
        physical.unfocus();
        assert_eq!(physical.district_keys(), [false; 4]);
    }
}

#[test]
fn result_fireworks_advance_and_deliver_cues_once_per_render_iteration() {
    use crate::result_presentation::fireworks::Fireworks;
    let mut actual = Fireworks::routing_test_fixture();
    let mut reference = Fireworks::routing_test_fixture();
    let mut cue_count = 0;
    // Repeated clock values and long gaps both still own exactly one frame.
    for (frame, _tick) in [0, 0, 1, 1, 7, 8, 8, 21, 21]
        .into_iter()
        .cycle()
        .take(180)
        .enumerate()
    {
        reference.tick().unwrap();
        let expected = reference.take_sounds();
        let cues = super::draw::result_fireworks_frame(&mut actual).unwrap();
        assert_eq!(actual.tick_count(), frame + 1);
        assert_eq!(
            cues, expected,
            "frame {frame} must deliver only this frame's launch/burst cues"
        );
        cue_count += cues.len();
        assert!(actual.take_sounds().is_empty());
    }
    assert!(
        cue_count > 0,
        "exercise sound production as well as the frame clock"
    );
}

#[test]
fn legacy_audio_listener_uses_current_camera_after_physical_input_not_render_sample() {
    let mut view = inspection();
    view.camera_ui = None;
    view.controls = controls();
    let (transport, _, _output) = crate::transport_audio::test_owner();
    view.transport_audio_player = transport;
    let mut physical = camera_live::PhysicalInput::default();
    for sample in [
        PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::ArrowRight),
            down: true,
            repeat: false,
        },
        PhysicalSample::Button {
            button: MouseButton::Right,
            down: true,
        },
        PhysicalSample::Motion([9., -7.]),
    ] {
        project_camera_sample(&mut physical, Some(&mut view), sample).unwrap();
    }
    for _ in 0..2 {
        legacy_camera_callback(
            LegacyCamera {
                controls: &mut view.controls,
                building_angle: &mut view.building_angle,
                building_camera: false,
                build_visible: false,
                saved_camera: false,
                inertia: &mut view.inertia,
            },
            CameraCallbackInput {
                keys: view.keys,
                buttons: physical.snapshot().unwrap().1,
                drag: view.drag,
            },
            43,
            false,
            false,
        )
        .unwrap();
        view.drag = [0; 2];
    }
    let current = view.inertia.current();
    let rendered = view.inertia.sample(0.73).unwrap();
    assert_ne!(current, rendered, "exercise current/render disagreement");
    view.camera.eye = rendered.0;
    view.camera.target = rendered.1;
    camera_live::audio::service_frame(&mut view, false).unwrap();
    assert_eq!(view.transport_audio_player.listener_position(), current.0);
    assert_eq!(
        view.camera.eye, rendered.0,
        "audio leaves render interpolation intact"
    );
}

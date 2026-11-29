use super::{PhysicalInputError, PhysicalSample};
use crate::app::physical_input::Diagnostics;
use crate::intro::{camera_live, process_frontend::project_camera_sample};
use winit::{
    event::MouseButton,
    keyboard::{KeyCode, PhysicalKey},
};

fn key(code: KeyCode, down: bool) -> PhysicalSample {
    PhysicalSample::Key {
        key: PhysicalKey::Code(code),
        down,
        repeat: false,
    }
}

#[test]
fn failing_gate_logs_once_and_later_physical_events_survive_each_batch() {
    let graph = camera_live::ui_graph::refresh_fixture([0; 600]);
    let mut diagnostics = Diagnostics::default();
    let mut camera = camera_live::PhysicalInput::default();
    let mut desktop = crate::menu::desktop_quit::Keys::default();
    let mut left = crate::app::ParticipantLeft::default();
    let mut lines = Vec::new();
    for _ in 0..3 {
        let samples = [
            key(KeyCode::KeyP, true),
            key(KeyCode::ArrowRight, true),
            PhysicalSample::Button {
                button: MouseButton::Left,
                down: true,
            },
            key(KeyCode::KeyP, false),
            key(KeyCode::ArrowRight, false),
            PhysicalSample::Button {
                button: MouseButton::Left,
                down: false,
            },
            PhysicalSample::Unfocus,
        ];
        let mut delivered = 0;
        assert!(
            diagnostics
                .drain(
                    samples,
                    |sample| {
                        if matches!(
                            sample,
                            PhysicalSample::Key {
                                key: PhysicalKey::Code(KeyCode::KeyP),
                                down: true,
                                ..
                            }
                        ) {
                            // Inject a real read failure: this synthetic graph has no
                            // installed chat provenance, just like a broken gate.
                            graph.chat_guard57e794_plus345().map_err(|cause| {
                                PhysicalInputError::GateRead {
                                    gate: "pause text-entry",
                                    cause,
                                }
                            })?;
                        }
                        let fresh =
                            crate::app::apply_desktop_sample(&mut desktop, &mut left, sample);
                        project_camera_sample(&mut camera, None, sample)?;
                        delivered += 1;
                        Ok(fresh)
                    },
                    |line| lines.push(line.to_owned())
                )
                .unwrap()
        );
        assert_eq!(delivered, 6, "only the failing press is dropped");
        assert_eq!(camera.snapshot().unwrap(), ([false; 4], [false; 2], [0; 2]));
    }
    assert_eq!(
        lines,
        [
            "WARN physical input: skipped event (pause text-entry gate): chat guard has no actual Primary+84 install provenance"
        ]
    );
}

#[test]
fn distinct_gate_causes_are_reported_without_repeating_old_ones() {
    let mut diagnostics = Diagnostics::default();
    let mut lines = Vec::new();
    for cause in ["missing chat", "missing panel", "missing chat"] {
        diagnostics
            .drain(
                [PhysicalSample::Pointer],
                |_| {
                    Err(PhysicalInputError::GateRead {
                        gate: "pause text-entry",
                        cause: cause.into(),
                    })
                },
                |line| lines.push(line.to_owned()),
            )
            .unwrap();
    }
    assert_eq!(lines.len(), 2);
    assert!(lines[1].ends_with("missing panel"));
}

#[test]
fn fatal_motion_failure_is_returned_to_the_frontend_exit_path() {
    let mut diagnostics = Diagnostics::default();
    let mut camera = camera_live::PhysicalInput::default();
    let mut delivered = 0;
    let failure = diagnostics.drain(
        [
            PhysicalSample::Motion([f64::NAN, 0.]),
            key(KeyCode::ArrowRight, true),
        ],
        |sample| {
            project_camera_sample(&mut camera, None, sample)?;
            delivered += 1;
            Ok(false)
        },
        |_| panic!("fatal error is logged by main after exit, not twice"),
    );
    assert_eq!(
        failure,
        Err("ERROR physical input: Nonfinite physical camera motion".into())
    );
    assert_eq!(delivered, 0);
}

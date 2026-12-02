//! Regressions through the same pointer/button entry points as the window.
//! Supplied assets construct the offscreen host; interaction data is invented.
use super::*;
use winit::event::MouseButton;

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn right_override_keeps_planner_release_armed_through_live_mouse_edges() {
    cursor_input_tests::with_intro(|intro| {
        intro.inspection.as_mut().unwrap().planning =
            Some(crate::build_view::State::mouse_admission_test_fixture());
        intro.inspection_cursor([290., 550.], [1280, 960]);
        intro.inspection_mouse(MouseButton::Left, true);
        assert!(
            intro
                .inspection
                .as_ref()
                .unwrap()
                .planning
                .as_ref()
                .unwrap()
                .tutorial_control_pressed()
        );
        intro.inspection_mouse(MouseButton::Right, true);
        intro.inspection_mouse(MouseButton::Right, false);
        intro.inspection_mouse(MouseButton::Left, false);
        assert!(
            intro
                .inspection
                .as_ref()
                .unwrap()
                .planning
                .as_ref()
                .unwrap()
                .close
        );
    });
}

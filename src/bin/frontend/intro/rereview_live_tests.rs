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

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn player_pause_blocks_live_planner_and_business_actions_until_resume() {
    cursor_input_tests::with_intro(|intro| {
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .player_panels = [true; 2];
        intro.inspection.as_mut().unwrap().planning =
            Some(crate::build_view::State::mouse_admission_test_fixture());
        intro.inspection_cursor([290., 550.], [1280, 960]);
        for enabled in [false, true] {
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .interface_input_enabled = enabled;
            for down in [true, false] {
                intro.inspection_mouse(MouseButton::Left, down);
            }
            assert_eq!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .planning
                    .as_ref()
                    .unwrap()
                    .close,
                enabled
            );
        }
        let (assets, mut operations) = crate::business_view::candidate_input_fixture();
        operations.mode = 4;
        let bounds = assets.layout.action;
        let at = [
            f64::from(bounds[0] + bounds[2]),
            f64::from(bounds[1] + bounds[3]),
        ];
        *intro.menu.as_mut().unwrap().business_caption_test_assets() = assets;
        let view = intro.inspection.as_mut().unwrap();
        view.planning = None;
        view.operations = operations;
        intro.inspection_cursor(at, [1280, 960]);
        for enabled in [false, true] {
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .interface_input_enabled = enabled;
            for down in [true, false] {
                intro.inspection_mouse(MouseButton::Left, down);
            }
            assert_eq!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .operations
                    .action
                    .is_some(),
                enabled
            );
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn player_pause_blocks_ordinary_toolbar_through_live_mouse_dispatch() {
    cursor_input_tests::with_intro(|intro| {
        intro.assets.selection.blocks = vec![openmt2001::board::Block {
            id: 19,
            name: "Alpha Street".into(),
            text_id: 0,
            kind: 1,
            center: [0.; 2],
            size: [10.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }];
        let view = intro.inspection.as_mut().unwrap();
        let (sender, _requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        view.live_status.as_mut().unwrap().player_panels = [true; 2];
        view.selected = Some(crate::selection::Hit {
            category: 0,
            building: None,
        });
        view.details_visible = false;
        view.block_information = Some(crate::block_information::Report {
            initialized: true,
            land_rent: vec![],
            utilities: crate::utility_report::Report {
                groups: Default::default(),
                total: [0.; 4],
                projections: [[0.; 4]; 4],
            },
            utility_categories: [1; 4],
            railroad_categories: [2; 4],
            railroads: None,
            owners: [0; 52],
            leases: [0; 52],
            categories: vec![Some(vec![]); 52],
            names: vec![],
            title_colors: [0; 52],
            businesses: None,
            lease_available: [true; 52],
            build_available: [true; 52],
        });
        view.toolbar_bounds = [
            [10., 120., 30., 140.],
            [10., 150., 30., 170.],
            [10., 180., 30., 200.],
        ];
        intro.inspection_cursor([40., 260.], [1280, 960]);
        for enabled in [false, true] {
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .interface_input_enabled = enabled;
            for down in [true, false] {
                intro.inspection_mouse(MouseButton::Left, down);
            }
            assert_eq!(intro.inspection.as_ref().unwrap().details_visible, enabled);
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn tutorial_hud_cursor_uses_enabled_children_and_exposed_options_exception() {
    cursor_input_tests::with_intro(|intro| {
        use crate::time_panel::Button;
        let (sender, _requests) = mpsc::channel();
        intro.inspection.as_mut().unwrap()._fresh_session = Some(sender);
        for native in [true, false] {
            if !native {
                intro.inspection.as_mut().unwrap().camera_ui = None;
            }
            {
                let status = intro
                    .inspection
                    .as_mut()
                    .unwrap()
                    .live_status
                    .as_mut()
                    .unwrap();
                status.tutorial_session = true;
                status.tutorial_controls.all_disabled = false;
            }
            for button in [
                Button::Options,
                Button::ScenarioReminder,
                Button::Manager,
                Button::Speed,
            ] {
                let at = cursor_input_tests::time_point(intro, button);
                assert_eq!(cursor_input_tests::point(intro, at, native), 3);
            }
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .tutorial_controls
                .all_disabled = true;
            intro
                .inspection
                .as_mut()
                .unwrap()
                .prompts
                .submit(crate::prompt::Request {
                    script: None,
                    dialog: None,
                    title: 0,
                    body: 0,
                    dismissal_id: 0,
                    card: None,
                });
            let at = cursor_input_tests::time_point(intro, Button::Options);
            assert_eq!(cursor_input_tests::point(intro, at, native), 3);
            let at = cursor_input_tests::time_point(intro, Button::Manager);
            assert_eq!(cursor_input_tests::point(intro, at, native), 0);
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .tutorial_enabled_controls
                .push(73);
            assert_eq!(cursor_input_tests::point(intro, [230., 430.], native), 3);
            intro.inspection.as_mut().unwrap().prompts = Default::default();
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .tutorial_enabled_controls
                .clear();
        }
    });
}

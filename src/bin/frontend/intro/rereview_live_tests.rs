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

fn install_candidate_gesture(intro: &mut Intro, wrapped: bool) -> f64 {
    let (assets, mut operations) = if wrapped {
        crate::business_view::wrapped_candidate_input_fixture()
    } else {
        crate::business_view::candidate_input_fixture()
    };
    let top = f64::from(assets.layout.list_top);
    operations.mode = 3;
    if !wrapped {
        operations
            .inspection
            .as_mut()
            .unwrap()
            .conversions
            .truncate(1);
    }
    *intro.menu.as_mut().unwrap().business_caption_test_assets() = assets;
    let view = intro.inspection.as_mut().unwrap();
    view.operations = operations;
    view.live_status.as_mut().unwrap().player_panels = [true; 2];
    view.selected = Some(crate::selection::Hit {
        category: 0,
        building: Some(0),
    });
    view.scene.inspection_buildings = vec![openmt2001::render_scene::InspectionBuilding {
        category: 0,
        category_position: 0,
        saved_slot: None,
        runtime_slot: Some(0),
        lot: [0; 4],
        height: 1,
        kind: 0,
        quality: 0,
        saved_business: None,
        initialized_business: None,
        initialized_apartment: Some(openmt2001::render_scene::InitializedApartmentInspection {
            slot: 0,
            name_text_id: 0,
            record: [0; 0x220],
            owner_character: None,
        }),
        saved_owner_character: None,
        camera_entrance: None,
        bounds: [[0.; 3]; 8],
        center: [0.; 3],
        radius: 1.,
        translation: [0.; 3],
    }];
    top
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn live_candidate_blank_start_drags_follow_rows_and_tutorial_prompt_exceptions() {
    cursor_input_tests::with_intro(|intro| {
        for prompt in [false, true] {
            for wrapped in [false, true] {
                let top = install_candidate_gesture(intro, wrapped);
                let view = intro.inspection.as_mut().unwrap();
                view.prompts = Default::default();
                let status = view.live_status.as_mut().unwrap();
                status.tutorial_session = prompt;
                status.tutorial_controls.all_disabled = prompt;
                status.tutorial_enabled_controls = if prompt { vec![40] } else { vec![] };
                if prompt {
                    view.prompts.submit(crate::prompt::Request {
                        script: None,
                        dialog: None,
                        title: 0,
                        body: 0,
                        dismissal_id: 0,
                        card: None,
                    });
                    assert!(view.prompts.blocks_controls());
                }
                intro.inspection_cursor(
                    [40., (top + if wrapped { 15. } else { 25. }) * 2.],
                    [1280, 960],
                );
                intro.inspection_mouse(MouseButton::Left, true);
                intro.sync_management_selection().unwrap();
                assert_eq!(intro.inspection.as_ref().unwrap().operations.selected, None);
                assert!(intro.inspection.as_ref().unwrap().operations.captured());
                intro.inspection_cursor([40., (top + 5.) * 2.], [1280, 960]);
                intro.sync_management_selection().unwrap();
                assert_eq!(
                    intro.inspection.as_ref().unwrap().operations.selected,
                    Some(0)
                );
                intro.inspection_mouse(MouseButton::Left, false);
                assert!(!intro.inspection.as_ref().unwrap().operations.captured());
            }
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn live_candidate_hold_suspends_during_player_pause_until_resume() {
    cursor_input_tests::with_intro(|intro| {
        let top = install_candidate_gesture(intro, false);
        intro.inspection_cursor([40., (top + 5.) * 2.], [1280, 960]);
        intro.inspection_mouse(MouseButton::Left, true);
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .interface_input_enabled = false;
        intro.sync_management_selection().unwrap();
        assert_eq!(intro.inspection.as_ref().unwrap().operations.selected, None);
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .interface_input_enabled = true;
        intro.sync_management_selection().unwrap();
        assert_eq!(
            intro.inspection.as_ref().unwrap().operations.selected,
            Some(0)
        );
        intro.inspection_mouse(MouseButton::Left, false);

        let top = install_candidate_gesture(intro, false);
        intro.inspection_cursor([40., (top + 5.) * 2.], [1280, 960]);
        intro.inspection_mouse(MouseButton::Left, true);
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .interface_input_enabled = false;
        intro.inspection_mouse(MouseButton::Left, false);
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .interface_input_enabled = true;
        intro.sync_management_selection().unwrap();
        assert_eq!(intro.inspection.as_ref().unwrap().operations.selected, None);
        assert!(!intro.inspection.as_ref().unwrap().operations.captured());
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn live_candidate_tap_publishes_once_and_serviced_release_keeps_last_row() {
    cursor_input_tests::with_intro(|intro| {
        let top = install_candidate_gesture(intro, false);
        let view = intro.inspection.as_mut().unwrap();
        let data = view.operations.inspection.as_mut().unwrap();
        let mut next = data.conversions[0].clone();
        next.kind += 1;
        data.conversions.push(next);
        view.live_status.as_mut().unwrap().tutorial_enabled_controls = vec![40];
        let (sender, events) = mpsc::channel();
        view._fresh_session = Some(sender);
        let mut retained = Vec::new();
        let drain = |retained: &mut Vec<FreshRequest>| {
            let mut published = Vec::new();
            while let Ok(request) = events.try_recv() {
                match request {
                    FreshRequest::TutorialProducer { control, event } => {
                        published.push((control, event))
                    }
                    other => retained.push(other),
                }
            }
            published
        };
        let row = |index: u32| [40., (top + 5. + f64::from(index) * 10.) * 2.];
        intro.inspection_cursor(row(0), [1280, 960]);
        intro.inspection_mouse(MouseButton::Left, true);
        assert_eq!(intro.inspection.as_ref().unwrap().operations.selected, None);
        assert!(drain(&mut retained).is_empty());
        intro.inspection_mouse(MouseButton::Left, false);
        assert_eq!(
            intro.inspection.as_ref().unwrap().operations.selected,
            Some(0)
        );
        assert_eq!(drain(&mut retained), [(40, 7)]);
        intro.inspection_mouse(MouseButton::Left, false);
        assert!(drain(&mut retained).is_empty());

        intro.inspection_mouse(MouseButton::Left, true);
        intro.sync_management_selection().unwrap();
        assert_eq!(drain(&mut retained), [(40, 7)]);
        intro.inspection_cursor(row(1), [1280, 960]);
        intro.sync_management_selection().unwrap();
        assert_eq!(
            intro.inspection.as_ref().unwrap().operations.selected,
            Some(1)
        );
        assert_eq!(drain(&mut retained), [(40, 7)]);
        intro.inspection_cursor(row(0), [1280, 960]);
        intro.inspection_mouse(MouseButton::Left, false);
        assert_eq!(
            intro.inspection.as_ref().unwrap().operations.selected,
            Some(1)
        );
        assert!(drain(&mut retained).is_empty());
    });
}

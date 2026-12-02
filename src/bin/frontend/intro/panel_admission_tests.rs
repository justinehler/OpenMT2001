use super::*;
use crate::locator::toolbar_collapse::Backing;

fn view() -> Inspection {
    camera_live::host_primary_containing_tests::inspection_products(
        Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    )
}

fn block() -> openmt2001::board::Block {
    openmt2001::board::Block {
        id: 19,
        name: "Alpha Street".into(),
        text_id: 0,
        kind: 1,
        center: [0.; 2],
        size: [10.; 2],
        pavement_color: 0,
        flags: 0,
        street_sides: 0,
    }
}

fn report(category: &[u8]) -> crate::block_information::Report {
    crate::block_information::Report {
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
        lease_available: [category[0x74] != 0; 52],
        build_available: [crate::block_information::construction_available(category, 3); 52],
    }
}

#[test]
fn property_build_mouse_dispatch_obeys_rights_in_expanded_and_collapsed_panels() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("PANEL_ADMISSION");
    let menu = crate::menu::Menu::panel_admission_test_fixture(&scratch.0);
    let blocks = [block()]; // Geometry index zero deliberately differs from category ID.
    let mut view = view();
    let (sender, _requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    view.selected = Some(crate::selection::Hit {
        category: 0,
        building: None,
    });
    view.toolbar_bounds = [
        [10., 20., 30., 40.],
        [10., 50., 30., 70.],
        [10., 80., 30., 100.],
    ];
    view.pointer = Some([40, 180]);
    for expanded in [false, true] {
        for rights in [0u32, 1, 2, 9] {
            for owner in [0, 2, 4] {
                for lease in [false, true] {
                    let expected = rights == 2 || rights == 1 && lease || rights == 0 && owner == 4;
                    let mut category = [0; 380];
                    category[5] = owner;
                    category[0x74] = u8::from(lease);
                    category[0x78..0x7c].copy_from_slice(&rights.to_le_bytes());
                    view.toolbar_input.cancel();
                    view.block_information = Some(report(&category));
                    view.details_visible = expanded;
                    let policy = view.toolbar_policy(&menu, &blocks, false).unwrap();
                    assert!(policy.visible(Action::Build));
                    assert_eq!(policy.available(Action::Build), expected);
                    assert_eq!(
                        view.toolbar_input.backing(policy, Action::Build, false),
                        if expected {
                            Backing::Normal
                        } else {
                            Backing::Disabled
                        }
                    );
                    assert_eq!(
                        view.toolbar_target(&menu, &blocks),
                        expected.then_some(Action::Build)
                    );
                    let (_, consumed, action) = view
                        .ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, true)
                        .unwrap();
                    assert!(consumed);
                    assert_eq!(action, None);
                    assert_eq!(view.toolbar_input.captured(), expected);
                    let (_, consumed, action) = view
                        .ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, false)
                        .unwrap();
                    assert!(consumed);
                    assert_eq!(action, expected.then_some(Action::Build));
                    assert_eq!(view.details_visible, expanded);
                }
            }
        }
    }
}

#[test]
fn property_build_mouse_dispatch_keeps_session_auction_and_tutorial_gates() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("PANEL_ADMISSION");
    let menu = crate::menu::Menu::panel_admission_test_fixture(&scratch.0);
    let blocks = [block()];
    let mut view = view();
    view.selected = Some(crate::selection::Hit {
        category: 0,
        building: None,
    });
    view.toolbar_bounds = [[10., 20., 30., 40.]; 3];
    view.toolbar_bounds[2] = [10., 80., 30., 100.];
    view.pointer = Some([40, 180]);
    let mut category = [0; 380];
    category[0x78..0x7c].copy_from_slice(&2u32.to_le_bytes());
    view.block_information = Some(report(&category));
    for gate in 0..3 {
        let (sender, _requests) = mpsc::channel();
        view._fresh_session = (gate != 0).then_some(sender);
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.player_panels = [true; 2];
        status.auction_locked_categories = if gate == 1 { vec![19] } else { vec![] };
        status.tutorial_session = gate == 2;
        status.tutorial_enabled_controls.clear();
        view.live_status = Some(status);
        for pressed in [true, false] {
            let (_, consumed, action) = view
                .ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, pressed)
                .unwrap();
            assert!(consumed);
            assert_eq!(action, None);
            assert!(!view.toolbar_input.captured());
        }
    }
}

fn business_view() -> Inspection {
    let mut view = view();
    view.operations.building = Some(11);
    view.operations.inspection = Some(openmt2001::session::business_operations::Inspection {
        building: 11,
        business_label: 7,
        demolition_label: 7,
        owned: true,
        owner_name: [0; 96],
        owner_character: None,
        report: openmt2001::business_report::Report {
            summary: vec![],
            income: vec![],
            expenses: vec![openmt2001::business_report::Row {
                label: 0,
                value: openmt2001::business_report::Value::Empty,
            }],
            highlight: [0; 3],
        },
        graph: openmt2001::business_report::Graph {
            points: [[0.; 2]; 4],
            rect: [0.; 4],
            plot: [0.; 4],
            domain: [0.; 4],
        },
        base_value: 0.,
        rent_age: 0,
        permissions: openmt2001::business_permissions::Permissions {
            modes: [true; 6],
            reset_management_mode: false,
            trade: Some(openmt2001::business_permissions::Trade::Sell),
            convert: true,
            demolish: true,
        },
        trade_price: Some(321.),
        demolition_price: Some(123.),
        conversions: vec![
            openmt2001::session::business_operations::Conversion {
                kind: 9,
                label: 7,
                price: 27.,
            };
            30
        ],
    });
    view
}

fn business_event(
    view: &mut Inspection,
    assets: &crate::business_view::Assets,
    button: MouseButton,
    pressed: bool,
) {
    view.track_panel_right_button(button, pressed);
    assert!(super::super::management::mouse(
        view, assets, button, pressed
    ));
}
fn business_click(view: &mut Inspection, assets: &crate::business_view::Assets) {
    business_event(view, assets, MouseButton::Left, true);
    business_event(view, assets, MouseButton::Left, false);
}

#[test]
fn right_override_blocks_business_modes_information_detail_and_conversion_mouse_events() {
    let assets = crate::business_view::Assets::mouse_admission_test_fixture();
    for mode in 0..6 {
        let mut view = business_view();
        view.operations.mode = 4;
        view.pointer = Some([36 + mode as i32 * 56, 34]);
        business_event(&mut view, &assets, MouseButton::Right, true);
        business_click(&mut view, &assets);
        assert_eq!(view.operations.mode, 4);
        assert_eq!(view.operations.navigation, None);
        assert!(!view.operations.captured());
        business_event(&mut view, &assets, MouseButton::Right, false);
        business_click(&mut view, &assets);
        if matches!(mode, 1 | 5) {
            assert_eq!(view.operations.navigation, Some(mode));
        } else {
            assert_eq!(view.operations.mode, mode);
        }
    }
    for (point, info, detail) in [
        ([36, 82], 0, 0),
        ([92, 82], 1, 0),
        ([36, 122], 0, 2),
        ([92, 122], 0, 1),
    ] {
        let mut view = business_view();
        view.pointer = Some(point);
        business_event(&mut view, &assets, MouseButton::Right, true);
        business_click(&mut view, &assets);
        assert_eq!((view.operations.info, view.operations.detail), (0, 0));
        business_event(&mut view, &assets, MouseButton::Right, false);
        business_click(&mut view, &assets);
        assert_eq!(
            (view.operations.info, view.operations.detail),
            (info, detail)
        );
    }
    let mut view = business_view();
    view.operations.mode = 3;
    view.pointer = Some([30, 206]);
    business_event(&mut view, &assets, MouseButton::Right, true);
    business_click(&mut view, &assets);
    assert_eq!(view.operations.selected, None);
    business_event(&mut view, &assets, MouseButton::Right, false);
    business_event(&mut view, &assets, MouseButton::Left, true);
    super::super::management::held(&mut view, &assets, false);
    business_event(&mut view, &assets, MouseButton::Left, false);
    assert_eq!(view.operations.selected, Some(0));
}

#[test]
fn right_override_blocks_business_dispatch_and_retains_armed_release_actions() {
    use openmt2001::business_controls::Action as BusinessAction;
    let assets = crate::business_view::Assets::mouse_admission_test_fixture();
    for (mode, expected) in [
        (2, BusinessAction::Trade),
        (3, BusinessAction::Convert { selected_label: 7 }),
        (4, BusinessAction::Demolish),
    ] {
        for interrupt in [false, true] {
            let mut view = business_view();
            view.operations.mode = mode;
            view.operations.selected = Some(0);
            view.pointer = Some([270, 164]);
            if interrupt {
                business_event(&mut view, &assets, MouseButton::Left, true);
                assert!(view.operations.captured());
            }
            business_event(&mut view, &assets, MouseButton::Right, true);
            assert_eq!(view.operations.captured(), interrupt);
            super::super::management::held(&mut view, &assets, false);
            business_click(&mut view, &assets);
            assert_eq!(view.operations.action, None);
            business_event(&mut view, &assets, MouseButton::Right, false);
            business_event(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(
                view.operations.action,
                interrupt.then_some(expected),
                "an armed release survives Right override"
            );
            business_click(&mut view, &assets);
            assert_eq!(view.operations.action, Some(expected));
        }
    }
}

fn planner_event(view: &mut Inspection, button: MouseButton, pressed: bool) {
    view.track_panel_right_button(button, pressed);
    let planning = view.planning.as_mut().unwrap();
    planning.pointer(view.pointer);
    planning_mouse(
        planning,
        view.pointer,
        view.toolbar_right_held,
        button,
        pressed,
    );
}

#[test]
fn right_override_blocks_planner_dispatch_and_retains_armed_release_actions() {
    for cancel in [false, true] {
        for interrupt in [false, true] {
            let mut view = view();
            view.planning = Some(crate::build_view::State::mouse_admission_test_fixture());
            view.pointer = Some(if cancel { [290, 550] } else { [140, 550] });
            if interrupt {
                planner_event(&mut view, MouseButton::Left, true);
                assert!(view.planning.as_ref().unwrap().tutorial_control_pressed());
            }
            planner_event(&mut view, MouseButton::Right, true);
            assert_eq!(
                view.planning.as_ref().unwrap().tutorial_control_pressed(),
                interrupt
            );
            for pressed in [true, false] {
                planner_event(&mut view, MouseButton::Left, pressed);
            }
            let planning = view.planning.as_ref().unwrap();
            assert!(!planning.submit && !planning.close);
            planner_event(&mut view, MouseButton::Right, false);
            planner_event(&mut view, MouseButton::Left, false);
            let planning = view.planning.as_ref().unwrap();
            assert_eq!(planning.close, interrupt && cancel);
            assert_eq!(planning.submit, interrupt && !cancel);
            if interrupt {
                continue;
            }
            for pressed in [true, false] {
                planner_event(&mut view, MouseButton::Left, pressed);
            }
            let planning = view.planning.as_ref().unwrap();
            assert_eq!(planning.close, cancel);
            assert_eq!(planning.submit, !cancel);
        }
    }
}

fn auction() -> openmt2001::auction_panel::Auction {
    openmt2001::auction_panel::Auction {
        visible: true,
        hidden_bid_toggle_enabled: true,
        controls: crate::auction_controls::State {
            buttons_enabled: 0b1_1111,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn auction_event(
    view: &mut Inspection,
    assets: &crate::auction_panel::Assets,
    auction: &openmt2001::auction_panel::Auction,
    button: MouseButton,
    pressed: bool,
) -> Option<u32> {
    // Same early capture retirement and left-edge route as Intro's dispatcher.
    view.track_panel_right_button(button, pressed);
    if button != MouseButton::Left {
        return None;
    }
    auction_mouse(
        &mut view.auction_panel,
        assets,
        auction,
        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
        view.toolbar_right_held,
        pressed,
    )
}

#[test]
fn auction_right_override_blocks_dispatch_and_retains_interrupted_release_arming() {
    let assets = crate::auction_panel::Assets::input_test_fixture();
    let auction = auction();
    for index in 0..6 {
        for interrupt in [false, true] {
            let mut view = view();
            view.pointer = Some([if index == 5 { 380 } else { 40 + index * 60 }, 60]);
            if interrupt {
                auction_event(&mut view, &assets, &auction, MouseButton::Left, true);
                assert!(view.auction_panel.tutorial_control_pressed());
            }
            auction_event(&mut view, &assets, &auction, MouseButton::Right, true);
            assert_eq!(view.auction_panel.tutorial_control_pressed(), interrupt);
            for pressed in [true, false] {
                assert_eq!(
                    auction_event(&mut view, &assets, &auction, MouseButton::Left, pressed),
                    None
                );
                assert_eq!(view.auction_panel.tutorial_control_pressed(), interrupt);
                assert!(
                    !view
                        .auction_panel
                        .pointer_click_cue(&assets, &auction, Some([20., 30.]))
                );
            }
            auction_event(&mut view, &assets, &auction, MouseButton::Right, false);
            assert_eq!(
                auction_event(&mut view, &assets, &auction, MouseButton::Left, false),
                interrupt.then_some(index as u32),
                "right override retains the armed release"
            );
            auction_event(&mut view, &assets, &auction, MouseButton::Left, true);
            assert_eq!(
                auction_event(&mut view, &assets, &auction, MouseButton::Left, false),
                Some(index as u32)
            );
        }
    }
}

#[test]
fn auction_drag_keeps_captured_feedback_and_cancels_an_outside_release() {
    let assets = crate::auction_panel::Assets::input_test_fixture();
    let auction = auction();
    let point = |index: usize| {
        [
            if index == 5 {
                190.
            } else {
                20. + index as f32 * 30.
            },
            30.,
        ]
    };
    for index in 0..6 {
        let neighbour = (index + 1) % 6;
        let mut view = view();
        view.pointer = Some(point(index).map(|p| (p * 2.) as i32));
        assert_eq!(
            view.auction_panel
                .button_feedback(&assets, &auction, Some(point(index))),
            (Some(index), false)
        );
        for release in [None, Some(point(neighbour)), Some(point(index))] {
            assert_eq!(
                auction_event(&mut view, &assets, &auction, MouseButton::Left, true),
                None
            );
            assert!(
                view.auction_panel
                    .pointer_click_cue(&assets, &auction, Some(point(index)))
            );
            for pointer in [
                None,
                Some([300., 200.]),
                Some(point(neighbour)),
                Some(point(index)),
            ] {
                view.pointer = pointer.map(|p| p.map(|v| (v * 2.) as i32));
                // These are the live cursor cue and draw preparation producers.
                assert!(
                    !view
                        .auction_panel
                        .pointer_click_cue(&assets, &auction, pointer)
                );
                assert_eq!(
                    view.auction_panel
                        .button_feedback(&assets, &auction, pointer),
                    (Some(index), true),
                    "held feedback must stay on the captured control"
                );
            }
            view.pointer = release.map(|p| p.map(|v| (v * 2.) as i32));
            assert_eq!(
                auction_event(&mut view, &assets, &auction, MouseButton::Left, false),
                (release == Some(point(index))).then_some(index as u32)
            );
            assert!(!view.auction_panel.tutorial_control_pressed());
            assert!(
                !view
                    .auction_panel
                    .pointer_click_cue(&assets, &auction, release)
            );
            assert_eq!(
                view.auction_panel
                    .button_feedback(&assets, &auction, release),
                (
                    release.map(|_| if release == Some(point(index)) {
                        index
                    } else {
                        neighbour
                    }),
                    false
                )
            );
            assert_eq!(
                auction_event(&mut view, &assets, &auction, MouseButton::Left, false),
                None,
                "release cannot activate twice"
            );
            view.pointer = Some(point(index).map(|p| (p * 2.) as i32));
        }
    }
}

#[test]
fn surviving_prompt_admits_exposed_property_controls_after_dismissal() {
    use crate::intro::{dialog_keys, process_frontend::PhysicalSample};
    use winit::keyboard::{KeyCode, PhysicalKey};
    let scratch = openmt2001::fixtures::ScratchDirectory::new("PROPERTY_PROMPT_HANDOFF");
    let menu = crate::menu::Menu::panel_admission_test_fixture(&scratch.0);
    let blocks = [block()];
    let mut view = view();
    view.selected = Some(crate::selection::Hit {
        category: 0,
        building: None,
    });
    view.toolbar_bounds = [
        [10., 20., 30., 40.],
        [10., 50., 30., 70.],
        [10., 80., 30., 100.],
    ];
    let mut category = [0; 380];
    category[0x74] = 1;
    category[0x78..0x7c].copy_from_slice(&2u32.to_le_bytes());
    view.block_information = Some(report(&category));
    let (sender, _requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.player_panels = [true; 2];
    status.tutorial_enabled_controls.clear();
    view.live_status = Some(status);
    for context in [17, 29] {
        view.prompts.submit(crate::prompt::Request {
            script: None,
            dialog: Some(crate::human_dialog::Dialog {
                button_count: 1,
                context,
                timeout: false,
                ..Default::default()
            }),
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
        });
    }
    let mut keys = dialog_keys::Input::default();
    keys.event1(Some(&mut view.prompts.lock()));
    assert!(view.prompts.blocks_controls());
    view.pointer = Some([40, 60]);
    for down in [true, false] {
        assert_eq!(
            view.ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, down)
                .unwrap()
                .2,
            None
        );
    }
    keys.physical(PhysicalSample::Key {
        key: PhysicalKey::Code(KeyCode::Enter),
        down: true,
        repeat: false,
    });
    keys.event1(Some(&mut view.prompts.lock()));
    assert_eq!(view.prompts.take_dialog_replies()[0].context, 17);
    view.prompts.finish_dismiss(vec![]);
    assert!(view.prompts.visible());
    assert!(!view.prompts.blocks_controls());
    for action in Action::ALL {
        let [l, t, r, b] = view.toolbar_bounds[action.index()];
        view.pointer = Some([(l + r) as i32, (t + b) as i32]);
        assert!(
            !menu
                .prompt_assets()
                .input_occupied([(l + r) * 0.5, (t + b) * 0.5], [0.; 2])
        );
        assert_eq!(
            view.ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, true)
                .unwrap()
                .2,
            None
        );
        assert_eq!(
            view.ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, false)
                .unwrap()
                .2,
            Some(action)
        );
    }
    view.live_status.as_mut().unwrap().tutorial_session = true;
    for down in [true, false] {
        assert_eq!(
            view.ordinary_toolbar_mouse(&menu, &blocks, MouseButton::Left, down)
                .unwrap()
                .2,
            None
        );
    }
    view.pointer = Some([640, 580]);
    assert!(
        !view.toolbar_policy(&menu, &blocks, true).unwrap().shown,
        "the surviving prompt still owns its occupied area"
    );
}
fn card_event(
    view: &mut Inspection,
    assets: &crate::card_panel::Assets,
    button: MouseButton,
    pressed: bool,
) {
    view.track_panel_right_button(button, pressed);
    view.card_mouse(assets, button, pressed);
}

fn assert_card_request(requests: &mpsc::Receiver<FreshRequest>, index: i32) {
    use openmt2001::session::cards::Action as CardAction;
    let FreshRequest::Card(action) = requests.try_recv().unwrap() else {
        panic!("expected card action")
    };
    match action {
        CardAction::Open => assert_eq!(index, 4),
        CardAction::Button { event, button } => {
            assert_eq!(event, 12);
            assert_eq!(button, index as u32);
        }
        _ => panic!("unexpected card action"),
    }
    assert!(requests.try_recv().is_err());
}

#[test]
fn card_right_override_blocks_dispatch_and_retains_armed_release_actions() {
    let assets = crate::card_panel::Assets::mouse_admission_test_fixture();
    for index in 0..5 {
        for interrupt in [false, true] {
            for suppressed_left_edges in [false, true] {
                let mut view = view();
                let (sender, requests) = mpsc::channel();
                view._fresh_session = Some(sender);
                let mut status = crate::live_host::Status::routing_test_fixture();
                status.card_entry = crate::card_panel::Entry {
                    enabled: true,
                    mode: 1,
                    target: false,
                };
                status.card = Some(crate::card_panel::Panel {
                    card: 9,
                    body: 7,
                    amount: None,
                    buttons: [true; 4],
                });
                view.live_status = Some(status);
                view.pointer = Some([if index == 4 { 210 } else { index * 40 + 10 }, 30]);
                if interrupt {
                    card_event(&mut view, &assets, MouseButton::Left, true);
                }
                card_event(&mut view, &assets, MouseButton::Right, true);
                assert_eq!(view.card_input.captured(), interrupt);
                if suppressed_left_edges {
                    for pressed in [true, false] {
                        card_event(&mut view, &assets, MouseButton::Left, pressed);
                    }
                }
                assert!(requests.try_recv().is_err());
                card_event(&mut view, &assets, MouseButton::Right, false);
                card_event(&mut view, &assets, MouseButton::Left, false);
                if interrupt {
                    assert_card_request(&requests, index);
                } else {
                    assert!(requests.try_recv().is_err());
                }
                card_event(&mut view, &assets, MouseButton::Left, false);
                assert!(requests.try_recv().is_err());
                for pressed in [true, false] {
                    card_event(&mut view, &assets, MouseButton::Left, pressed);
                }
                assert_card_request(&requests, index);
            }
        }
    }
}

fn comparison_view() -> crate::comparison::View {
    crate::comparison::View::new(openmt2001::comparison::Data {
        objective: 0,
        rows: (0..6).map(|i| (i, [i as f32; 9])).collect(),
    })
}
fn comparison_event(
    view: &mut Inspection,
    assets: &crate::comparison::Assets,
    button: MouseButton,
    down: bool,
    chat_only: bool,
) -> (Option<usize>, Option<usize>) {
    view.track_panel_right_button(button, down);
    if button != MouseButton::Left {
        return (None, None);
    }
    comparison_mouse(
        view.comparison.as_mut().unwrap(),
        assets,
        view.pointer,
        view.toolbar_right_held,
        down,
        chat_only,
        view.live_status.as_ref(),
    )
}
#[test]
fn comparison_right_override_blocks_dispatch_and_retains_armed_release_actions() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    for chat_only in [false, true] {
        for index in 0..9 {
            if chat_only && index < 3 {
                continue;
            }
            for interrupt in [false, true] {
                for suppressed_left_edges in [false, true] {
                    let mut view = view();
                    let mut comparison = comparison_view();
                    comparison.state.open = true;
                    let mode = comparison.state.mode;
                    view.comparison = Some(comparison);
                    view.pointer = Some([30 + index * 38, 630]);
                    if interrupt {
                        comparison_event(&mut view, &assets, MouseButton::Left, true, chat_only);
                    }
                    comparison_event(&mut view, &assets, MouseButton::Right, true, chat_only);
                    assert_eq!(
                        view.comparison
                            .as_ref()
                            .unwrap()
                            .input_feedback_test_value(),
                        (None, None)
                    );
                    assert_eq!(
                        view.comparison.as_ref().unwrap().pressed(),
                        interrupt && index < 3
                    );
                    if suppressed_left_edges {
                        for down in [true, false] {
                            assert_eq!(
                                comparison_event(
                                    &mut view,
                                    &assets,
                                    MouseButton::Left,
                                    down,
                                    chat_only
                                ),
                                (None, None)
                            );
                        }
                    }
                    assert!(view.comparison.as_ref().unwrap().state.open);
                    assert_eq!(view.comparison.as_ref().unwrap().state.mode, mode);
                    comparison_event(&mut view, &assets, MouseButton::Right, false, chat_only);
                    let (activated, player) =
                        comparison_event(&mut view, &assets, MouseButton::Left, false, chat_only);
                    assert_eq!(
                        activated,
                        (interrupt && index < 3).then_some(index as usize)
                    );
                    assert_eq!(player.is_some(), interrupt && index >= 3);
                    assert_eq!(
                        comparison_event(&mut view, &assets, MouseButton::Left, false, chat_only),
                        (None, None)
                    );
                    // Restore the starting layout after a retained collapse.
                    view.comparison.as_mut().unwrap().state.open = true;
                    comparison_event(&mut view, &assets, MouseButton::Left, true, chat_only);
                    let (activated, player) =
                        comparison_event(&mut view, &assets, MouseButton::Left, false, chat_only);
                    if index < 3 {
                        assert_eq!(activated, Some(index as usize));
                    } else {
                        assert!(player.is_some());
                    }
                }
            }
        }
    }
}

#[test]
fn vote_right_override_blocks_dispatch_and_retains_armed_release_actions() {
    let assets = crate::market_share_panel::Assets::mouse_admission_test_fixture();
    for interrupt in [false, true] {
        for suppressed_left_edges in [false, true] {
            let mut view = view();
            view.pointer = Some([30, 30]);
            if interrupt {
                assert!(!view.market_share_mouse(&assets, true));
            }
            view.track_panel_right_button(MouseButton::Right, true);
            if suppressed_left_edges {
                for down in [true, false] {
                    assert!(!view.market_share_mouse(&assets, down));
                }
            }
            view.track_panel_right_button(MouseButton::Right, false);
            assert_eq!(view.market_share_mouse(&assets, false), interrupt);
            assert!(!view.market_share_mouse(&assets, false));
            assert!(!view.market_share_mouse(&assets, true));
            assert!(view.market_share_mouse(&assets, false));
            assert!(!view.market_share_mouse(&assets, false));
            view.pointer = None;
            assert!(!view.market_share_mouse(&assets, true));
            assert!(!view.market_share_mouse(&assets, false));
        }
    }
}

#[test]
fn poll_entry_mouse_clears_an_existing_strategic_selection_before_draw_sampling() {
    let assets = crate::locator::Assets::routing_test_fixture();
    let mut locator = crate::locator::refresh_ui_tests::fresh();
    locator.attach_polls(Some(std::array::from_fn(|_| {
        openmt2001::consumer_poll::Poll {
            counts: [0; 32],
            residents: 7,
        }
    })));
    let mut selected = Some(crate::selection::Hit {
        category: 7,
        building: None,
    });
    locator.sync_poll_selection(Some(7));
    assert_eq!(locator.poll_selection_test_value(), None);
    let scene = Scene::routing_test_fixture();
    for down in [true, false] {
        assert!(
            super::super::locator_input::Route {
                locator: &mut locator,
                assets: &assets,
                point: Some([32, 274]),
                enabled: true,
                right_held: false,
            }
            .button_with_selection(&scene, down, &mut selected)
            .is_some()
        );
        if down {
            assert!(selected.is_some());
        }
    }
    assert!(locator.poll_active());
    assert_eq!(selected, None);
    locator.sync_poll_selection(selected.map(|hit| hit.category));
    assert_eq!(locator.poll_selection_test_value(), None);
    // A subsequent property request populates the poll normally.
    selected = Some(crate::selection::Hit {
        category: 11,
        building: None,
    });
    locator.sync_poll_selection(selected.map(|hit| hit.category));
    assert_eq!(locator.poll_selection_test_value(), Some(11));
    // Releasing the active tab is outside this entry/reset behavior.
    for down in [true, false] {
        super::super::locator_input::Route {
            locator: &mut locator,
            assets: &assets,
            point: Some([32, 274]),
            enabled: true,
            right_held: false,
        }
        .button_with_selection(&scene, down, &mut selected);
    }
    assert_eq!(selected.unwrap().category, 11);
}

#[test]
fn poll_entry_mouse_preserves_native_nonzero_phase_and_authoritative_requests() {
    let scene = Scene::routing_test_fixture();
    for phase in [0, 4] {
        let (mut locator, assets) = crate::locator::strategic::retained_input_tests::fixture();
        locator.strategic_mut().unwrap().poll_phase = phase;
        locator.strategic_mut().unwrap().field460 = 11;
        let mut selected = Some(crate::selection::Hit {
            category: 7,
            building: None,
        });
        for down in [true, false] {
            super::super::locator_input::Route {
                locator: &mut locator,
                assets: &assets,
                point: Some([32, 274]),
                enabled: true,
                right_held: false,
            }
            .button_with_selection(&scene, down, &mut selected);
        }
        assert!(locator.poll_active());
        assert_eq!(selected.map(|hit| hit.category), (phase != 0).then_some(7));
        assert_eq!(
            locator.strategic().unwrap().field460,
            if phase == 0 { u32::MAX } else { 11 }
        );
        locator.sync_poll_selection(Some(9));
        assert_eq!(
            locator.strategic().unwrap().field460,
            if phase == 0 { u32::MAX } else { 11 }
        );
    }
}

#[test]
fn tutorial_locked_comparison_and_compass_keep_ordinary_pointer_feedback() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    let mut view = view();
    let mut comparison = comparison_view();
    comparison.state.open = true;
    view.comparison = Some(comparison);
    view.navigation_bounds = [230., 310., 240., 320.];
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.player_panels = [true; 2];
    status.tutorial_session = true;
    status.tutorial_controls.all_disabled = true;
    view.live_status = Some(status);
    for enabled in [
        vec![],
        vec![77],
        vec![78],
        vec![76],
        vec![73],
        vec![73, 76, 77, 78],
    ] {
        view.live_status.as_mut().unwrap().tutorial_enabled_controls = enabled.clone();
        for button in 0..3 {
            view.pointer = Some([30 + button as i32 * 38, 630]);
            view.comparison_feedback(&assets);
            assert_eq!(
                view.comparison
                    .as_ref()
                    .unwrap()
                    .input_feedback_test_value()
                    .0,
                enabled.contains(&(76 + button as u32)).then_some(button)
            );
        }
        view.pointer = Some([470, 630]);
        for pressed in [false, true] {
            view.navigation_pressed = pressed;
            assert_eq!(
                view.navigation_feedback(),
                if enabled.contains(&73) {
                    if pressed { 2 } else { 1 }
                } else {
                    0
                }
            );
        }
    }
    view.live_status.as_mut().unwrap().tutorial_enabled_controls = vec![78];
    view.comparison.as_mut().unwrap().state.open = false;
    view.strategic = true;
    view.pointer = Some([106, 630]);
    view.comparison_feedback(&assets);
    assert!(view.comparison.as_ref().unwrap().state.open);
    assert_eq!(
        view.comparison
            .as_ref()
            .unwrap()
            .input_feedback_test_value()
            .0,
        Some(2)
    );
}

#[test]
fn tutorial_comparison_mouse_admits_only_the_individually_enabled_child() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    for enabled in [vec![], vec![77, 78], vec![76], vec![78], vec![76, 77, 78]] {
        for button in 0..3 {
            let mut view = view();
            let mut comparison = comparison_view();
            comparison.state.open = true;
            let mode = comparison.state.mode;
            view.comparison = Some(comparison);
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.player_panels = [true; 2];
            status.tutorial_session = true;
            status.tutorial_controls.all_disabled = true;
            status.tutorial_enabled_controls = enabled.clone();
            view.live_status = Some(status);
            view.pointer = Some([30 + button as i32 * 38, 630]);
            assert_eq!(
                view.comparison_tutorial_hit(&assets),
                enabled.contains(&(76 + button as u32))
            );
            comparison_event(&mut view, &assets, MouseButton::Left, true, false);
            let (activated, player) =
                comparison_event(&mut view, &assets, MouseButton::Left, false, false);
            let allowed = enabled.contains(&(76 + button as u32));
            assert_eq!(activated, allowed.then_some(button));
            assert_eq!(player, None);
            let comparison = view.comparison.as_ref().unwrap();
            assert_eq!(comparison.state.open, !(button == 0 && allowed));
            assert_eq!(comparison.state.mode == mode, button == 0 || !allowed);
        }
    }
}

#[test]
fn tutorial_comparison_mouse_retires_a_press_if_the_child_is_disabled_before_release() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    let mut view = view();
    let mut comparison = comparison_view();
    comparison.state.open = true;
    view.comparison = Some(comparison);
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.tutorial_session = true;
    status.tutorial_controls.all_disabled = true;
    status.tutorial_enabled_controls = vec![77];
    view.live_status = Some(status);
    view.pointer = Some([68, 630]);
    comparison_event(&mut view, &assets, MouseButton::Left, true, false);
    assert!(view.comparison.as_ref().unwrap().pressed());
    view.live_status
        .as_mut()
        .unwrap()
        .tutorial_enabled_controls
        .clear();
    assert_eq!(
        comparison_event(&mut view, &assets, MouseButton::Left, false, false),
        (None, None)
    );
    view.live_status.as_mut().unwrap().tutorial_enabled_controls = vec![77];
    assert_eq!(
        comparison_event(&mut view, &assets, MouseButton::Left, false, false),
        (None, None)
    );
}

#[test]
fn comparison_portrait_release_resolves_the_current_player_in_the_armed_rank_slot() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    for chat_only in [false, true] {
        for replace_scene in [false, true] {
            for same_slot in [false, true] {
                let mut view = view();
                let mut comparison = comparison_view();
                comparison.state.open = true;
                let mode = comparison.state.mode;
                view.comparison = Some(comparison);
                let point = [144, 630]; // First ranked portrait in invented geometry.
                view.pointer = Some(point);
                let old_player = assets
                    .player_at(view.comparison.as_ref().unwrap(), point)
                    .unwrap();
                comparison_event(&mut view, &assets, MouseButton::Left, true, chat_only);
                let mut data = view.comparison.as_ref().unwrap().data.clone();
                for (player, values) in &mut data.rows {
                    *values = [(20 - *player) as f32; 9];
                }
                if replace_scene {
                    let mut fresh = crate::comparison::View::new(data);
                    fresh.retain_ui_from(view.comparison.as_ref().unwrap());
                    view.comparison = Some(fresh);
                } else {
                    let presentation =
                        openmt2001::comparison::Presentation::new(&data.values(mode));
                    view.comparison.as_mut().unwrap().apply_live(
                        &openmt2001::comparison::Snapshot {
                            data,
                            mode,
                            up: [[true; 6]; 9],
                            presentation,
                        },
                    );
                }
                let current_player = assets
                    .player_at(view.comparison.as_ref().unwrap(), point)
                    .unwrap();
                assert_ne!(current_player, old_player);
                if !same_slot {
                    view.pointer = Some([182, 630]);
                }
                let (_, player) =
                    comparison_event(&mut view, &assets, MouseButton::Left, false, chat_only);
                assert_eq!(player, same_slot.then_some(current_player));
                assert_eq!(
                    comparison_event(&mut view, &assets, MouseButton::Left, false, chat_only),
                    (None, None)
                );
            }
        }
    }
}

#[test]
fn right_override_retained_card_comparison_and_vote_latches_reject_outside_releases() {
    let card = crate::card_panel::Assets::mouse_admission_test_fixture();
    let comparison = crate::comparison::Assets::mouse_admission_test_fixture();
    let vote = crate::market_share_panel::Assets::mouse_admission_test_fixture();
    let mut view = view();
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.card_entry = crate::card_panel::Entry {
        enabled: true,
        mode: 1,
        target: false,
    };
    view.live_status = Some(status);
    view.pointer = Some([210, 30]);
    card_event(&mut view, &card, MouseButton::Left, true);
    card_event(&mut view, &card, MouseButton::Right, true);
    card_event(&mut view, &card, MouseButton::Right, false);
    view.pointer = None;
    card_event(&mut view, &card, MouseButton::Left, false);
    assert!(requests.try_recv().is_err());
    assert!(!view.card_input.captured());
    view.comparison = Some(comparison_view());
    for index in [1, 3] {
        view.pointer = Some([30 + index * 38, 630]);
        comparison_event(&mut view, &comparison, MouseButton::Left, true, false);
        comparison_event(&mut view, &comparison, MouseButton::Right, true, false);
        comparison_event(&mut view, &comparison, MouseButton::Right, false, false);
        view.pointer = None;
        assert_eq!(
            comparison_event(&mut view, &comparison, MouseButton::Left, false, false),
            (None, None)
        );
    }
    view.pointer = Some([30, 30]);
    assert!(!view.market_share_mouse(&vote, true));
    view.track_panel_right_button(MouseButton::Right, true);
    view.track_panel_right_button(MouseButton::Right, false);
    view.pointer = None;
    assert!(!view.market_share_mouse(&vote, false));
}

#[test]
fn ranked_portrait_images_follow_the_armed_slot_through_refresh_and_override() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    let mut view = view();
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.player_panels = [true; 2];
    status.network_enabled = true;
    view.live_status = Some(status);
    view.comparison = Some(comparison_view());
    view.pointer = Some([144, 630]);
    view.comparison_feedback(&assets);
    assert_eq!(
        view.comparison.as_ref().unwrap().portrait_feedback(),
        Some((5, 2))
    );
    comparison_event(&mut view, &assets, MouseButton::Left, true, false);
    assert_eq!(
        view.comparison.as_ref().unwrap().portrait_feedback(),
        Some((5, 1))
    );
    let comparison = view.comparison.as_mut().unwrap();
    let mut data = comparison.data.clone();
    for (player, values) in &mut data.rows {
        *values = [(20 - *player) as f32; 9];
    }
    let mode = comparison.state.mode;
    let presentation = openmt2001::comparison::Presentation::new(&data.values(mode));
    comparison.apply_live(&openmt2001::comparison::Snapshot {
        data,
        mode,
        up: [[true; 6]; 9],
        presentation,
    });
    assert_eq!(comparison.portrait_feedback(), Some((0, 1)));
    comparison_event(&mut view, &assets, MouseButton::Right, true, false);
    view.comparison_feedback(&assets);
    assert_eq!(view.comparison.as_ref().unwrap().portrait_feedback(), None);
    assert_eq!(
        comparison_event(&mut view, &assets, MouseButton::Left, false, false),
        (None, None)
    );
    comparison_event(&mut view, &assets, MouseButton::Right, false, false);
    view.comparison_feedback(&assets);
    assert_eq!(
        view.comparison.as_ref().unwrap().portrait_feedback(),
        Some((0, 1))
    );
    assert_eq!(
        comparison_event(&mut view, &assets, MouseButton::Left, false, false),
        (None, Some(0))
    );
    assert_eq!(
        view.comparison.as_ref().unwrap().portrait_feedback(),
        Some((0, 2))
    );
    assert_eq!(
        comparison_event(&mut view, &assets, MouseButton::Left, false, false),
        (None, None)
    );
}

#[test]
fn tutorial_comparison_feedback_waits_for_the_open_frame_and_survives_override() {
    let assets = crate::comparison::Assets::mouse_admission_test_fixture();
    let mut view = view();
    let mut comparison = comparison_view();
    comparison.state.open = false;
    for _ in 0..9 {
        comparison.advance_animation();
    }
    comparison.state.open = true;
    let mode = comparison.state.mode;
    view.comparison = Some(comparison);
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.player_panels = [true; 2];
    status.tutorial_session = true;
    status.tutorial_controls.all_disabled = true;
    status.tutorial_enabled_controls = vec![77];
    view.live_status = Some(status);
    view.pointer = Some([68, 630]);
    for _ in 0..8 {
        view.comparison.as_mut().unwrap().advance_animation();
        view.comparison_feedback(&assets);
        assert_eq!(
            view.comparison
                .as_ref()
                .unwrap()
                .input_feedback_test_value(),
            (None, None)
        );
        for down in [true, false] {
            assert_eq!(
                comparison_event(&mut view, &assets, MouseButton::Left, down, false),
                (None, None)
            );
        }
        assert_eq!(view.comparison.as_ref().unwrap().state.mode, mode);
    }
    view.comparison.as_mut().unwrap().advance_animation();
    view.comparison_feedback(&assets);
    assert_eq!(
        view.comparison
            .as_ref()
            .unwrap()
            .input_feedback_test_value(),
        (Some(1), None)
    );
    comparison_event(&mut view, &assets, MouseButton::Left, true, false);
    comparison_event(&mut view, &assets, MouseButton::Right, true, false);
    view.comparison_feedback(&assets);
    assert_eq!(
        view.comparison
            .as_ref()
            .unwrap()
            .input_feedback_test_value(),
        (None, None)
    );
    comparison_event(&mut view, &assets, MouseButton::Right, false, false);
    view.comparison_feedback(&assets);
    assert_eq!(
        view.comparison
            .as_ref()
            .unwrap()
            .input_feedback_test_value(),
        (Some(1), Some(1))
    );
    view.live_status
        .as_mut()
        .unwrap()
        .tutorial_enabled_controls
        .clear();
    view.comparison_feedback(&assets);
    assert_eq!(
        view.comparison
            .as_ref()
            .unwrap()
            .input_feedback_test_value(),
        (None, None)
    );
    assert_eq!(
        comparison_event(&mut view, &assets, MouseButton::Left, false, false),
        (None, None)
    );
}

#[test]
fn vote_hover_and_pressed_images_clear_on_override_without_losing_the_release_latch() {
    let assets = crate::market_share_panel::Assets::mouse_admission_test_fixture();
    let mut view = view();
    view.pointer = Some([30, 30]);
    let normal = view.market_share_panel.button_image();
    view.market_share_panel
        .move_pointer(&assets, Some([15., 15.]));
    let hover = view.market_share_panel.button_image();
    assert_ne!(normal, hover);
    assert!(!view.market_share_mouse(&assets, true));
    let pressed = view.market_share_panel.button_image();
    assert_ne!(pressed, normal);
    assert_ne!(pressed, hover);
    view.track_panel_right_button(MouseButton::Right, true);
    assert_eq!(view.market_share_panel.button_image(), normal);
    for down in [true, false] {
        assert!(!view.market_share_mouse(&assets, down));
    }
    assert_eq!(view.market_share_panel.button_image(), normal);
    view.track_panel_right_button(MouseButton::Right, false);
    assert!(view.market_share_mouse(&assets, false));
    assert_eq!(view.market_share_panel.button_image(), hover);
    assert!(!view.market_share_mouse(&assets, false));
}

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

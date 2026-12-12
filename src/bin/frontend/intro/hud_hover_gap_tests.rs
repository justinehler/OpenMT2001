//! Hover gaps of the top-right auction strip and the left panel header,
//! driven through the cursor, caption and world-pick admission the window
//! uses. All geometry and text here is invented.
use super::*;

const HEADER: [f32; 4] = [30., 5., 180., 29.];

fn view() -> Inspection {
    let mut view = camera_live::host_primary_containing_tests::inspection_products(
        Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    );
    view.live_status = Some(crate::live_host::Status::routing_test_fixture());
    view
}

fn notice() -> crate::auction_notice::Notice {
    crate::auction_notice::Notice {
        category: 0,
        character: 0,
        actor: [0; 96],
        amount: 100,
        seconds: Some(7),
    }
}

/// Inspection pointers are doubled logical coordinates.
fn at(view: &mut Inspection, point: [f32; 2]) {
    view.pointer = Some(point.map(|v| (v * 2.) as i32));
}

#[test]
fn auction_strip_button_gives_hand_and_open_caption_and_the_rest_of_the_strip_gives_none() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("HUD_HOVER_GAP");
    let menu = crate::menu::Menu::hud_hover_test_fixture(&scratch.0, HEADER);
    let time = crate::time_panel::Assets::routing_test_fixture();
    let mut view = view();
    view.auction_notice.update(Some(notice()));
    let hand = |view: &Inspection| view.hud_control_cursor_hover(&time, Some(&menu));
    let caption = |view: &Inspection| {
        view.hud_tooltip(&time, Some(&menu))
            .map(|(_, identifier)| identifier)
    };
    // The button (the gavel).
    at(&mut view, [590., 127.]);
    assert!(hand(&view));
    assert_eq!(caption(&view), Some(1));
    // The countdown number and the rival token under it: arrow, no caption.
    for point in [[590., 157.], [590., 190.]] {
        at(&mut view, point);
        assert!(!hand(&view));
        assert_eq!(caption(&view), None);
    }
    // Beside the strip.
    at(&mut view, [300., 300.]);
    assert!(!hand(&view));
    assert_eq!(caption(&view), None);
    // Pressing and releasing the button opens the strip: its caption turns
    // to the close text, as on the other panels' toggles.
    at(&mut view, [590., 127.]);
    let point = view.pointer.map(|p| p.map(|v| v as f32 * 0.5));
    view.auction_notice
        .mouse(menu.auction_notice_assets(), point, true);
    view.auction_notice
        .mouse(menu.auction_notice_assets(), point, false);
    assert!(view.auction_notice.expanded());
    assert!(hand(&view));
    assert_eq!(caption(&view), Some(2));
    // A tutorial that disabled every control takes the hover away, as it
    // takes the click.
    view.live_status
        .as_mut()
        .unwrap()
        .tutorial_controls
        .all_disabled = true;
    assert!(!hand(&view));
    assert_eq!(caption(&view), None);
    view.live_status
        .as_mut()
        .unwrap()
        .tutorial_controls
        .all_disabled = false;
    // No pending auction, no strip.
    view.auction_notice.update(None);
    assert!(!hand(&view));
    assert_eq!(caption(&view), None);
}

#[test]
fn auction_strip_swallows_the_world_hover_over_its_whole_rectangle() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("HUD_HOVER_GAP");
    let menu = crate::menu::Menu::hud_hover_test_fixture(&scratch.0, HEADER);
    let time = crate::time_panel::Assets::routing_test_fixture();
    let mut view = view();
    let world = |view: &Inspection| view.world_caption_pointer(&time, Some(&menu));
    let locked = |view: &Inspection| view.controller_ui_lock(&time, Some(&menu));
    // Without a pending auction the same spots belong to the city.
    for point in [[590., 127.], [590., 157.], [590., 190.]] {
        at(&mut view, point);
        assert!(world(&view).is_some());
        assert!(!locked(&view));
    }
    view.auction_notice.update(Some(notice()));
    for point in [[590., 127.], [590., 157.], [590., 190.], [562., 112.]] {
        at(&mut view, point);
        assert!(world(&view).is_none(), "{point:?}");
        assert!(locked(&view), "{point:?}");
    }
    // Just outside the compact strip the city is hovered again.
    for point in [[550., 157.], [590., 215.]] {
        at(&mut view, point);
        assert!(world(&view).is_some(), "{point:?}");
        assert!(!locked(&view), "{point:?}");
    }
}

#[test]
fn left_panel_header_strip_gives_the_control_cursor_while_the_panel_is_open() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("HUD_HOVER_GAP");
    let menu = crate::menu::Menu::hud_hover_test_fixture(&scratch.0, HEADER);
    let mut view = view();
    view.live_status.as_mut().unwrap().player_panels[0] = true;
    let hand = |view: &Inspection| view.control_cursor_hover(&menu, &[]);
    // Title text, icon area and the strip's far end.
    for point in [[105., 17.], [46., 17.], [175., 28.]] {
        at(&mut view, point);
        assert!(hand(&view), "{point:?}");
    }
    // Below the strip is the panel body: an arrow.
    at(&mut view, [105., 60.]);
    assert!(!hand(&view));
    // The strip's edges follow the control cursor rule (horizontal edges out).
    at(&mut view, [180., 17.]);
    assert!(!hand(&view));
    // A business body keeps the same header.
    view.operations.select(Some(2));
    assert!(view.operations.building.is_some());
    at(&mut view, [105., 17.]);
    assert!(hand(&view));
    view.operations.select(None);
    // A collapsed panel has no header.
    at(&mut view, [105., 17.]);
    view.details_visible = false;
    assert!(!hand(&view));
    view.details_visible = true;
    assert!(hand(&view));
    // The strip never carries a caption of its own.
    assert!(view.panel_tooltip(&menu, &[]).is_none());
    // A tutorial that disabled every control takes the cursor away.
    view.live_status
        .as_mut()
        .unwrap()
        .tutorial_controls
        .all_disabled = true;
    assert!(!hand(&view));
}

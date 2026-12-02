//! Invented data through the window's public pointer, button and UI tick routes.
use super::*;

fn tick(menu: &mut Menu) {
    menu.desktop_ui_event1(desktop_quit::Sample::default(), true);
}

#[test]
fn load_track_waits_for_held_capture_and_can_repick_before_it() {
    let scratch = tempfile::tempdir().unwrap();
    let mut menu = Menu::routing_test_fixture(scratch.path());
    menu.profile.visible = false;
    menu.load = crate::load::Load::held_arrow_test_fixture();
    let track = [311., 250.];
    let row = [40., 48.];
    menu.pointer(track);
    menu.mouse_button(true);
    assert_eq!(
        menu.load.held_arrow_test_positions()[0],
        0,
        "press does not sample track"
    );
    menu.mouse_button(false);
    assert_eq!(
        menu.load.held_arrow_test_positions()[0],
        0,
        "short track click is inert"
    );
    menu.mouse_button(true);
    menu.pointer(row);
    tick(&mut menu);
    assert_eq!(
        menu.load.held_arrow_test_positions()[0],
        0,
        "uncaptured track permits repick"
    );
    assert!(
        menu.load.generic_button_enabled(0),
        "first held sample selects row"
    );
    menu.mouse_button(false);
    menu.pointer(track);
    menu.mouse_button(true);
    tick(&mut menu);
    assert!(menu.load.held_arrow_test_positions()[0] > 0);
    menu.pointer([700., 700.]);
    tick(&mut menu);
    let bottom = menu.load.held_arrow_test_positions()[0];
    assert!(bottom > 0, "captured track clamps outside");
    menu.pointer([700., -100.]);
    menu.mouse_button(false);
    tick(&mut menu);
    assert_eq!(
        menu.load.held_arrow_test_positions()[0],
        bottom,
        "release does not sample"
    );
}

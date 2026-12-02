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

#[test]
fn profile_waits_for_held_input_and_captures_rows_and_blank_space() {
    let scratch = tempfile::tempdir().unwrap();
    let mut menu = Menu::routing_test_fixture(scratch.path());
    menu.profile.open_selection();
    let chosen = |menu: &Menu| menu.profile.selection_layout_for_test().0;
    let (a, b, blank, off) = ([210., 205.], [210., 216.], [210., 240.], [-20.; 2]);
    assert_eq!(chosen(&menu), Some(0));
    menu.pointer(b);
    menu.mouse_button(true);
    assert_eq!(chosen(&menu), Some(0), "press does not select");
    menu.mouse_button(false);
    assert_eq!(chosen(&menu), Some(0), "short click does not select");
    menu.mouse_button(true);
    tick(&mut menu);
    assert_eq!(chosen(&menu), Some(1));
    for point in [a, off, a, [150., 365.]] {
        menu.pointer(point);
        tick(&mut menu);
        assert_eq!(chosen(&menu), Some(1), "list owns the held input");
    }
    menu.mouse_button(false);
    assert!(
        !menu.profile.prompt_pending(),
        "captured list cannot activate Delete"
    );
    menu.pointer(blank);
    menu.mouse_button(true);
    tick(&mut menu);
    for point in [off, a] {
        menu.pointer(point);
        tick(&mut menu);
        assert_eq!(chosen(&menu), Some(1), "blank first sample also captures");
    }
    menu.mouse_button(false);
    menu.pointer(a);
    menu.mouse_button(true);
    tick(&mut menu);
    assert_eq!(chosen(&menu), Some(0), "release permits another selection");
    menu.mouse_button(false);
}

#[test]
fn profile_and_custom_arrows_capture_direction_across_rows_and_opposite_arrows() {
    let scratch = tempfile::tempdir().unwrap();
    let mut menu = Menu::routing_test_fixture(scratch.path());
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    for custom in [false, true] {
        menu.cancel_input();
        menu.profile.visible = !custom;
        let (up, down) = if custom {
            menu.single = crate::singleplayer::SinglePlayer::held_overflow_test_fixture();
            ([310., 104.], [310., 438.])
        } else {
            menu.single.visible = false;
            menu.profile.store.names = (0..40).map(|i| format!("Invented persona {i}")).collect();
            menu.profile.open_selection();
            ([451., 83.], [451., 341.])
        };
        let first = |menu: &Menu| {
            if custom {
                menu.single.held_overflow_test_position()
            } else {
                menu.profile.selection_layout_for_test().1
            }
        };
        // Locate profile arrow centers through the public hit path, independent of art.
        let (up, down) = if custom {
            (up, down)
        } else {
            let arrow = |part: usize| {
                (0..480)
                    .find_map(|y| {
                        (0..640).find_map(|x| {
                            let p = [x as f32, y as f32];
                            (menu.profile.hit(p) == Some(4 + 40 + part)).then_some(p)
                        })
                    })
                    .unwrap()
            };
            (arrow(0), arrow(1))
        };
        menu.pointer(down);
        menu.mouse_button(true);
        assert_eq!(first(&menu), 1);
        menu.pointer([-20.; 2]);
        for _ in 0..pause + 2 {
            tick(&mut menu);
        }
        assert_eq!(first(&menu), 1);
        menu.pointer(up);
        assert_eq!(first(&menu), 1, "movement adds no pulse");
        tick(&mut menu);
        assert_eq!(first(&menu), 2, "captured child keeps its direction");
        menu.mouse_button(false);
        menu.mouse_button(true);
        assert_eq!(first(&menu), 1, "a new press changes direction");
        menu.mouse_button(false);
    }
}

#[test]
fn load_rows_require_a_ui_held_sample() {
    let scratch = tempfile::tempdir().unwrap();
    let mut menu = Menu::routing_test_fixture(scratch.path());
    menu.profile.visible = false;
    menu.load = crate::load::Load::held_arrow_test_fixture();
    let (a, b) = ([40., 48.], [40., 62.]);
    menu.pointer(a);
    menu.mouse_button(true);
    menu.mouse_button(false);
    assert!(!menu.load.generic_button_enabled(0), "short click is inert");
    menu.mouse_button(true);
    menu.pointer(b);
    assert!(
        !menu.load.generic_button_enabled(0),
        "motion is not a held service"
    );
    tick(&mut menu);
    assert!(menu.load.generic_button_enabled(0));
    menu.load.activate(0);
    assert_eq!(
        menu.load.request.take(),
        Some(std::path::PathBuf::from("invented-1.sav"))
    );
    menu.load.busy = false;
    menu.pointer(a);
    menu.mouse_button(false);
    menu.load.activate(0);
    assert_eq!(
        menu.load.request.take(),
        Some(std::path::PathBuf::from("invented-1.sav")),
        "release adds no sample"
    );
}

#[test]
fn uncaptured_arrow_entry_waits_for_a_held_ui_sample() {
    let scratch = tempfile::tempdir().unwrap();
    for page in 0..3 {
        let mut menu = Menu::routing_test_fixture(scratch.path());
        menu.profile.visible = false;
        let arrow = match page {
            0 => {
                menu.load = crate::load::Load::held_arrow_test_fixture();
                let bounds = crate::load::Load::held_arrow_test_bounds()[0];
                super::held_routing_tests::center(ui::slider_arrows(bounds, true)[1])
            }
            1 => {
                menu.profile.store.names =
                    (0..40).map(|i| format!("Invented identity {i}")).collect();
                menu.profile.open_selection();
                (0..480)
                    .find_map(|y| {
                        (0..640).find_map(|x| {
                            let p = [x as f32, y as f32];
                            (menu.profile.hit(p) == Some(45)).then_some(p)
                        })
                    })
                    .unwrap()
            }
            _ => {
                menu.single = crate::singleplayer::SinglePlayer::held_overflow_test_fixture();
                [310., 438.]
            }
        };
        let first = |menu: &Menu| match page {
            0 => menu.load.held_arrow_test_positions()[0],
            1 => menu.profile.selection_layout_for_test().1,
            _ => menu.single.held_overflow_test_position(),
        };
        menu.pointer([-20.; 2]);
        menu.mouse_button(true);
        menu.pointer(arrow);
        assert_eq!(first(&menu), 0, "page {page}: motion is not a held sample");
        menu.mouse_button(false);
        tick(&mut menu);
        assert_eq!(first(&menu), 0, "an unserviced tap adds no scroll");
        menu.pointer([-20.; 2]);
        menu.mouse_button(true);
        menu.pointer(arrow);
        tick(&mut menu);
        assert_eq!(first(&menu), 1, "a held sample can acquire the arrow");
        menu.mouse_button(false);
    }
}

#[test]
fn button_origin_hold_cannot_select_a_profile_or_load_row() {
    let scratch = tempfile::tempdir().unwrap();
    let mut menu = Menu::routing_test_fixture(scratch.path());
    menu.profile.open_selection();
    let button = (0..480)
        .find_map(|y| {
            (0..640).find_map(|x| {
                let p = [x as f32, y as f32];
                (menu.profile.hit(p) == Some(0)).then_some(p)
            })
        })
        .unwrap();
    menu.pointer(button);
    menu.mouse_button(true);
    menu.pointer([210., 216.]);
    tick(&mut menu);
    menu.mouse_button(false);
    assert_eq!(menu.profile.selection_layout_for_test().0, Some(0));
    menu.profile.visible = false;
    menu.load = crate::load::Load::held_arrow_test_fixture();
    let back = (0..480)
        .find_map(|y| {
            (0..640).find_map(|x| {
                let p = [x as f32, y as f32];
                (menu.load.hit(p) == Some(1)).then_some(p)
            })
        })
        .unwrap();
    menu.pointer(back);
    menu.mouse_button(true);
    menu.pointer([40., 62.]);
    tick(&mut menu);
    menu.mouse_button(false);
    assert!(!menu.load.generic_button_enabled(0), "Back owns the hold");
    assert!(menu.load.visible);
}

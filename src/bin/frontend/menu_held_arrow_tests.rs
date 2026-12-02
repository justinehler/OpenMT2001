//! Invented slot data through the window's Menu pointer/button/timer routes.
use super::*;

#[test]
#[ignore = "requires supplied menu assets and scripts; all slot data is invented"]
fn held_arrow_capture_uses_elapsed_off_arrow_ticks_and_keeps_the_pressed_owner() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let executable = read("EXE");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let exe = openmt2001::fixtures::path("EXE");
    let scratch = openmt2001::fixtures::ScratchDirectory::new("HELD_LOAD_ARROWS");
    let root = scratch.0.clone();
    let mut menu = Menu::new(
        Assets::load(
            &index,
            &archive,
            parameter.parent().unwrap().parent().unwrap(),
            &exe.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("US/language/usa"),
            &openmt2001::fixtures::path("SCRIPTS"),
            root.clone(),
            root.join("imports"),
            &executable,
        )
        .unwrap(),
    );
    menu.profile.visible = false;
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    let center = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
    let bars = crate::load::Load::held_arrow_test_bounds();
    let tick = |menu: &mut Menu| menu.desktop_ui_event1(desktop_quit::Sample::default(), true);
    for bar in 0..2 {
        for part in 0..2 {
            menu.cancel_input();
            menu.load = crate::load::Load::held_arrow_test_fixture();
            // Select an invented slot so both scrollbars overflow.
            menu.pointer([40., 48.]);
            menu.mouse_button(true);
            tick(&mut menu);
            menu.mouse_button(false);
            let arrows = ui::slider_arrows(bars[bar], true);
            let pressed = center(arrows[part]);
            let opposite = center(arrows[1 - part]);
            menu.pointer(if bar == 1 { [400., 300.] } else { pressed });
            menu.scroll(5);
            menu.pointer(pressed);
            let start = menu.load.held_arrow_test_positions();
            let step = |v: usize| if part == 0 { v - 1 } else { v + 1 };
            menu.mouse_button(true);
            let mut expected = start;
            expected[bar] = step(expected[bar]);
            assert_eq!(menu.load.held_arrow_test_positions(), expected);
            menu.pointer([700., 450.]);
            for _ in 0..pause + 2 {
                tick(&mut menu);
            }
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "off-arrow scrolling pauses"
            );
            menu.pointer(pressed);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "move is not a tick"
            );
            tick(&mut menu);
            expected[bar] = step(expected[bar]);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "off-arrow time exhausts delay"
            );
            menu.pointer(opposite);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "move cannot switch owner"
            );
            tick(&mut menu);
            expected[bar] = step(expected[bar]);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "opposite hover keeps pressed direction"
            );
            let other = center(ui::slider_arrows(bars[1 - bar], true)[1]);
            menu.pointer(other);
            for _ in 0..pause + 2 {
                tick(&mut menu);
            }
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "another scrollbar cannot acquire capture"
            );
            menu.pointer(opposite);
            tick(&mut menu);
            expected[bar] = step(expected[bar]);
            assert_eq!(menu.load.held_arrow_test_positions(), expected);
            menu.mouse_button(false);
            tick(&mut menu);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "release is silent"
            );
            menu.mouse_button(true);
            expected[bar] = if part == 0 {
                expected[bar] + 1
            } else {
                expected[bar] - 1
            };
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "new press changes owner"
            );
            menu.pointer([40., 48.]);
            tick(&mut menu);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "captured arrow does not select a row"
            );
            menu.mouse_button(false);
            assert_eq!(
                menu.load.held_arrow_test_positions(),
                expected,
                "release over a row preserves capture"
            );
        }
    }
}

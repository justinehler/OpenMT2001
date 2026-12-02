//! Invented state through the same pointer and event1 routes as the window.
use super::*;
use winit::keyboard::{KeyCode, PhysicalKey};

fn menu(root: &Path) -> Menu {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let executable = read("EXE");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let exe = openmt2001::fixtures::path("EXE");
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
            root.to_path_buf(),
            root.join("imports"),
            &executable,
        )
        .unwrap(),
    );
    menu.participant_test_named_profile("Zev");
    menu
}
fn click(menu: &mut Menu, bounds: [f32; 4]) {
    menu.pointer([(bounds[0] + bounds[2]) / 2., (bounds[1] + bounds[3]) / 2.]);
    menu.mouse_button(true);
    menu.mouse_button(false);
}
fn tick(menu: &mut Menu, keys: &mut desktop_quit::Keys) {
    menu.desktop_ui_event1(keys.sample(), true);
}
fn key(keys: &mut desktop_quit::Keys, code: KeyCode, down: bool) {
    keys.physical(PhysicalKey::Code(code), down, false);
}

#[test]
#[ignore = "requires supplied menu assets; save data is invented"]
fn load_prompts_consume_physical_replies_after_arming() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("LOAD_MODAL_KEYS");
    let mut menu = menu(&scratch.0);
    let profile = crate::save_menu::selected_profile_root(&scratch.0, b"Zev");
    let bytes = [0x2000u32, 16, 77, 5, 9, 12, u32::MAX, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect::<Vec<_>>();
    crate::save_menu::write_target(
        &profile,
        &crate::save_menu::Target::NewName("Invented slot".into()),
        &bytes,
    )
    .unwrap();
    let bounds = menu.assets.bounds[4];
    click(&mut menu, bounds);
    assert!(menu.load.visible);
    let mut keys = desktop_quit::Keys::default();
    for cancel in [true, false] {
        menu.load.activate(3);
        menu.load.activate(2);
        assert!(menu.load.prompt_pending());
        let code = if cancel {
            KeyCode::Backspace
        } else {
            KeyCode::Enter
        };
        key(&mut keys, code, true);
        tick(&mut menu, &mut keys);
        assert!(menu.load.prompt_pending(), "opening tick only arms");
        tick(&mut menu, &mut keys);
        assert!(menu.load.prompt_pending(), "held opening key cannot reply");
        key(&mut keys, code, false);
        tick(&mut menu, &mut keys);
        key(&mut keys, code, true);
        tick(&mut menu, &mut keys);
        assert!(!menu.load.prompt_pending());
        assert_eq!(profile.join("saves/Invented slot.sav").exists(), cancel);
        key(&mut keys, code, false);
        tick(&mut menu, &mut keys);
    }
    for code in [KeyCode::Backspace, KeyCode::Enter] {
        menu.load.refuse(crate::load::Failure::UnavailableLevel(77));
        assert!(menu.load.prompt_pending());
        tick(&mut menu, &mut keys);
        key(&mut keys, code, true);
        tick(&mut menu, &mut keys);
        assert!(
            !menu.load.prompt_pending(),
            "one-button refusal also accepts a negative reply"
        );
        key(&mut keys, code, false);
        tick(&mut menu, &mut keys);
    }
}

#[test]
#[ignore = "requires supplied menu assets; profile and board choice are invented"]
fn settings_defaults_restore_the_installed_board_through_menu_clicks() {
    use crate::settings_menu::{Button, Page};
    let scratch = openmt2001::fixtures::ScratchDirectory::new("DEFAULT_BOARD_ROUTE");
    let mut menu = menu(&scratch.0);
    let changed = crate::board_selection::Name::parse(b"Qev").unwrap();
    menu.settings.set_board(changed);
    let bounds = menu.assets.bounds[5];
    click(&mut menu, bounds);
    assert_eq!(menu.settings.page, Some(Page::Main));
    let bounds = menu
        .assets
        .settings
        .bounds(Page::Main, Button::Reset)
        .unwrap();
    click(&mut menu, bounds);
    assert_eq!(menu.settings.board, crate::board_selection::Name::initial());
    assert_eq!(menu.settings.page, Some(Page::Main));
    let path = crate::campaign_store::profile_path(&scratch.0, b"Zev");
    menu.settings.persist_board(&path).unwrap();
    assert_eq!(
        crate::board_selection::Name::load(&path).unwrap(),
        crate::board_selection::Name::initial()
    );
    // The in-city route disables Defaults, including its board change.
    menu.settings.set_board(changed);
    menu.settings.open_in_game();
    click(&mut menu, bounds);
    assert_eq!(menu.settings.board, changed);
}

#[test]
#[ignore = "requires supplied menu assets; board catalog is invented"]
fn held_board_arrow_repeats_through_menu_timer_deliveries() {
    use crate::board_selection::{Entry, Name};
    use crate::settings_menu::{Button, Page};
    let scratch = openmt2001::fixtures::ScratchDirectory::new("BOARD_REPEAT_ROUTE");
    let mut menu = menu(&scratch.0);
    let names = (0..80)
        .map(|row| Name::parse(format!("q{row:02}").as_bytes()).unwrap())
        .collect::<Vec<_>>();
    menu.assets.settings.set_board_list_for_test(
        names
            .iter()
            .map(|&name| Entry {
                name,
                label: vec![33],
            })
            .collect(),
    );
    menu.settings.open();
    let bounds = menu
        .assets
        .settings
        .bounds(Page::Main, Button::Board)
        .unwrap();
    click(&mut menu, bounds);
    assert_eq!(menu.settings.page, Some(Page::Board));
    let bounds = menu.assets.settings.board_scroll_bounds_for_test();
    let arrow = ui::slider_arrows(bounds, true)[1];
    menu.pointer([(arrow[0] + arrow[2]) / 2., (arrow[1] + arrow[3]) / 2.]);
    menu.mouse_button(true);
    let mut keys = desktop_quit::Keys::default();
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    for _ in 0..pause + 3 {
        tick(&mut menu, &mut keys);
    }
    menu.mouse_button(false);
    // Accept the first visible row to observe the scrolled list through input.
    let point = menu.assets.settings.board_point_for_test(names[0]).unwrap();
    menu.pointer(point);
    menu.mouse_button(true);
    menu.mouse_button(false);
    let bounds = menu
        .assets
        .settings
        .bounds(Page::Board, Button::Back)
        .unwrap();
    click(&mut menu, bounds);
    assert_eq!(menu.settings.board, names[4]);
}

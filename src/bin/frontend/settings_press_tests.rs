use super::*;

fn point(assets: &Assets, page: Page, button: Button) -> Option<[f32; 2]> {
    let [l, t, r, b] = assets.bounds(page, button).unwrap();
    let point = [(l + r) / 2., (t + b) / 2.];
    assert_eq!(assets.button(page, point), Some(button));
    Some(point)
}

fn held_sample(
    view: &mut View,
    assets: &Assets,
    pointer: Option<[f32; 2]>,
    audio: &mut Levels,
) -> bool {
    view.drag(assets, pointer, audio);
    let cue = view.pointer_click_cue(assets, pointer);
    assert!(
        !view.pointer_click_cue(assets, pointer),
        "one cue per held entry"
    );
    cue
}

fn exercise_radios(assets: &Assets) {
    let mut view = View::default();
    view.open_in_game();
    view.page = Some(Page::Graphics);
    let mut audio = Levels::default();
    for (button, detail, filtering) in [
        (Button::DetailLow, 0, 1),
        (Button::DetailMedium, 1, 1),
        (Button::DetailHigh, 2, 1),
        (Button::Bilinear, 2, 0),
        (Button::Trilinear, 2, 1),
    ] {
        let pointer = point(assets, Page::Graphics, button);
        view.mouse(assets, pointer, true, &mut audio);
        assert_eq!(
            (view.graphics.detail, view.graphics.filtering),
            (detail, filtering),
            "{button:?} on press"
        );
        assert!(view.pointer_click_cue(assets, pointer));
        assert!(!held_sample(&mut view, assets, pointer, &mut audio));
        assert!(!held_sample(&mut view, assets, None, &mut audio));
        view.mouse(assets, None, false, &mut audio);
        assert!(!view.pointer_click_cue(assets, None));
        assert_eq!(
            (view.graphics.detail, view.graphics.filtering),
            (detail, filtering),
            "drag-off release retains {button:?}"
        );
    }
    // Press outside, enter a radio while held, then traverse its peers.
    view.mouse(assets, None, true, &mut audio);
    for (button, detail) in [
        (Button::DetailLow, 0),
        (Button::DetailHigh, 2),
        (Button::DetailMedium, 1),
    ] {
        let pointer = point(assets, Page::Graphics, button);
        assert!(held_sample(&mut view, assets, pointer, &mut audio));
        assert_eq!(view.graphics.detail, detail);
        assert_eq!(view.graphics.filtering, 1, "independent radio groups");
    }
    let medium = point(assets, Page::Graphics, Button::DetailMedium);
    assert!(!held_sample(&mut view, assets, None, &mut audio));
    // 0x42f337 cues even when reselecting the already selected radio.
    assert!(held_sample(&mut view, assets, medium, &mut audio));
    view.mouse(assets, medium, false, &mut audio);
    assert!(!view.pointer_click_cue(assets, medium));
    assert_eq!(view.graphics.detail, 1);
    assert_eq!(audio, Levels::default());
}

fn exercise_checkboxes(assets: &Assets) {
    let mut view = View::default();
    view.open();
    view.page = Some(Page::Gameplay);
    let mut audio = Levels::default();
    for button in [
        Button::AutoRotate,
        Button::InvertVertical,
        Button::HardwareCursor,
    ] {
        let pointer = point(assets, Page::Gameplay, button);
        let before = view.gameplay;
        view.mouse(assets, pointer, true, &mut audio);
        let changed = view.gameplay;
        assert_ne!(
            changed, before,
            "{button:?} changes at press, including cursor mode"
        );
        assert!(view.pointer_click_cue(assets, pointer));
        assert!(!held_sample(&mut view, assets, pointer, &mut audio));
        assert_eq!(view.gameplay, changed);
        assert!(!held_sample(&mut view, assets, None, &mut audio));
        view.mouse(assets, None, false, &mut audio);
        assert!(!view.pointer_click_cue(assets, None));
        assert_eq!(view.gameplay, changed, "release outside retains the press");

        view.mouse(assets, None, true, &mut audio);
        assert!(held_sample(&mut view, assets, pointer, &mut audio));
        assert_eq!(view.gameplay, before, "first held entry toggles {button:?}");
        assert!(!held_sample(&mut view, assets, None, &mut audio));
        assert!(held_sample(&mut view, assets, pointer, &mut audio));
        assert_eq!(
            view.gameplay, changed,
            "held re-entry toggles {button:?} again"
        );
        view.mouse(assets, pointer, false, &mut audio);
        assert!(!view.pointer_click_cue(assets, pointer));
        assert_eq!(view.gameplay, changed, "release inside adds no toggle");

        view.mouse(assets, pointer, true, &mut audio);
        assert!(view.pointer_click_cue(assets, pointer));
        assert_eq!(view.gameplay, before);
        view.cancel_input();
        assert!(!held_sample(&mut view, assets, pointer, &mut audio));
        assert_eq!(
            view.gameplay, before,
            "cancel stops held input without undoing it"
        );
    }
    assert_eq!(audio, Levels::default());
}

#[test]
fn settings_press_radios_select_and_keep_drag_off_release() {
    exercise_radios(&super::settings_draw_tests::synthetic_assets());
}

#[test]
fn settings_press_checkboxes_toggle_on_held_reentry_without_release_toggle() {
    exercise_checkboxes(&super::settings_draw_tests::synthetic_assets());
}

#[test]
fn settings_press_keeps_ok_arrows_and_slider_capture_behaviour() {
    let assets = super::settings_draw_tests::synthetic_assets();
    let mut view = View::default();
    view.open();
    view.page = Some(Page::Graphics);
    let mut audio = Levels::default();
    let ok = point(&assets, Page::Graphics, Button::Back);
    view.mouse(&assets, ok, true, &mut audio);
    assert_eq!(view.page, Some(Page::Graphics));
    assert!(view.pointer_click_cue(&assets, ok));
    held_sample(&mut view, &assets, None, &mut audio);
    view.mouse(&assets, None, false, &mut audio);
    assert_eq!(view.page, Some(Page::Graphics), "OK drag-off cancels");

    let arrow = point(&assets, Page::Graphics, Button::DistanceRight);
    let before = view.graphics.distance;
    view.mouse(&assets, arrow, true, &mut audio);
    assert!(view.pointer_click_cue(&assets, arrow));
    assert_eq!(view.graphics.distance, before);
    view.mouse(&assets, arrow, false, &mut audio);
    assert!(!view.pointer_click_cue(&assets, arrow));
    assert_eq!(
        view.graphics.distance,
        before + 1,
        "arrow stays release-driven"
    );

    let track = point(&assets, Page::Graphics, Button::DistanceTrack);
    view.mouse(&assets, track, true, &mut audio);
    assert!(!view.pointer_click_cue(&assets, track));
    let graphics = view.graphics;
    let low = point(&assets, Page::Graphics, Button::DetailLow);
    assert!(!held_sample(&mut view, &assets, low, &mut audio));
    assert_eq!(
        view.graphics.detail, graphics.detail,
        "slider retains capture"
    );
    let distance = view.graphics.distance;
    view.mouse(&assets, low, false, &mut audio);
    assert_eq!(
        view.graphics.distance, distance,
        "release retains last slider sample"
    );

    view.mouse(&assets, ok, true, &mut audio);
    assert!(view.pointer_click_cue(&assets, ok));
    view.mouse(&assets, ok, false, &mut audio);
    assert_eq!(view.page, Some(Page::Main));
    assert!(!view.pointer_click_cue(&assets, ok));
}

#[test]
fn settings_press_board_rows_are_silent_and_only_ok_applies() {
    let mut assets = super::settings_draw_tests::synthetic_assets();
    let staged = crate::board_selection::Name::parse(b"testboard").unwrap();
    assets.boards.push(crate::board_selection::Entry {
        name: staged,
        label: vec![33],
    });
    let mut view = View::default();
    view.open();
    view.page = Some(Page::Board);
    let original = view.board;
    let mut audio = Levels::default();
    let [l, t, _, _] = assets.panel(Page::Board).regions[2];
    let row = Some([l + 2., t + 3.]);
    view.mouse(&assets, row, true, &mut audio);
    assert_eq!(view.board_row, Some(0));
    assert!(!view.pointer_click_cue(&assets, row));
    assert!(!held_sample(&mut view, &assets, None, &mut audio));
    assert!(!held_sample(&mut view, &assets, row, &mut audio));
    view.mouse(&assets, None, false, &mut audio);
    assert_eq!(view.board, original);
    view.back();
    assert_eq!(
        view.board, original,
        "Escape cancels staged Board selection"
    );
    view.page = Some(Page::Board);
    let ok = point(&assets, Page::Board, Button::Back);
    view.mouse(&assets, row, true, &mut audio);
    assert!(!view.pointer_click_cue(&assets, row));
    assert!(
        held_sample(&mut view, &assets, ok, &mut audio),
        "OK still cues after leaving a silent row"
    );
    view.mouse(&assets, ok, false, &mut audio);
    assert!(!view.pointer_click_cue(&assets, ok));
    assert_eq!(
        view.board, original,
        "dragging a row onto OK does not accept"
    );
    view.mouse(&assets, ok, true, &mut audio);
    assert!(view.pointer_click_cue(&assets, ok));
    assert_eq!(view.board, original);
    view.mouse(&assets, ok, false, &mut audio);
    assert_eq!(view.board, staged);
    assert!(!view.pointer_click_cue(&assets, ok));
}

#[test]
#[ignore = "requires original Settings meshes and localization"]
fn settings_press_original_assets_use_the_same_pointer_path() {
    let directory = fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
    let archive = fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameters = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameters.parent().unwrap().parent().unwrap();
    let executable = openmt2001::fixtures::path("EXE");
    let language = executable
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let assets = Assets::load(&index, &archive, installer, &language).unwrap();
    exercise_radios(&assets);
    exercise_checkboxes(&assets);
}

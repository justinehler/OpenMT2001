//! Input that a modal owns must not reach the game underneath: the Engine
//! Settings panel and a notice about the player's own files. Supplied assets
//! only construct the offscreen host; the city and key state are invented.
use super::*;
use process_frontend::PhysicalSample;
use winit::{
    event::MouseButton,
    keyboard::{KeyCode, PhysicalKey},
};

fn key(code: KeyCode, down: bool) -> PhysicalSample {
    PhysicalSample::Key {
        key: PhysicalKey::Code(code),
        down,
        repeat: false,
    }
}
fn button(button: MouseButton, down: bool) -> PhysicalSample {
    PhysicalSample::Button { button, down }
}

/// The route `App::drain_physical` gives every admitted sample.
fn feed(intro: &mut Intro, sample: PhysicalSample) {
    if intro.modal_drops_sample(sample) {
        return;
    }
    intro.dialog_physical_sample(sample);
    intro.camera_physical_sample(sample).unwrap();
}

fn assert_idle(intro: &Intro) {
    let view = intro.inspection.as_ref().unwrap();
    assert_eq!(view.keys, [false; 4]);
    assert_eq!(view.taps, [false; 4]);
    assert_eq!(view.drag, [0; 2]);
    assert_eq!(
        intro.camera_physical.snapshot().unwrap(),
        ([false; 4], [false; 2], [0; 2])
    );
    assert_eq!(intro.camera_physical.district_keys(), [false; 4]);
}

fn close_panel(intro: &mut Intro) {
    let store = intro.engine_store.clone();
    intro.engine_settings_ui.close(&store).unwrap();
    assert!(!intro.engine_settings_ui.visible());
}

fn yes_no_request() -> crate::prompt::Request {
    crate::prompt::Request {
        script: None,
        dialog: Some(crate::human_dialog::Dialog {
            buttons: [1636, 1637],
            button_count: 2,
            callback: 0x484d60,
            context: 17,
            timeout: false,
            handler_written: true,
            context_written: true,
            ..Default::default()
        }),
        title: 0,
        body: 0,
        dismissal_id: 0,
        card: None,
    }
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn an_open_engine_settings_panel_keeps_keys_clicks_and_motion_from_the_city() {
    cursor_input_tests::with_intro(|intro| {
        // Free city play: no camera UI owns the drag.
        intro.inspection.as_mut().unwrap().camera_ui = None;
        let city_input = |intro: &mut Intro| {
            for sample in [
                key(KeyCode::ArrowUp, true),
                key(KeyCode::PageDown, true),
                button(MouseButton::Right, true),
                PhysicalSample::Motion([6., 4.]),
            ] {
                feed(intro, sample);
            }
        };
        // Control: the same input reaches the city while no modal is open.
        city_input(intro);
        let view = intro.inspection.as_ref().unwrap();
        assert!(view.keys[3], "ArrowUp reaches the city");
        assert_ne!(view.drag, [0; 2], "a right-button drag reaches the city");
        assert!(intro.camera_physical.district_keys()[2]);
        assert_eq!(intro.camera_physical.snapshot().unwrap().1, [false, true]);
        // Opening the panel lets go of everything that was held.
        intro.open_engine_settings();
        assert!(intro.engine_modal_open());
        assert_idle(intro);
        // While it is open, nothing new gets through.
        city_input(intro);
        feed(intro, key(KeyCode::Comma, true));
        feed(intro, key(KeyCode::ArrowRight, true));
        assert_idle(intro);
        // A release still passes, so a hold that slipped in can never stick.
        intro
            .camera_physical
            .key(PhysicalKey::Code(KeyCode::ArrowDown), true);
        intro.camera_physical.button(MouseButton::Left, true);
        for sample in [
            key(KeyCode::ArrowDown, false),
            button(MouseButton::Left, false),
        ] {
            assert!(!intro.modal_drops_sample(sample));
            feed(intro, sample);
        }
        // Once the camera's next tick has taken the quick tap, nothing is held.
        intro.camera_physical.consumed();
        assert_idle(intro);
        assert!(!intro.modal_drops_sample(PhysicalSample::Unfocus));
        // Closing gives the game its input back.
        close_panel(intro);
        assert!(!intro.engine_modal_open());
        feed(intro, key(KeyCode::ArrowUp, true));
        assert!(intro.inspection.as_ref().unwrap().keys[3]);
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn return_cannot_answer_a_game_prompt_under_the_engine_settings_panel() {
    cursor_input_tests::with_intro(|intro| {
        let (sender, _requests) = mpsc::channel();
        let view = intro.inspection.as_mut().unwrap();
        view._fresh_session = Some(sender);
        view.game_options.quit_prompt.submit(yes_no_request());
        intro.dialog_ui_event1().unwrap(); // The first UI event arms the prompt.
        intro.open_engine_settings();
        feed(intro, key(KeyCode::Enter, true));
        intro.dialog_ui_event1().unwrap();
        let prompt = &mut intro.inspection.as_mut().unwrap().game_options.quit_prompt;
        assert!(prompt.take_dialog_replies().is_empty());
        assert!(prompt.request().is_some(), "the prompt stays queued");
        feed(intro, key(KeyCode::Enter, false));
        // Control: once the panel is closed, a fresh Return answers it.
        close_panel(intro);
        feed(intro, key(KeyCode::Enter, true));
        intro.dialog_ui_event1().unwrap();
        let prompt = &mut intro.inspection.as_mut().unwrap().game_options.quit_prompt;
        assert!(!prompt.take_dialog_replies().is_empty());
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn the_comma_that_opens_or_closes_the_panel_never_taps_the_district_key() {
    cursor_input_tests::with_intro(|intro| {
        // Ctrl+, : the comma is sampled for the game before the panel route
        // sees it, then the panel opens and must let it go.
        feed(intro, key(KeyCode::ControlLeft, true));
        feed(intro, key(KeyCode::Comma, true));
        assert!(
            intro.camera_physical.district_keys()[1],
            "sampled before the panel exists"
        );
        intro.open_engine_settings();
        assert_eq!(intro.camera_physical.district_keys(), [false; 4]);
        feed(intro, key(KeyCode::Comma, false));
        feed(intro, key(KeyCode::ControlLeft, false));
        assert_eq!(intro.camera_physical.district_keys(), [false; 4]);
        // Closing with the same shortcut: its comma press arrives while the
        // panel is still open and never reaches the game.
        feed(intro, key(KeyCode::ControlLeft, true));
        feed(intro, key(KeyCode::Comma, true));
        assert_eq!(intro.camera_physical.district_keys(), [false; 4]);
        close_panel(intro);
        feed(intro, key(KeyCode::Comma, false));
        feed(intro, key(KeyCode::ControlLeft, false));
        assert_eq!(intro.camera_physical.district_keys(), [false; 4]);
        assert_idle(intro);
        // Cmd+, on macOS: the same through the left Super key, which no
        // camera history reads.
        feed(intro, key(KeyCode::SuperLeft, true));
        feed(intro, key(KeyCode::Comma, true));
        intro.open_engine_settings();
        assert_eq!(intro.camera_physical.district_keys(), [false; 4]);
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn a_file_notice_modal_takes_input_from_the_game_and_releases_what_was_held() {
    cursor_input_tests::with_intro(|intro| {
        feed(intro, key(KeyCode::ArrowRight, true));
        feed(intro, key(KeyCode::Enter, true));
        assert!(intro.inspection.as_ref().unwrap().keys[0]);
        // The notice appears on the menu, after the city.
        intro.inspection = None;
        assert!(!intro.engine_modal_open());
        intro
            .menu
            .as_ref()
            .unwrap()
            .post_user_notice("Your save could not be read.".into());
        intro.show_user_notice().unwrap();
        assert!(intro.end_failure.is_some());
        assert!(intro.engine_modal_open());
        assert_eq!(
            intro.camera_physical.snapshot().unwrap(),
            ([false; 4], [false; 2], [0; 2])
        );
        for sample in [
            key(KeyCode::ArrowRight, true),
            key(KeyCode::Enter, true),
            button(MouseButton::Right, true),
            PhysicalSample::Motion([1., 1.]),
        ] {
            assert!(intro.modal_drops_sample(sample));
        }
        for sample in [
            key(KeyCode::ArrowRight, false),
            key(KeyCode::Enter, false),
            button(MouseButton::Right, false),
            PhysicalSample::Unfocus,
            PhysicalSample::Pointer,
        ] {
            assert!(!intro.modal_drops_sample(sample));
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn alt_m_toggles_the_same_persisted_setting_as_the_panel_row() {
    cursor_input_tests::with_intro(|intro| {
        assert!(!intro.camera_physical.modern_camera());
        assert!(!intro.engine_settings_ui.settings.modern_camera);
        feed(intro, key(KeyCode::AltLeft, true));
        feed(intro, key(KeyCode::KeyM, true));
        assert!(intro.camera_physical.modern_camera());
        assert!(intro.engine_settings_ui.settings.modern_camera);
        assert!(intro.engine_store.load().modern_camera, "saved at once");
        feed(intro, key(KeyCode::KeyM, false));
        feed(intro, key(KeyCode::KeyM, true));
        assert!(!intro.camera_physical.modern_camera());
        assert!(!intro.engine_settings_ui.settings.modern_camera);
        assert!(!intro.engine_store.load().modern_camera);
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn fullscreen_hotkeys_show_the_window_mode_in_the_panel_and_save_it() {
    cursor_input_tests::with_intro(|intro| {
        use crate::render_settings::WindowMode;
        assert_eq!(
            intro.engine_settings_ui.settings.window_mode,
            WindowMode::Windowed
        );
        intro.sync_window_mode(WindowMode::Borderless);
        assert_eq!(
            intro.engine_settings_ui.settings.window_mode,
            WindowMode::Borderless
        );
        assert_eq!(
            intro.engine_store.load().window_mode,
            WindowMode::Borderless
        );
        intro.sync_window_mode(WindowMode::Windowed);
        assert_eq!(
            intro.engine_settings_ui.settings.window_mode,
            WindowMode::Windowed
        );
        assert_eq!(intro.engine_store.load().window_mode, WindowMode::Windowed);
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; the city and key state are invented"]
fn edge_scroll_follows_the_window_focus_not_the_held_input_release() {
    cursor_input_tests::with_intro(|intro| {
        intro.set_modern_camera(true);
        let at_left_edge = |intro: &mut Intro| {
            intro.inspection_cursor([2., 240.], [1280, 720]);
            intro.camera_physical.modern_pan_keys(false)
        };
        assert_eq!(at_left_edge(intro), [false, true, false, false]);
        // Releasing held input is not a focus loss: edge scroll keeps working.
        feed(intro, PhysicalSample::Unfocus);
        assert_eq!(at_left_edge(intro), [false, true, false, false]);
        // A window that lost focus never pans from the pointer sliding over it.
        intro.menu_focused = false;
        intro.camera_physical.set_focused(false);
        feed(intro, PhysicalSample::Unfocus);
        assert_eq!(at_left_edge(intro), [false; 4]);
        intro.menu_focused = true;
        intro.camera_physical.set_focused(true);
        assert_eq!(at_left_edge(intro), [false, true, false, false]);
    });
}

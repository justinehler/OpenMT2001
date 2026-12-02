//! Cursor regressions through the window's Intro pointer route. Supplied assets
//! construct the offscreen host; the city and interaction state are invented.
use super::*;

fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CURSOR_INPUT");
            let path = openmt2001::fixtures::path;
            let mut assets = Assets::load(Paths {
                compatibility: crate::compatibility::Mode::Modern,
                installer: path("INSTALLER"),
                ffmpeg: openmt2001::fixtures::ffmpeg(),
                scene: path("SCENE"),
                executable: path("EXE"),
                map: path("INTRO_MAP"),
                quality: Some("low".into()),
                language: path("LANGUAGE"),
                profile_root: scratch.0.join("profiles"),
                save_root: scratch.0.join("saves"),
            })
            .unwrap();
            let menu = crate::menu::Menu::new(assets.menu.take().unwrap());
            let mut intro = city_click_pointer_tests::input_host(assets, &scratch.0);
            intro.menu = Some(menu);
            let mut view = camera_live::host_primary_containing_tests::inspection_products(
                Scene::routing_test_fixture(),
                [0.; 4],
                [220., 420., 240., 440.],
                [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            );
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.time_display.visible = true;
            view.live_status = Some(status);
            intro.inspection = Some(view);
            test(&mut intro);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn point(intro: &mut Intro, at: [f64; 2], native: bool) -> usize {
    intro.inspection_cursor(at, [640, 480]);
    if native {
        camera_live::ui_cursor_pass(
            intro.inspection.as_mut().unwrap(),
            &intro.assets,
            intro.menu.as_ref(),
        )
        .unwrap();
    }
    intro.inspection_cursor_kind().unwrap()
}

fn time_point(intro: &Intro, button: crate::time_panel::Button) -> [f64; 2] {
    (0..480)
        .flat_map(|y| (0..640).map(move |x| [f64::from(x), f64::from(y)]))
        .find(|p| intro.assets.time_panel.button(p.map(|v| v as f32)) == Some(button))
        .expect("supplied HUD button")
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn hud_pointer_move_requests_control_cursor() {
    with_intro(|intro| {
        use crate::time_panel::Button;
        for native in [true, false] {
            if !native {
                intro.inspection.as_mut().unwrap().camera_ui = None;
            }
            for at in [
                [230., 430.],
                time_point(intro, Button::Options),
                time_point(intro, Button::ScenarioReminder),
                time_point(intro, Button::Manager),
                time_point(intro, Button::Speed),
            ] {
                assert_eq!(point(intro, at, native), 3, "hover at {at:?}");
                assert_eq!(point(intro, [320., 240.], native), 0, "leave");
            }
            let b = intro.menu.as_ref().unwrap().card_assets().entry;
            let card = [f64::from(b[0] + b[2]) * 0.5, f64::from(b[1] + b[3]) * 0.5];
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .card_entry = openmt2001::card_panel::Entry {
                enabled: true,
                mode: 1,
                target: false,
            };
            assert_eq!(point(intro, card, native), 3, "enabled clock action");
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .card_entry
                .enabled = false;
            assert_eq!(point(intro, card, native), 0, "unavailable clock action");
            let speed = time_point(intro, Button::Speed);
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .network_enabled = true;
            assert_eq!(point(intro, speed, native), 0, "disabled speed");
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .network_enabled = false;
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .time_display
                .visible = false;
            assert_eq!(
                point(intro, time_point(intro, Button::Options), native),
                0,
                "hidden clock"
            );
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .time_display
                .visible = true;
            intro.inspection.as_mut().unwrap().toolbar_right_held = true;
            assert_eq!(point(intro, [230., 430.], native), 0, "right held");
            intro.inspection.as_mut().unwrap().toolbar_right_held = false;
        }
    });
}

//! Cursor regressions through the window's Intro pointer route. Supplied assets
//! construct the offscreen host; the city and interaction state are invented.
use super::*;

pub(super) fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CURSOR_INPUT");
            let path = openmt2001::fixtures::path;
            let mut assets = Assets::load(Paths {
                compatibility: crate::compatibility::Mode::Modern,
                offline_seed: None,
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

pub(super) fn point(intro: &mut Intro, at: [f64; 2], native: bool) -> usize {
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

pub(super) fn time_point(intro: &Intro, button: crate::time_panel::Button) -> [f64; 2] {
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

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn pause_overrides_controls_drags_and_native_requests() {
    with_intro(|intro| {
        use openmt2001::camera::primary::CursorRequest;
        for native in [true, false] {
            if !native {
                intro.inspection.as_mut().unwrap().camera_ui = None;
            }
            let at = time_point(intro, crate::time_panel::Button::Options);
            for paused in [false, true, false] {
                let view = intro.inspection.as_mut().unwrap();
                let status = view.live_status.as_mut().unwrap();
                status.running = true;
                status.script_paused = paused;
                assert_eq!(point(intro, at, native), if paused { 0 } else { 3 });
                intro.inspection.as_mut().unwrap().game_options.open(true);
                let b = intro.assets.game_options.bounds()[0];
                let modal = [f64::from(b[0] + b[2]) * 0.5, f64::from(b[1] + b[3]) * 0.5];
                assert_eq!(
                    point(intro, modal, native),
                    if paused { 0 } else { 3 },
                    "modal control"
                );
                intro.inspection.as_mut().unwrap().game_options.close();
                intro.inspection.as_mut().unwrap().hovered = Some(crate::selection::Hit {
                    category: 0,
                    building: None,
                });
                assert_eq!(
                    point(intro, [320., 240.], native),
                    if paused { 0 } else { 4 },
                    "world request"
                );
                intro.inspection.as_mut().unwrap().hovered = None;
                for left in [false, true] {
                    let view = intro.inspection.as_mut().unwrap();
                    view.mouse_buttons = [left, true];
                    view.toolbar_right_held = true;
                    point(intro, [320., 240.], native);
                    if native {
                        // Same retained arbiter entry as the camera producer, after
                        // the UI pass refreshed its pause input.
                        intro
                            .inspection
                            .as_mut()
                            .unwrap()
                            .camera_ui
                            .as_mut()
                            .unwrap()
                            .ui_cursor(CursorRequest {
                                state: if left { 3 } else { 2 },
                                priority: 1,
                            })
                            .unwrap();
                    }
                    assert_eq!(
                        intro.inspection_cursor_kind().unwrap(),
                        if paused {
                            0
                        } else if left {
                            2
                        } else {
                            1
                        }
                    );
                    let view = intro.inspection.as_mut().unwrap();
                    view.mouse_buttons = [false; 2];
                    view.toolbar_right_held = false;
                }
                if native {
                    assert_eq!(
                        intro
                            .inspection
                            .as_ref()
                            .unwrap()
                            .camera_ui
                            .as_ref()
                            .unwrap()
                            .globals
                            .force_default_cursor,
                        paused
                    );
                }
            }
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn chat_pointer_move_requests_control_cursor_for_children_and_editor() {
    with_intro(|intro| {
        let mut snapshot = crate::ui::peer_text_test::snapshot();
        snapshot
            .request(
                1,
                openmt2001::network::lobby::Request::Join {
                    name: b"Test Visitor".to_vec(),
                    token: 1,
                    release: openmt2001::executable::release::Release::V1_4,
                },
            )
            .unwrap();
        let chat = openmt2001::network::chat::View {
            snapshot,
            local_peer: 0,
            lines: vec![],
        };
        let view = intro.inspection.as_mut().unwrap();
        view.chat_panel.open = true;
        view.chat_panel.recipients.all();
        assert!(!view.chat_panel.recipient_rows(&chat).is_empty());
        view.live_status.as_mut().unwrap().chat = Some(chat);
        let layout = intro
            .menu
            .as_ref()
            .unwrap()
            .comparison_assets()
            .chat_layout()
            .clone();
        for native in [true, false] {
            if !native {
                intro.inspection.as_mut().unwrap().camera_ui = None;
            }
            for b in [layout.all, layout.close, layout.icons[0], layout.input] {
                let at = [f64::from(b[0] + b[2]) * 0.5, f64::from(b[1] + b[3]) * 0.5];
                assert_eq!(point(intro, at, native), 3, "chat target {at:?}");
                assert_eq!(point(intro, [630., 10.], native), 0, "outside chat targets");
            }
            intro
                .inspection
                .as_mut()
                .unwrap()
                .chat_panel
                .recipients
                .clear();
            let b = layout.icons[0];
            let at = [f64::from(b[0] + b[2]) * 0.5, f64::from(b[1] + b[3]) * 0.5];
            assert_eq!(point(intro, at, native), 0, "removed recipient is hidden");
            intro
                .inspection
                .as_mut()
                .unwrap()
                .chat_panel
                .recipients
                .all();
            intro.inspection.as_mut().unwrap().toolbar_right_held = true;
            let b = layout.input;
            let at = [f64::from(b[0] + b[2]) * 0.5, f64::from(b[1] + b[3]) * 0.5];
            assert_eq!(point(intro, at, native), 0, "right held");
            intro.inspection.as_mut().unwrap().toolbar_right_held = false;
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn native_pointer_move_keeps_the_published_resident_cursor() {
    with_intro(|intro| {
        for kind in [1, 2] {
            let target = crate::tooltip::world::Target::Descriptor { kind, id: 72 };
            let view = intro.inspection.as_mut().unwrap();
            view.hovered = None;
            // Same retained publication as the draw path's resident scan; the
            // regression concerns the native cursor consumer, not ray picking.
            view.camera_focus
                .show_world(Some((target, b"Zeta".to_vec())), false);
            assert_eq!(point(intro, [320., 240.], true), 6);
            assert_eq!(
                point(intro, [230., 430.], true),
                3,
                "HUD wins over retained world target"
            );
            // The primary can be retained while a disabled HUD child occupies the pointer.
            let at = time_point(intro, crate::time_panel::Button::Speed);
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .network_enabled = true;
            assert_eq!(
                point(intro, at, true),
                0,
                "occupied HUD excludes retained resident"
            );
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .network_enabled = false;
            let view = intro.inspection.as_mut().unwrap();
            view.camera_focus.show_world(None, false);
            assert_eq!(point(intro, [320., 240.], true), 0, "resident scan cleared");
        }
    });
}

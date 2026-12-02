//! Chat regressions through the Intro routes used by WindowEvent. Supplied
//! assets construct the offscreen host; city, roster and draft are invented.
use super::*;
use winit::event::MouseButton;
use winit::{
    event::ElementState,
    keyboard::{Key, ModifiersState, NamedKey},
};

pub(super) fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CHAT_INPUT");
            let path = openmt2001::fixtures::path;
            let mut assets = Assets::load(Paths {
                offline_seed: None,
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
                [0.; 4],
                [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            );
            let mut status = crate::live_host::Status::routing_test_fixture();
            let mut snapshot = crate::ui::peer_text_test::snapshot();
            for (i, row) in snapshot.rows.iter_mut().enumerate() {
                row.player.kind = if i < 3 {
                    openmt2001::network::RowKind::Human
                } else {
                    openmt2001::network::RowKind::Closed
                };
                row.player.token = i as i8;
                row.peer = (i < 3).then_some(i as u8);
            }
            status.chat = Some(openmt2001::network::chat::View {
                snapshot,
                local_peer: 0,
                lines: vec![],
            });
            status.player_panels = [true; 2];
            view.live_status = Some(status);
            view.comparison = Some(crate::comparison::View::new(crate::comparison::Data {
                objective: 0,
                rows: (0..3).map(|i| (i, [i as f32; 9])).collect(),
            }));
            intro.inspection = Some(view);
            test(&mut intro);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn portrait(intro: &Intro, player: usize) -> [f64; 2] {
    let comparison = intro
        .inspection
        .as_ref()
        .unwrap()
        .comparison
        .as_ref()
        .unwrap();
    let assets = intro.menu.as_ref().unwrap().comparison_assets();
    (300..480)
        .flat_map(|y| (4..200).map(move |x| [x, y]))
        .find(|p| assets.player_at(comparison, p.map(|v| v * 2)) == Some(player))
        .expect("test player's comparison portrait")
        .map(f64::from)
}

fn mouse(intro: &mut Intro, point: [f64; 2], down: bool) {
    intro.inspection_cursor(point, [640, 480]);
    intro.inspection_mouse(MouseButton::Left, down);
}

fn click(intro: &mut Intro, point: [f64; 2]) {
    mouse(intro, point, true);
    mouse(intro, point, false);
}

fn notice(intro: &mut Intro) {
    intro
        .inspection
        .as_mut()
        .unwrap()
        .prompts
        .submit(crate::prompt::Request {
            script: None,
            dialog: None,
            title: 0,
            body: 0,
            dismissal_id: 17,
            card: None,
        });
}

fn centre(bounds: [f32; 4]) -> [f64; 2] {
    [
        f64::from(bounds[0] + bounds[2]) * 0.5,
        f64::from(bounds[1] + bounds[3]) * 0.5,
    ]
}

// Mirror App's logical-key dispatch, including the city's admission result.
fn key(intro: &mut Intro, key: Key, pressed: bool, synthetic: bool) {
    modified_key(intro, key, pressed, synthetic, ModifiersState::empty());
}

fn modified_key(
    intro: &mut Intro,
    key: Key,
    pressed: bool,
    synthetic: bool,
    modifiers: ModifiersState,
) {
    let admitted = match &key {
        Key::Named(named) => intro.admit_city_key(*named, pressed, false, synthetic),
        _ => true,
    };
    let state = if pressed {
        ElementState::Pressed
    } else {
        ElementState::Released
    };
    match crate::chat_panel::inspection_key_route(
        &key,
        state,
        modifiers,
        intro.chat_text_focused(),
        synthetic,
    ) {
        Some(crate::chat_panel::InspectionKey::Named(named)) => {
            intro.inspection_keyboard(named, pressed, admitted).unwrap();
        }
        Some(crate::chat_panel::InspectionKey::Text(text)) => intro.inspection_text(text),
        None => (),
    }
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn open_chat_comparison_portraits_toggle_recipients_without_resetting_draft() {
    with_intro(|intro| {
        for city in [false, true] {
            let view = intro.inspection.as_mut().unwrap();
            view.strategic = city;
            view.chat_panel = Default::default();
            let first = portrait(intro, 1);
            let second = portrait(intro, 2);
            let local = portrait(intro, 0);
            click(intro, first);
            assert!(intro.inspection.as_ref().unwrap().chat_panel.open);
            intro.inspection_text("Test draft");
            mouse(intro, second, true);
            assert!(!intro.inspection.as_ref().unwrap().chat_panel.recipients.0[2]);
            mouse(intro, second, false);
            let panel = &intro.inspection.as_ref().unwrap().chat_panel;
            assert!(panel.recipients.0[1] && panel.recipients.0[2]);
            click(intro, first);
            let panel = &intro.inspection.as_ref().unwrap().chat_panel;
            assert!(!panel.recipients.0[1] && panel.recipients.0[2]);
            // A release over another portrait cannot toggle either player.
            mouse(intro, first, true);
            mouse(intro, second, false);
            assert!(!intro.inspection.as_ref().unwrap().chat_panel.recipients.0[1]);
            click(intro, local);
            let panel = &intro.inspection.as_ref().unwrap().chat_panel;
            assert!(panel.recipients.0.iter().all(|selected| *selected));
            assert!(panel.open);
            assert_eq!(panel.input, b"Test draft");
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn notice_acknowledgement_owns_mouse_before_retained_chat_controls() {
    with_intro(|intro| {
        let first = portrait(intro, 1);
        click(intro, first);
        intro.inspection_text("Test draft");
        let (sender, requests) = mpsc::channel();
        let view = intro.inspection.as_mut().unwrap();
        view._fresh_session = Some(sender);
        let recipients = view.chat_panel.recipients;
        notice(intro);
        assert!(intro.inspection.as_ref().unwrap().prompts.blocks_controls());
        // Both portrait and chat-button routes are disabled under the notice.
        click(intro, first);
        let close = centre(
            intro
                .menu
                .as_ref()
                .unwrap()
                .comparison_assets()
                .chat_layout()
                .close,
        );
        click(intro, close);
        let panel = &intro.inspection.as_ref().unwrap().chat_panel;
        assert!(panel.open);
        assert_eq!(panel.recipients, recipients);
        assert_eq!(panel.input, b"Test draft");
        assert!(requests.try_recv().is_err());
        let button = centre(
            intro
                .menu
                .as_ref()
                .unwrap()
                .prompt_assets()
                .button_at([0.; 2]),
        );
        mouse(intro, button, true);
        assert!(
            requests.try_recv().is_err(),
            "acknowledgement waits for release"
        );
        mouse(intro, button, false);
        assert!(matches!(
            requests.try_recv(),
            Ok(FreshRequest::DismissPrompt(17, Some(_)))
        ));
        let panel = &intro.inspection.as_ref().unwrap().chat_panel;
        assert!(panel.open);
        assert_eq!(panel.input, b"Test draft");
        // Stand in for the session's acknowledgement, then resume chat controls.
        intro
            .inspection
            .as_mut()
            .unwrap()
            .prompts
            .lock()
            .finish_dismiss(vec![]);
        click(intro, first);
        assert!(!intro.inspection.as_ref().unwrap().chat_panel.recipients.0[1]);
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn notice_chat_editor_uses_signed_traversal_gate_instead_of_script_pause() {
    with_intro(|intro| {
        let first = portrait(intro, 1);
        click(intro, first);
        let (sender, requests) = mpsc::channel();
        intro.inspection.as_mut().unwrap()._fresh_session = Some(sender);
        key(intro, Key::Character("Test".into()), true, false);
        notice(intro);
        assert!(intro.chat_text_focused());
        key(intro, Key::Named(NamedKey::Space), true, false);
        key(intro, Key::Character("draftx".into()), true, false);
        key(intro, Key::Named(NamedKey::Backspace), true, false);
        assert_eq!(
            intro.inspection.as_ref().unwrap().chat_panel.input,
            b"Test draft"
        );
        // Return remains with the prompt's physical acknowledgement route.
        key(intro, Key::Named(NamedKey::Enter), true, false);
        assert!(requests.try_recv().is_err());
        assert_eq!(
            intro.inspection.as_ref().unwrap().chat_panel.input,
            b"Test draft"
        );
        for script_pause in [false, true] {
            for reason in [-2, 0, 2] {
                for suppressed in [false, true] {
                    let view = intro.inspection.as_mut().unwrap();
                    view.live_status.as_mut().unwrap().script_paused = script_pause;
                    view.apply_player_pause_reason(reason, suppressed);
                    let enabled = reason <= 0 && !suppressed;
                    assert_eq!(intro.chat_text_focused(), enabled);
                    key(intro, Key::Character("x".into()), true, false);
                    assert_eq!(
                        intro.inspection.as_ref().unwrap().chat_panel.input,
                        if enabled {
                            &b"Test draftx"[..]
                        } else {
                            &b"Test draft"[..]
                        }
                    );
                    key(intro, Key::Named(NamedKey::Backspace), true, false);
                    assert_eq!(
                        intro.inspection.as_ref().unwrap().chat_panel.input,
                        b"Test draft"
                    );
                }
            }
        }
        let view = intro.inspection.as_mut().unwrap();
        view.apply_player_pause_reason(0, false);
        let status = view.live_status.as_mut().unwrap();
        status.script_paused = false;
        view.game_options.open(false);
        assert!(!intro.chat_text_focused());
        key(intro, Key::Character("ignored".into()), true, false);
        key(intro, Key::Named(NamedKey::Backspace), true, false);
        assert_eq!(
            intro.inspection.as_ref().unwrap().chat_panel.input,
            b"Test draft"
        );
        intro.inspection.as_mut().unwrap().game_options.close();
        key(intro, Key::Character("z".into()), true, false);
        assert_eq!(
            intro.inspection.as_ref().unwrap().chat_panel.input,
            b"Test draftz"
        );
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn synthetic_focus_keys_cannot_edit_or_submit_the_retained_chat_draft() {
    with_intro(|intro| {
        let first = portrait(intro, 1);
        click(intro, first);
        key(intro, Key::Character("Test draft".into()), true, false);
        let (sender, requests) = mpsc::channel();
        intro.inspection.as_mut().unwrap()._fresh_session = Some(sender);
        intro.inspection_unfocus();
        for modifiers in [
            ModifiersState::empty(),
            ModifiersState::CONTROL,
            ModifiersState::SUPER,
        ] {
            for logical in [
                Key::Character("x".into()),
                Key::Named(NamedKey::Space),
                Key::Named(NamedKey::Backspace),
                Key::Named(NamedKey::Enter),
            ] {
                modified_key(intro, logical.clone(), true, true, modifiers);
                modified_key(intro, logical, false, true, modifiers);
                let panel = &intro.inspection.as_ref().unwrap().chat_panel;
                assert!(panel.open);
                assert_eq!(panel.input, b"Test draft");
                assert!(requests.try_recv().is_err());
            }
        }
        // Synthetic releases still retire held camera keys through the window route.
        intro.inspection.as_mut().unwrap().keys[0] = true;
        key(intro, Key::Named(NamedKey::ArrowRight), false, true);
        assert!(!intro.inspection.as_ref().unwrap().keys[0]);
        key(intro, Key::Character("x".into()), true, false);
        key(intro, Key::Named(NamedKey::Backspace), true, false);
        assert_eq!(
            intro.inspection.as_ref().unwrap().chat_panel.input,
            b"Test draft"
        );
        key(intro, Key::Named(NamedKey::Enter), true, false);
        assert!(
            matches!(requests.try_recv(), Ok(FreshRequest::Chat(text, _)) if text == b"Test draft")
        );
        let panel = &intro.inspection.as_ref().unwrap().chat_panel;
        assert!(panel.open);
        assert!(panel.input.is_empty());
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; no window or session"]
fn right_override_blocks_chat_portraits_and_retains_interrupted_release() {
    with_intro(|intro| {
        let first = portrait(intro, 1);
        let second = portrait(intro, 2);
        click(intro, first);
        intro.inspection_text("Test draft");
        let recipients = intro.inspection.as_ref().unwrap().chat_panel.recipients;
        intro.inspection_mouse(MouseButton::Right, true);
        click(intro, second);
        assert_eq!(
            intro.inspection.as_ref().unwrap().chat_panel.recipients,
            recipients
        );
        intro.inspection_mouse(MouseButton::Right, false);
        // The suppression gate must not clear a child's existing release latch.
        mouse(intro, second, true);
        intro.inspection_mouse(MouseButton::Right, true);
        intro.inspection_mouse(MouseButton::Right, false);
        mouse(intro, second, false);
        let panel = &intro.inspection.as_ref().unwrap().chat_panel;
        assert!(panel.recipients.0[1] && panel.recipients.0[2]);
        assert_eq!(panel.input, b"Test draft");
    });
}

//! CPU-only tests of the handlers used by Intro's live mouse/key routes.
use super::*;
use crate::live_host::{Host, Status};
use winit::{
    event::MouseButton,
    keyboard::{KeyCode, PhysicalKey},
};

fn with_view(test: impl FnOnce(&mut Inspection, &mpsc::Receiver<FreshRequest>) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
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
            let (sender, requests) = mpsc::channel();
            view._fresh_session = Some(sender);
            view.live_status = Some(Status::routing_test_fixture());
            test(&mut view, &requests);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn gate(view: &mut Inspection, reason: u8) {
    let mut pause = openmt2001::pause::State::default();
    pause.bytes[3] = reason;
    view.live_status.as_mut().unwrap().interface_input_enabled =
        Host::new([0.; 3]).interface_input_enabled(&pause);
}

fn dialog() -> crate::prompt::Request {
    crate::prompt::Request {
        script: None,
        dialog: Some(crate::human_dialog::Dialog {
            button_count: 2,
            callback: 17,
            context: 23,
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

fn key(keys: &mut dialog_keys::Input, code: KeyCode, down: bool) {
    keys.physical(process_frontend::PhysicalSample::Key {
        key: PhysicalKey::Code(code),
        down,
        repeat: false,
    });
}

#[test]
fn panel_admission_uses_signed_player_reason_and_suppression_only() {
    let mut host = Host::new([0.; 3]);
    for reason in [0, 1, 7, 127, 128, 255] {
        let pause = openmt2001::pause::State {
            bytes: [2, 3, 4, reason, 5, 0, 0, 0, 1],
        };
        assert_eq!(host.interface_input_enabled(&pause), reason as i8 <= 0);
        let before = host.policy.scheduler.iterations;
        host.toggle_speed_control(&pause);
        assert_eq!(
            host.policy.scheduler.iterations != before,
            reason as i8 <= 0
        );
    }
    host.policy.calendar.suppress_rollover_query = true;
    let pause = openmt2001::pause::State::default();
    let before = host.policy.scheduler.iterations;
    host.toggle_speed_control(&pause);
    assert_eq!(host.policy.scheduler.iterations, before);
    assert!(!host.interface_input_enabled(&pause));
}

#[test]
fn paused_prompt_key_events_are_consumed_and_new_resume_edges_reply() {
    with_view(|view, _| {
        for (code, button) in [(KeyCode::Enter, 0), (KeyCode::Backspace, 1)] {
            view.prompts = Default::default();
            view.prompts.submit(dialog());
            let mut keys = dialog_keys::Input::default();
            gate(view, 0);
            view.dialog_key_event1(&mut keys).unwrap(); // arm through the live handler
            gate(view, 1);
            key(&mut keys, code, true);
            view.dialog_key_event1(&mut keys).unwrap();
            assert!(view.prompts.take_dialog_replies().is_empty());
            assert!(view.prompts.request().is_some());
            gate(view, 0);
            view.dialog_key_event1(&mut keys).unwrap();
            assert!(
                view.prompts.take_dialog_replies().is_empty(),
                "held paused key is not replayed"
            );
            key(&mut keys, code, false);
            view.dialog_key_event1(&mut keys).unwrap();
            key(&mut keys, code, true);
            view.dialog_key_event1(&mut keys).unwrap();
            let replies = view.prompts.take_dialog_replies();
            assert_eq!(replies.len(), 1);
            assert_eq!(replies[0].button, button);
        }
    });
}

#[test]
fn paused_prompt_mouse_events_leave_dialog_and_notice_queued() {
    with_view(|view, requests| {
        let assets = crate::prompt::Assets::synthetic_frontend(vec![b"Test notice".to_vec()]);
        for choice in [true, false] {
            view.prompts = Default::default();
            let mut request = dialog();
            if !choice {
                request.dialog = None;
            }
            view.prompts.submit(request);
            let bounds = if choice {
                assets.dialog_buttons(2)[0]
            } else {
                assets.button_at([0.; 2])
            };
            view.pointer = Some([
                (bounds[0] + bounds[2]) as i32,
                (bounds[1] + bounds[3]) as i32,
            ]);
            gate(view, 1);
            for down in [true, false] {
                view.prompt_mouse(&assets, MouseButton::Left, down);
            }
            assert!(view.prompts.request().is_some());
            assert!(view.prompts.take_dialog_replies().is_empty());
            assert!(requests.try_recv().is_err());
            gate(view, 0);
            for down in [true, false] {
                view.prompt_mouse(&assets, MouseButton::Left, down);
            }
            if choice {
                assert_eq!(view.prompts.take_dialog_replies().len(), 1);
            } else {
                assert!(view.prompts.request().is_none());
            }
        }
    });
}

#[test]
fn paused_card_mouse_events_cannot_open_or_activate_buttons() {
    with_view(|view, requests| {
        let mut assets = crate::card_panel::Assets::routing_test_fixture();
        assets.entry = [10., 10., 190., 90.];
        assets.buttons =
            std::array::from_fn(|i| [50. + i as f32 * 30., 50., 70. + i as f32 * 30., 70.]);
        for action in 0..5 {
            let status = view.live_status.as_mut().unwrap();
            status.card_entry = openmt2001::card_panel::Entry {
                enabled: true,
                mode: 1,
                target: true,
            };
            status.card = (action > 0).then_some(openmt2001::card_panel::Panel {
                card: 1,
                body: 0,
                amount: None,
                buttons: [true; 4],
            });
            // All invented child bounds fit inside the entry hit rectangle,
            // so both edges use the live route without seeding capture state.
            let bounds = if action == 0 {
                assets.entry
            } else {
                assets.buttons[action - 1]
            };
            view.pointer = Some([
                (bounds[0] + bounds[2]) as i32,
                (bounds[1] + bounds[3]) as i32,
            ]);
            gate(view, 1);
            for down in [true, false] {
                assert!(view.card_mouse(&assets, MouseButton::Left, down));
            }
            assert!(requests.try_recv().is_err());
            gate(view, 0);
            for down in [true, false] {
                assert!(view.card_mouse(&assets, MouseButton::Left, down));
            }
            assert!(matches!(
                requests.try_recv().unwrap(),
                FreshRequest::Card(_)
            ));
        }
    });
}

#[test]
fn paused_clock_mouse_events_are_inert_and_speed_works_after_resume() {
    with_view(|view, requests| {
        use crate::time_panel::Button;
        gate(view, 1);
        for button in [
            Button::Speed,
            Button::Options,
            Button::ScenarioReminder,
            Button::Manager,
        ] {
            for down in [true, false] {
                view.time_mouse(Some(button), down);
            }
            assert!(view.time_pressed.is_none());
            assert!(requests.try_recv().is_err());
        }
        assert!(!view.game_options.open);
        assert!(!view.stats_requested);
        gate(view, 0);
        for down in [true, false] {
            view.time_mouse(Some(Button::Speed), down);
        }
        assert!(matches!(
            requests.try_recv().unwrap(),
            FreshRequest::ToggleSpeed
        ));
        assert!(requests.try_recv().is_err());
    });
}

#[test]
fn pause_prefix_preserves_effects_without_replaying_old_status_admission() {
    with_view(|view, _| {
        let (reply, pending) = mpsc::channel();
        view.status_pending = Some(pending);
        view.apply_player_pause_reason(1, false);
        assert!(!view.interface_input_enabled());
        assert!(view.pause_blocks_options());
        assert!(!city_keys::city_escape(
            city_keys::EscapePanel::None,
            view.pause_blocks_options()
        ));
        assert!(view.status_pending.is_some());
        let mut old = Status::routing_test_fixture();
        old.prompt_closes.push(17);
        reply.send(old).unwrap();
        let mut old = view.status_pending.take().unwrap().recv().unwrap();
        view.apply_pending_input_admission(&mut old);
        assert!(!old.interface_input_enabled);
        assert_eq!(old.prompt_closes, vec![17]);
        view.live_status = Some(old);
        assert!(view.last_status_query.elapsed().as_millis() >= 250);
        view.apply_player_pause_reason(0, false);
        assert!(view.interface_input_enabled());
        view.apply_player_pause_reason(0, true);
        assert!(!view.interface_input_enabled());
    });
}

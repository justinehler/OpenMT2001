//! K07 through the live mouse route: a city prompt left open when an auction
//! room starts is neither drawn, captured nor answerable (change_ui_mode
//! 0x4b5370 disables the Primary group), and a reminder opened in the room
//! is answered with OK in the room's own queue (TimePanel::show_details
//! 0x428b30, g_auction_modal).
use super::*;
use crate::live_host::{Host, Status};
use winit::event::MouseButton;

fn with_view(test: impl FnOnce(&mut Inspection) + Send + 'static) {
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
            let (sender, _requests) = mpsc::channel();
            view._fresh_session = Some(sender);
            view.live_status = Some(Status::routing_test_fixture());
            test(&mut view);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn level() -> openmt2001::level_catalog::Level {
    let mut level = openmt2001::level_catalog::Level {
        bytes: [0; openmt2001::level_catalog::RECORD_SIZE],
    };
    level.bytes[0x87c] = 1;
    level.bytes[1] = 1;
    level
}

fn room() -> openmt2001::auction_panel::Auction {
    let mut auction = openmt2001::auction_panel::Auction {
        visible: true,
        ..Default::default()
    };
    auction.controls.buttons_enabled = 0b1_1111;
    auction
}

/// Every frame the window takes the host's published queue (`Host::status`).
fn frame(view: &mut Inspection, host: &mut Host) {
    view.prompts = host.publish_prompts();
}

/// A full left click on the reminder's OK button, as the window delivers it.
fn click_ok(view: &mut Inspection, assets: &crate::prompt::Assets) {
    let ok = assets.dialog_buttons(1)[0];
    view.pointer = Some([(ok[0] + ok[2]) as i32, (ok[1] + ok[3]) as i32]);
    for down in [true, false] {
        view.prompt_mouse(assets, MouseButton::Left, down);
    }
}

#[test]
fn city_reminder_neither_blocks_nor_answers_in_the_room_and_returns_after_it() {
    with_view(|view| {
        let assets = crate::prompt::Assets::synthetic_frontend(vec![b"Test text".to_vec()]);
        let mut host = Host::new([0.; 3]);
        host.scenario_reminder(&level(), 0);
        frame(view, &mut host);
        assert!(view.prompts.blocks_controls(), "open in the city");
        let reminder = view.prompts.request().unwrap();

        host.auction = Some(room());
        frame(view, &mut host);
        assert!(!view.prompts.blocks_controls(), "room controls are free");
        assert!(!city_ui::prompt_captures(&view.prompts, false));
        assert!(host.auction_button_enabled(0), "the turn is not held");
        click_ok(view, &assets);
        assert!(view.prompts.take_dialog_replies().is_empty());
        assert!(host.city_prompts().lock().take_dialog_replies().is_empty());

        host.auction = None;
        frame(view, &mut host);
        assert!(view.prompts.blocks_controls(), "back after the room");
        assert_eq!(view.prompts.request(), Some(reminder));
        click_ok(view, &assets);
        assert_eq!(view.prompts.take_dialog_replies().len(), 1);
    });
}

#[test]
fn reminder_opened_in_the_room_answers_with_ok_and_leaves_the_city_queue_alone() {
    with_view(|view| {
        let assets = crate::prompt::Assets::synthetic_frontend(vec![b"Test text".to_vec()]);
        let mut host = Host::new([0.; 3]);
        host.scenario_reminder(&level(), 0);
        frame(view, &mut host);
        let city_reminder = view.prompts.request().unwrap();

        host.auction = Some(room());
        host.scenario_reminder(&level(), 0);
        frame(view, &mut host);
        assert!(view.prompts.blocks_controls(), "modal over the room");
        click_ok(view, &assets);
        assert_eq!(view.prompts.take_dialog_replies().len(), 1);
        view.prompts.lock().finish_dismiss(vec![]);
        assert!(view.prompts.request().is_none(), "room queue is empty");
        assert_eq!(host.city_prompts().request(), Some(city_reminder.clone()));

        // Left open at the close: dropped with the room.
        host.scenario_reminder(&level(), 0);
        frame(view, &mut host);
        assert!(view.prompts.request().is_some());
        host.auction = None;
        frame(view, &mut host);
        assert_eq!(view.prompts.request(), Some(city_reminder));
    });
}

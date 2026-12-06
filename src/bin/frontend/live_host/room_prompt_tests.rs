//! K07: an auction room owns its own modal queue. Entering a room parks the
//! city's queue (change_ui_mode 0x4b5370 disables the Primary group) and
//! returning exposes it again; a reminder opened inside the room goes to the
//! room's own queue (TimePanel::show_details 0x428b30 picks g_auction_modal).
use super::*;
use openmt2001::ai_messages::offers::auction::announcement::Panel;

fn level() -> openmt2001::level_catalog::Level {
    let mut level = openmt2001::level_catalog::Level {
        bytes: [0; openmt2001::level_catalog::RECORD_SIZE],
    };
    level.bytes[0x87c] = 1;
    level.bytes[1] = 1;
    level.bytes[0x44..0x48].copy_from_slice(&100u32.to_le_bytes());
    level.bytes[0x854..0x858].copy_from_slice(&101u32.to_le_bytes());
    level
}

fn timed(context: u32, remaining: i32) -> prompt_queue::Request {
    prompt_queue::Request {
        script: None,
        dialog: Some(openmt2001::human_dialog::Dialog {
            timeout_ticks: Some(remaining),
            timeout: true,
            context,
            button_count: 1,
            ..Default::default()
        }),
        title: 0,
        body: 0,
        dismissal_id: 0,
        card: None,
    }
}

fn open_room() -> Auction {
    let mut auction = Auction {
        visible: true,
        ..Default::default()
    };
    auction.controls.buttons_enabled = 0b1_1111;
    auction
}

/// What the UI is handed each frame: the same call `Host::status` makes.
fn shown(host: &mut Host) -> prompt_queue::SharedState {
    host.publish_prompts()
}
/// The visible modal's step in the panel walk (`visit_prompt`), then its close.
fn tick(host: &mut Host) -> Option<prompt_queue::TimeoutEvent> {
    host.tick_active_prompt()
}
fn finish(host: &mut Host) {
    host.finish_active_prompt();
}

/// One panel walk, ticking the visible modal as `visit_prompt` does.
fn walk(host: &mut Host) -> Vec<openmt2001::human_dialog::Reply> {
    let pause = openmt2001::pause::State::default();
    let mut replies = vec![];
    host.walk_interface(&pause, |host, panel| {
        if panel == Panel::Message
            && let Some(prompt_queue::TimeoutEvent::Dialog(reply)) = tick(host)
        {
            replies.push(reply);
            finish(host);
        }
        Ok(())
    })
    .unwrap();
    replies
}

fn contexts(prompts: &prompt_queue::SharedState) -> Vec<u32> {
    let mut contexts = vec![];
    let mut at = prompts.lock().head;
    while let Some(index) = at {
        let state = prompts.lock();
        contexts.push(
            state.slots[index]
                .request
                .as_ref()
                .unwrap()
                .dialog
                .unwrap()
                .context,
        );
        at = state.slots[index].next;
    }
    contexts
}

#[test]
fn city_reminder_is_parked_while_a_room_is_open_and_returns_afterwards() {
    let mut host = Host::new([0.; 3]);
    host.set_running(true);
    host.scenario_reminder(&level(), 6);
    let city = shown(&mut host);
    assert!(city.visible() && city.blocks_controls());
    let reminder = city.request().unwrap();

    // The room starts with the reminder still open.
    host.auction = Some(open_room());
    let visible = shown(&mut host);
    assert!(!visible.visible(), "the city prompt is not presented");
    assert!(!visible.blocks_controls(), "and does not block the room");
    assert!(visible.request().is_none(), "and cannot be answered");
    assert!(host.auction_button_enabled(0), "the human's turn is open");
    assert_eq!(host.prompt_state.request(), Some(reminder.clone()), "kept");

    // Returning to the city shows the same reminder again.
    host.auction = None;
    let back = shown(&mut host);
    assert!(back.visible() && back.blocks_controls());
    assert_eq!(back.request(), Some(reminder));
}

#[test]
fn city_prompts_do_not_age_in_the_room_and_keep_their_order() {
    let mut host = Host::new([0.; 3]);
    host.game_active = true; // interface mode 0 in the city, 1 in a room
    host.pending_prompts.push(timed(11, 30));
    host.pending_prompts.push(timed(22, 30));
    host.scenario_reminder(&level(), 6);
    assert_eq!(contexts(&shown(&mut host)).len(), 3);
    for _ in 0..10 {
        assert!(walk(&mut host).is_empty());
    }
    let aged = host.prompt_state.lock().slots.clone();

    host.auction = Some(open_room());
    // Long enough to outlast every timeout in the city queue.
    for _ in 0..200 {
        assert!(
            walk(&mut host).is_empty(),
            "no city prompt replies in a room"
        );
        assert!(!shown(&mut host).visible());
    }
    let parked = host.prompt_state.lock().slots.clone();
    for (before, after) in aged.iter().zip(&parked) {
        assert_eq!(before.remaining, after.remaining, "timeouts are frozen");
        assert_eq!(before.request, after.request);
    }

    // A city-owned message (notice, card, offer result) produced during the
    // room joins the city queue.
    host.pending_prompts.push(timed(33, 30));
    assert!(!shown(&mut host).visible());

    host.auction = None;
    let city = shown(&mut host);
    assert!(city.visible());
    assert_eq!(contexts(&city), vec![11, 22, 0, 33]);
    // The first head keeps ageing from where it stopped.
    let replies = (0..40).flat_map(|_| walk(&mut host)).collect::<Vec<_>>();
    assert_eq!(replies.first().map(|reply| reply.context), Some(11));
}

#[test]
fn reminder_opened_in_the_room_uses_its_own_four_slot_queue_and_is_dropped() {
    let mut host = Host::new([0.; 3]);
    host.set_running(true);
    host.scenario_reminder(&level(), 6); // the city's own reminder
    host.pending_prompts.push(timed(5, 1000));
    shown(&mut host);
    host.auction = Some(open_room());
    assert!(!shown(&mut host).visible());

    let city_pending = host.pending_prompts.len();
    host.scenario_reminder(&level(), 6);
    let room = shown(&mut host);
    assert_eq!(host.pending_prompts.len(), city_pending, "not for the city");
    assert!(room.visible() && room.blocks_controls());
    assert!(
        room.request()
            .unwrap()
            .dialog
            .is_some_and(|d| d.button_count == 1)
    );
    assert_eq!(
        host.prompt_state
            .lock()
            .slots
            .iter()
            .filter(|s| s.active)
            .count(),
        2
    );

    // Four slots: a fifth message replaces the last one.
    for _ in 0..5 {
        host.scenario_reminder(&level(), 6);
    }
    assert_eq!(room.lock().slots.iter().filter(|s| s.active).count(), 4);

    // OK dismisses only the room's head.
    room.lock().dialog_button(0);
    let replies = room.lock().take_dialog_replies();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].button, 0);
    finish(&mut host);
    assert_eq!(room.lock().slots.iter().filter(|s| s.active).count(), 3);
    assert_eq!(
        host.prompt_state
            .lock()
            .slots
            .iter()
            .filter(|s| s.active)
            .count(),
        2
    );

    // Closing the room discards what is left of the room's queue.
    host.auction = None;
    let city = shown(&mut host);
    assert!(room.request().is_none() && !room.lock().slots.iter().any(|s| s.active));
    assert_eq!(contexts(&city).len(), 2, "the city queue is back untouched");
    assert_eq!(city.request().unwrap().dialog.unwrap().button_count, 1);

    // A later room starts with an empty queue.
    host.auction = Some(open_room());
    assert!(!shown(&mut host).visible());
}

fn script_message() -> prompt_queue::Request {
    script_request(
        &[
            openmt2001::lua4::Value::Number(1.),
            openmt2001::lua4::Value::Number(2.),
        ],
        false,
        true,
    )
    .unwrap()
}

#[test]
fn script_messages_arriving_in_a_room_belong_to_the_rooms_modal() {
    // ui_create_message / ui_create_prompt pick g_auction_modal while
    // auction_camera_changed == 2 (0x4db4b0), the city modal otherwise.
    let mut host = Host::new([0.; 3]);
    host.game_active = true;
    host.admit_script_message(script_message());
    assert_eq!(host.pending_prompts.len(), 1, "outside a room: the city's");
    assert!(shown(&mut host).visible());
    host.policy.scheduler.iterations = 4;

    host.auction = Some(open_room());
    assert!(!shown(&mut host).visible(), "the parked city message");
    host.admit_script_message(script_message());
    let room = shown(&mut host);
    assert_eq!(host.pending_prompts.len(), 1, "not queued for the city");
    assert!(room.visible(), "shown over the room");
    assert_eq!(host.policy.scheduler.iterations, 1, "modal admission");
    assert_eq!(contexts(host.city_prompts()).len(), 1);

    // ui_dismiss_prompt closes the room's modal, not the parked city one.
    host.route_script_close();
    assert!(shown(&mut host).request().is_none());
    assert_eq!(contexts(host.city_prompts()).len(), 1);

    // The room's script message ends with the room; the city's is back.
    host.admit_script_message(script_message());
    host.auction = None;
    let city = shown(&mut host);
    assert!(city.visible());
    assert_eq!(contexts(&city).len(), 1);
    host.route_script_close();
    assert_eq!(host.pending_prompt_closes, vec![1]);
}

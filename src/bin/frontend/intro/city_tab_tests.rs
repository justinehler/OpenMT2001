//! CPU physical-key dispatch shared with Intro::apply_camera_shortcut.
use super::*;
use crate::intro::{FreshRequest, Inspection, camera_live, camera_producer, citizen};
use std::sync::mpsc;

fn view() -> Inspection {
    camera_live::host_primary_containing_tests::inspection_products(
        openmt2001::render_scene::Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    )
}
fn key(code: KeyCode, down: bool) -> PhysicalSample {
    PhysicalSample::Key {
        key: PhysicalKey::Code(code),
        down,
        repeat: false,
    }
}
fn tab(input: &mut Input, view: &mut Inspection, busy: u8) {
    let strategic = view.camera;
    input.dispatch_tab(
        key(KeyCode::Tab, true),
        Some(view),
        true,
        busy,
        false,
        strategic,
    );
}

#[test]
fn tab_dispatch_accepts_primary_panels_and_hides_them_on_strategic_entry() {
    for panel in 0..3 {
        let mut view = view();
        if panel == 0 {
            view.planning = Some(crate::build_view::State::mouse_admission_test_fixture());
        } else {
            view.adjustment = Some(crate::business_adjustment::State::input_test_fixture(
                panel == 2,
                false,
            ));
        }
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.tutorial_controls.all_disabled = true;
        // 0x4ba643 uses selected-level busy, independently of the orbit-input
        // flag read by 0x482620/0x481fe0. Primary panels do not reject Tab.
        status.tutorial_controls.camera_disabled = true;
        view.live_status = Some(status);
        let mut input = Input::default();
        tab(&mut input, &mut view, 0);
        assert!(view.strategic);
        assert!(view.planning.is_none() && view.adjustment.is_none());
        tab(&mut input, &mut view, 0);
        assert!(view.strategic, "held Tab does not toggle again");
        input.dispatch_tab(
            key(KeyCode::Tab, false),
            Some(&mut view),
            true,
            0,
            false,
            crate::intro::fresh_city_camera().0,
        );
        tab(&mut input, &mut view, 0);
        assert!(!view.strategic);
    }
}

#[test]
fn tab_dispatch_keeps_busy_secondary_mode_media_focus_and_left_alt_gates() {
    for gate in 0..6 {
        let mut view = view();
        let mut input = Input::default();
        if gate == 1 {
            view.game_options.open = true;
        }
        if gate == 2 {
            view.camera_navigation =
                Some(camera_live::navigation::State::new(1, 1, 0, [0; 3], None));
        }
        if gate == 5 {
            input.sample(key(KeyCode::AltLeft, true), Gates::default());
        }
        let strategic = view.camera;
        input.dispatch_tab(
            key(KeyCode::Tab, true),
            Some(&mut view),
            gate != 3,
            u8::from(gate == 0),
            gate == 4,
            strategic,
        );
        assert!(!view.strategic, "gate {gate}");
        // Opening admission while held does not turn a swallowed edge into a press.
        view.game_options.open = false;
        view.camera_navigation = None;
        input.sample(key(KeyCode::AltLeft, false), Gates::default());
        tab(&mut input, &mut view, 0);
        assert!(!view.strategic);
    }
    let mut view = view();
    let mut input = Input::default();
    input.sample(key(KeyCode::AltRight, true), Gates::default());
    view.chat_panel.open = true;
    tab(&mut input, &mut view, 0);
    assert!(view.strategic, "right Alt and chat focus do not reject Tab");
}

#[test]
fn tab_live_queue_hides_primary_panels_after_camera_commit_and_preserves_edits() {
    for apartment in [false, true] {
        let mut view = view();
        view.adjustment = Some(crate::business_adjustment::State::input_test_fixture(
            apartment, true,
        ));
        let epoch = citizen::tests::epoch();
        let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
        let initial =
            camera_producer::Initial::prepare(None, None, camera_producer::Controls::read(&view))
                .unwrap();
        let mut parked = Some(camera_producer::new_process_owner().unwrap());
        view.camera_producer =
            Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
        view.camera_epoch = Some(epoch);
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        tab(&mut Input::default(), &mut view, 0);
        assert!(
            !view.strategic && view.adjustment.is_some(),
            "admission only queues the transaction"
        );
        let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap() else {
            panic!("expected compass turn")
        };
        let (payload, completed) =
            camera_producer::tests::selection_payload(turn, camera_producer::Resolved::Local);
        reply.send(Ok(payload)).unwrap();
        let selection = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
        view.service_camera_turns(&selection, None);
        assert!(completed.try_recv().unwrap().is_ok());
        assert!(view.strategic && view.adjustment.is_none());
        assert_eq!(view.retiring_adjustments.len(), 1);
        view.poll_retiring_adjustments();
        assert!(matches!(
            requests.try_recv().unwrap(),
            FreshRequest::EditBusiness {
                action: crate::business_edit::Action::Apply,
                ..
            }
        ));
    }
}

#[test]
fn tab_selected_level_query_waits_for_the_worker_before_polling_the_edge() {
    let mut pending = ResidentInput::default();
    let (reply, answer) = mpsc::channel();
    pending.push(key(KeyCode::Tab, true), Some(answer));
    assert!(pending.poll().is_none());
    reply.send(1).unwrap();
    let (sample, busy) = pending.poll().unwrap();
    let mut view = view();
    let strategic = view.camera;
    Input::default().dispatch_tab(
        sample,
        Some(&mut view),
        true,
        busy.unwrap(),
        false,
        strategic,
    );
    assert!(!view.strategic);
}

#[test]
fn tab_live_round_trip_restores_camera_and_the_entry_property_unless_one_is_picked() {
    use crate::selection::Hit;
    // (entry selection, pick made in strategic view, selection after the return).
    // 0x40f890 hands the entry property back with its related building cleared
    // (a business returns as its property); a strategic pick replaces it.
    let block = Hit {
        category: 3,
        building: None,
    };
    let business = Hit {
        category: 3,
        building: Some(5),
    };
    let picked = Hit {
        category: 7,
        building: None,
    };
    for (entry, selected, expected) in [
        (block, None, block),
        (business, None, block),
        (block, Some(picked), picked),
        (business, Some(picked), picked),
    ] {
        let mut view = view();
        view.selected = Some(entry);
        let original = view.camera;
        let mut physical = camera_live::PhysicalInput::default();
        crate::intro::process_frontend::project_camera_sample(
            &mut physical,
            Some(&mut view),
            key(KeyCode::ArrowRight, true),
        )
        .unwrap();
        let epoch = citizen::tests::epoch();
        let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
        let initial =
            camera_producer::Initial::prepare(None, None, camera_producer::Controls::read(&view))
                .unwrap();
        let mut parked = Some(camera_producer::new_process_owner().unwrap());
        view.camera_producer =
            Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
        view.camera_epoch = Some(epoch);
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        let selection = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
        let mut input = Input::default();
        for entering in [true, false] {
            tab(&mut input, &mut view, 0);
            let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap() else {
                panic!("expected compass turn")
            };
            let (payload, completed) =
                camera_producer::tests::selection_payload(turn, camera_producer::Resolved::Local);
            reply.send(Ok(payload)).unwrap();
            view.service_camera_turns(&selection, None);
            assert!(completed.try_recv().unwrap().is_ok());
            assert_eq!(view.strategic, entering);
            assert!(
                view.keys[0],
                "a physically held arrow survives compass completion"
            );
            if entering {
                assert!(view.selected.is_none());
                // Strategic picking commits this independently of the camera.
                view.selected = selected;
                input.sample(key(KeyCode::Tab, false), Gates::default());
            }
        }
        assert_eq!(view.selected, Some(expected));
        assert_eq!(view.camera.eye, original.eye);
        assert_eq!(view.camera.target, original.target);
        crate::intro::process_frontend::project_camera_sample(
            &mut physical,
            Some(&mut view),
            key(KeyCode::ArrowRight, false),
        )
        .unwrap();
        assert!(!view.keys[0], "the real release still clears the arrow");
    }
}

#[test]
fn tab_live_resident_round_trip_preserves_follow_camera_and_resident_selection() {
    for first_person in [false, true] {
        let mut view = view();
        let epoch = citizen::tests::epoch();
        let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
        let initial =
            camera_producer::Initial::prepare(None, None, camera_producer::Controls::read(&view))
                .unwrap();
        let mut parked = Some(camera_producer::new_process_owner().unwrap());
        view.camera_producer =
            Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
        view.camera_epoch = Some(epoch);
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        let (_pool, snapshot) = citizen::snapshot_fixture();
        view.pick_citizen(snapshot.query.id, snapshot.query.kind, first_person)
            .unwrap();
        let FreshRequest::Citizen { reply, .. } = requests.try_recv().unwrap() else {
            panic!("expected resident query")
        };
        reply
            .send(Ok(Some(snapshot)))
            .unwrap_or_else(|_| panic!("closed resident reply"));
        view.poll_citizen().unwrap();
        while requests.try_recv().is_ok() {}
        let selection = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
        view.update_citizen_camera(&selection, 1., citizen::tests::idle_camera_input())
            .unwrap();
        let followed = view.camera;
        let raw = *view
            .camera_producer
            .as_ref()
            .unwrap()
            .capture()
            .records()
            .first()
            .unwrap();
        let mut input = Input::default();
        for entering in [true, false] {
            tab(&mut input, &mut view, 0);
            let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap() else {
                panic!("expected compass turn")
            };
            let (payload, completed) =
                camera_producer::tests::selection_payload(turn, camera_producer::Resolved::Local);
            reply.send(Ok(payload)).unwrap();
            view.service_camera_turns(&selection, None);
            assert!(completed.try_recv().unwrap().is_ok());
            assert_eq!(view.strategic, entering);
            // Strategic view shows no resident report; the original (Wine) has
            // the same resident selected again after the return.
            assert_eq!(view.citizen.active.is_none(), entering);
            assert!(view.citizen.following().is_some());
            if entering {
                let overhead = view.camera;
                view.update_citizen_camera(&selection, 1., citizen::tests::idle_camera_input())
                    .unwrap();
                assert_eq!(view.camera.eye, overhead.eye);
                assert_eq!(view.camera_producer.as_ref().unwrap().kind(), 4);
                input.sample(key(KeyCode::Tab, false), Gates::default());
            }
        }
        assert_eq!(view.camera.eye, followed.eye);
        assert_eq!(view.camera.target, followed.target);
        assert_eq!(
            *view
                .camera_producer
                .as_ref()
                .unwrap()
                .capture()
                .records()
                .first()
                .unwrap(),
            raw
        );
        view.update_citizen_camera(&selection, 1., citizen::tests::idle_camera_input())
            .unwrap();
        assert_eq!(
            view.navigator_arrow_pose().unwrap(),
            view.camera_producer.as_ref().unwrap().navigator_pose(),
            "the navigator follows the restored resident camera, independently of its report",
        );
        assert_eq!(
            view.camera_producer.as_ref().unwrap().kind(),
            if first_person { 10 } else { 9 }
        );
    }
}

// Resident follow through the real key route: 0x4ba79b (G), 0x4ba8bf (Alt+F)
// and 0x4baf10 (Tab). Each key goes through camera_keys::Input::sample and the
// shared Inspection::apply_camera_action, as Intro::apply_camera_shortcut does.
struct Follow {
    view: Inspection,
    requests: mpsc::Receiver<FreshRequest>,
    selection: crate::selection::Assets,
    input: Input,
    snapshot_id: usize,
    _pool: openmt2001::resident::AuxiliaryPool,
    base: citizen::Snapshot,
}
fn follow_setup() -> Follow {
    let (pool, base) = citizen::snapshot_fixture();
    let mut view = view();
    let epoch = citizen::tests::epoch();
    let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
    let initial =
        camera_producer::Initial::prepare(None, None, camera_producer::Controls::read(&view))
            .unwrap();
    let mut parked = Some(camera_producer::new_process_owner().unwrap());
    view.camera_producer =
        Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
    view.camera_epoch = Some(epoch);
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    Follow {
        view,
        requests,
        selection: crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]),
        input: Input::default(),
        snapshot_id: base.query.id,
        _pool: pool,
        base,
    }
}
impl Follow {
    fn gates(&self) -> Gates {
        Gates {
            active: true,
            free_camera: true,
            resident_cycle: true,
            city_view: true,
            ..Default::default()
        }
    }
    /// A physical key edge, routed like Intro::apply_camera_shortcut.
    fn press(&mut self, code: KeyCode) -> Option<Action> {
        let action = self.input.sample(key(code, true), self.gates());
        if let Some(action) = action {
            let strategic = self.view.camera;
            self.view
                .apply_camera_action(action, strategic, &self.selection);
        }
        action
    }
    fn release(&mut self, code: KeyCode) {
        assert_eq!(self.input.sample(key(code, false), self.gates()), None);
    }
    /// The worker answers every queued request; replies carry `snapshot`.
    fn serve(
        &mut self,
        snapshot: impl Fn(&citizen::Snapshot) -> citizen::Snapshot,
    ) -> Vec<Option<usize>> {
        let mut after = vec![];
        while let Ok(request) = self.requests.try_recv() {
            match request {
                FreshRequest::NextCitizen {
                    after: previous,
                    reply,
                } => {
                    after.push(previous);
                    reply.send(Ok(Some(snapshot(&self.base)))).unwrap();
                }
                FreshRequest::Citizen { reply, .. } => {
                    reply.send(Ok(Some(snapshot(&self.base)))).unwrap();
                }
                FreshRequest::CameraTurn { turn, reply } => {
                    let (payload, completed) = camera_producer::tests::selection_payload(
                        turn,
                        camera_producer::Resolved::Local,
                    );
                    reply.send(Ok(payload)).unwrap();
                    self.view.service_camera_turns(&self.selection, None);
                    assert!(completed.try_recv().unwrap().is_ok());
                }
                _ => (),
            }
        }
        after
    }
    /// G: the next household is selected and followed (kind 9 third person).
    fn cycle(&mut self) -> Vec<Option<usize>> {
        assert_eq!(self.press(KeyCode::KeyG), Some(Action::NextResident));
        self.release(KeyCode::KeyG);
        self.view.poll_citizen().unwrap();
        let after = self.serve(Clone::clone);
        self.view.poll_citizen().unwrap();
        self.serve(Clone::clone);
        self.follow_frame();
        after
    }
    fn follow_frame(&mut self) {
        self.view
            .update_citizen_camera(&self.selection, 1., citizen::tests::idle_camera_input())
            .unwrap();
    }
    fn alt_f(&mut self) {
        assert_eq!(
            self.input.sample(key(KeyCode::AltLeft, true), self.gates()),
            None
        );
        assert_eq!(self.press(KeyCode::KeyF), Some(Action::FreeCamera));
        self.release(KeyCode::KeyF);
        self.input
            .sample(key(KeyCode::AltLeft, false), self.gates());
        self.serve(Clone::clone);
    }
    fn tab(&mut self) {
        assert_eq!(self.press(KeyCode::Tab), Some(Action::CityView));
        self.release(KeyCode::Tab);
        self.serve(Clone::clone);
    }
    fn kind(&self) -> u32 {
        self.view.camera_producer.as_ref().unwrap().kind()
    }
    fn raw(&self) -> [u8; 196] {
        *self
            .view
            .camera_producer
            .as_ref()
            .unwrap()
            .capture()
            .records()
            .first()
            .unwrap()
    }
}

#[test]
fn g_then_alt_f_keeps_the_resident_selection_and_leaves_the_follow_camera_for_flight() {
    let mut run = follow_setup();
    assert_eq!(run.cycle(), [None], "G starts from the first household");
    assert_eq!(run.kind(), 9);
    assert!(run.view.citizen.active.is_some());
    assert!(run.view.resident_camera_runs());
    let followed = run.raw();
    run.alt_f();
    // 0x4ba8bf seeds the origin and selects kind 0; it clears no selection.
    assert_eq!(run.kind(), 0, "Alt+F selects built-in flight");
    assert!(
        run.view.citizen.active.is_some(),
        "the committed resident and its report stay selected"
    );
    assert!(run.view.selected.is_none());
    assert!(!run.view.resident_camera_runs(), "kind 0 runs no follow");
    // The eye is the followed camera's requested eye, not a restored older pose.
    assert_eq!(run.raw()[0x34..0x40], followed[0x34..0x40]);
    let flown = run.view.camera;
    run.follow_frame();
    assert_eq!(run.kind(), 0, "a follow update cannot retake the camera");
    assert_eq!(run.view.camera.eye, flown.eye);
    // G keeps cycling from the resident that is still selected.
    assert_eq!(run.cycle(), [Some(run.snapshot_id)]);
    assert_eq!(run.kind(), 9);
}

#[test]
fn g_tab_tab_resumes_the_follow_and_keeps_the_same_resident_selected() {
    let mut run = follow_setup();
    run.cycle();
    let followed = run.raw();
    run.tab();
    assert!(run.view.strategic);
    assert_eq!(run.kind(), 4);
    assert!(
        run.view.citizen.active.is_none(),
        "strategic view shows no resident report"
    );
    assert!(run.view.citizen.following().is_some());
    run.tab();
    assert!(!run.view.strategic);
    assert!(
        run.view.citizen.active.is_some(),
        "Wine: the same resident is selected again after Tab Tab"
    );
    assert_eq!(run.raw(), followed, "the saved camera record returns whole");
    assert_eq!(run.kind(), 9);
    assert!(run.view.resident_camera_runs(), "the follow callback runs");
    // The follow target is still the resident: a moved resident moves the camera.
    let before = run.view.camera;
    std::thread::sleep(std::time::Duration::from_millis(120));
    run.view.poll_citizen().unwrap();
    run.serve(|base| {
        let mut moved = base.clone();
        moved.follow.position[0] += 40.;
        moved.follow.local_xz[0] += 40.;
        moved
    });
    run.view.poll_citizen().unwrap();
    run.follow_frame();
    assert_eq!(run.kind(), 9);
    assert_ne!(run.view.camera.target, before.target);
    // The resident is still selected, so G advances from it.
    assert_eq!(run.cycle(), [Some(run.snapshot_id)]);
}

#[test]
fn g_alt_f_tab_tab_returns_to_flight_with_the_selection_and_no_follow() {
    let mut run = follow_setup();
    run.cycle();
    run.alt_f();
    assert_eq!(run.kind(), 0);
    let flight = run.raw();
    run.tab();
    assert_eq!(run.kind(), 4);
    assert!(run.view.citizen.active.is_none());
    run.tab();
    assert!(!run.view.strategic);
    // The saved record is the flight camera: Tab never returns to the follow.
    assert_eq!(run.kind(), 0);
    assert_eq!(run.raw(), flight);
    assert!(
        run.view.citizen.active.is_some(),
        "Wine: the resident stays selected after Tab Tab"
    );
    assert!(
        !run.view.resident_camera_runs(),
        "the follow does not resume"
    );
    let flown = run.view.camera;
    run.follow_frame();
    assert_eq!(run.kind(), 0);
    assert_eq!(run.view.camera.eye, flown.eye);
    // Leaving flight is a new selection: G advances and follows again.
    assert_eq!(run.cycle(), [Some(run.snapshot_id)]);
    assert_eq!(run.kind(), 9);
    assert!(run.view.citizen.active.is_some());
}

#[test]
fn g_with_planner_or_adjustment_open_still_selects_the_next_resident() {
    // 0x4ba79b has no planner or adjustment veto, so the overlay does not block G.
    // What happens to the overlay itself is not established from the source.
    for planner in [true, false] {
        let mut run = follow_setup();
        if planner {
            run.view.planning = Some(crate::build_view::State::mouse_admission_test_fixture());
        } else {
            run.view.adjustment = Some(crate::business_adjustment::State::input_test_fixture(
                false, false,
            ));
        }
        assert!(crate::intro::camera_live::flight::modal(&run.view));
        run.cycle();
        assert!(
            run.view.citizen.active.is_some(),
            "the resident is selected"
        );
        assert_eq!(run.kind(), 9);
    }
}

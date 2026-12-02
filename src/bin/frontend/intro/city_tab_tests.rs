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
fn tab_live_round_trip_restores_camera_and_keeps_strategic_selection() {
    for selected in [
        None,
        Some(crate::selection::Hit {
            category: 7,
            building: None,
        }),
    ] {
        let mut view = view();
        view.selected = Some(crate::selection::Hit {
            category: 3,
            building: None,
        });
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
        assert_eq!(view.selected, selected);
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
fn tab_live_resident_round_trip_preserves_follow_camera_without_old_selection() {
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
            assert!(
                view.citizen.active.is_none(),
                "entry clears the committed resident report"
            );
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

//! CPU regressions through the management routes called by Intro's live handlers.
use super::*;

fn fixture() -> (Assets, Box<Inspection>) {
    let (assets, mut operations) = crate::business_view::candidate_input_fixture();
    operations.mode = 3;
    let mut view = Box::new(
        camera_live::host_primary_containing_tests::inspection_products(
            Scene::routing_test_fixture(),
            [0.; 4],
            [0.; 4],
            [0.; 4],
            crate::auction_audio::Assets::routing_test_fixture(),
            crate::transport_audio::Assets::routing_test_fixture(),
            crate::era_audio::Assets::routing_test_fixture(),
            crate::gameplay_sound::Assets::default(),
        ),
    );
    view.operations = operations;
    (assets, view)
}

fn pointer(view: &mut Inspection, point: [i32; 2]) {
    // The window stores 1280x960 UI coordinates; management uses 640x480.
    view.pointer = Some(point.map(|p| p * 2));
}

#[test]
fn candidate_tap_selects_on_release_and_drag_follows_enabled_rows() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            let top = assets.layout.list_top as i32;
            pointer(&mut view, [20, top + 5]);
            assert!(mouse(&mut view, &assets, MouseButton::Left, true));
            assert_eq!(view.operations.selected, None);
            mouse(&mut view, &assets, MouseButton::Left, false);
            held(&mut view, &assets, false);
            assert_eq!(
                view.operations.selected,
                Some(0),
                "a quick tap commits on release even without held service"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets, false);
            assert_eq!(view.operations.selected, Some(0));
            pointer(&mut view, [20, top + 15]);
            view.operations
                .pointer(&assets, Some([20., (top + 15) as f32]));
            assert_eq!(
                view.operations.selected,
                Some(0),
                "motion alone does not select"
            );
            held(&mut view, &assets, false);
            assert_eq!(view.operations.selected, Some(1));
            pointer(&mut view, [300, 400]);
            held(&mut view, &assets, false);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "outside the list retains the quote"
            );
            mouse(&mut view, &assets, MouseButton::Left, false);
            pointer(&mut view, [20, top + 25]);
            held(&mut view, &assets, false);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "release ends selection tracking"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            view.operations
                .inspection
                .as_mut()
                .unwrap()
                .permissions
                .convert = false;
            held(&mut view, &assets, false);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "disabled list cannot change choice"
            );
            view.details_visible = false;
            held(&mut view, &assets, false);
            assert!(
                !view.operations.captured(),
                "hidden panel cancels the gesture"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn track_tap_and_motion_wait_for_held_service() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            pointer(&mut view, [188, 200]);
            assert!(mouse(&mut view, &assets, MouseButton::Left, true));
            assert_eq!(view.operations.scroll, 0);
            mouse(&mut view, &assets, MouseButton::Left, false);
            held(&mut view, &assets, false);
            assert_eq!(
                view.operations.scroll, 0,
                "unserviced track tap leaves position alone"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets, false);
            let middle = view.operations.scroll;
            assert!(middle > 0);
            pointer(&mut view, [188, 400]);
            view.operations.pointer(&assets, Some([188., 400.]));
            assert_eq!(
                view.operations.scroll, middle,
                "motion alone leaves position alone"
            );
            held(&mut view, &assets, false);
            let bottom = view.operations.scroll;
            assert!(
                bottom > middle,
                "captured track follows an outside hold and clamps"
            );
            mouse(&mut view, &assets, MouseButton::Left, false);
            pointer(&mut view, [188, 110]);
            held(&mut view, &assets, false);
            assert_eq!(view.operations.scroll, bottom, "release ends track capture");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn wheel_uses_the_same_physical_row_range_as_the_live_track() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for wrapped in [false, true] {
                let (plain_assets, mut view) = fixture();
                let assets = if wrapped {
                    let (assets, mut operations) =
                        crate::business_view::wrapped_candidate_input_fixture();
                    operations.mode = 3;
                    view.operations = operations;
                    assets
                } else {
                    plain_assets
                };
                let point = if wrapped { [92, 110] } else { [188, 200] };
                pointer(&mut view, point);
                mouse(&mut view, &assets, MouseButton::Left, true);
                pointer(&mut view, [point[0], 400]);
                held(&mut view, &assets, false);
                mouse(&mut view, &assets, MouseButton::Left, false);
                let bottom = view.operations.scroll;
                let count = view
                    .operations
                    .inspection
                    .as_ref()
                    .unwrap()
                    .conversions
                    .len();
                assert!(bottom > 0);
                assert_eq!(
                    bottom > count,
                    wrapped,
                    "wrapping adds physical rows beyond candidate count"
                );
                pointer(&mut view, point);
                assert!(wheel(&mut view, &assets, -1));
                assert_eq!(
                    view.operations.scroll, bottom,
                    "wheel at track maximum cannot jump upward or overscroll"
                );
                wheel(&mut view, &assets, 1);
                assert_eq!(view.operations.scroll, bottom - 1);
                wheel(&mut view, &assets, i32::MAX);
                assert_eq!(view.operations.scroll, 0);
                wheel(&mut view, &assets, i32::MIN);
                assert_eq!(view.operations.scroll, bottom);
                pointer(&mut view, [300, 400]);
                assert!(!wheel(&mut view, &assets, 1));
                assert_eq!(
                    view.operations.scroll, bottom,
                    "wheel outside the panel is ignored"
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn refused_candidate_action_keeps_quote_and_allows_retry_then_acceptance_clears_it() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            view.operations.inspection.as_mut().unwrap().conversions[1].price = 456.75;
            pointer(&mut view, [20, assets.layout.list_top as i32 + 15]);
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets, false);
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(view.operations.selected, Some(1));
            let [l, t, r, b] = assets.layout.action;
            let action_point = [((l + r) * 0.5) as i32, ((t + b) * 0.5) as i32];
            pointer(&mut view, action_point);
            let expected = openmt2001::business_controls::Action::Convert { selected_label: 1 };
            for submitted in [false, true] {
                mouse(&mut view, &assets, MouseButton::Left, true);
                mouse(&mut view, &assets, MouseButton::Left, false);
                assert_eq!(view.operations.action.take(), Some(expected));
                let (reply, answer) = mpsc::channel();
                view.operations.action_pending = Some(answer);
                assert!(
                    !view
                        .operations
                        .enabled_cursor_hover(&assets, Some(action_point.map(|p| p as f32)))
                );
                reply.send(Ok(submitted)).unwrap();
                // This is the reply poll used by the live draw's management sync.
                view.operations.poll();
                assert_eq!(view.operations.selected, (!submitted).then_some(1));
                assert_eq!(
                    view.operations.inspection.as_ref().unwrap().conversions[1].price,
                    456.75
                );
                assert_eq!(
                    view.operations
                        .enabled_cursor_hover(&assets, Some(action_point.map(|p| p as f32))),
                    !submitted
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn right_override_suspends_candidate_and_track_holds_without_canceling_capture() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for track in [false, true] {
                let (assets, mut view) = fixture();
                let top = assets.layout.list_top as i32;
                let initial = if track { [188, 200] } else { [20, top + 5] };
                let next = if track { [188, 280] } else { [20, top + 15] };
                pointer(&mut view, initial);
                view.track_panel_right_button(MouseButton::Right, true);
                assert!(mouse(&mut view, &assets, MouseButton::Right, true));
                assert_eq!(view.mouse_buttons, [false; 2]);
                assert!(view.toolbar_right_held);
                mouse(&mut view, &assets, MouseButton::Left, true);
                held(&mut view, &assets, false);
                mouse(&mut view, &assets, MouseButton::Left, false);
                assert_eq!(
                    (view.operations.selected, view.operations.scroll),
                    (None, 0)
                );
                assert!(!view.operations.captured());

                view.track_panel_right_button(MouseButton::Right, false);
                mouse(&mut view, &assets, MouseButton::Right, false);
                mouse(&mut view, &assets, MouseButton::Left, true);
                held(&mut view, &assets, false);
                let before = (view.operations.selected, view.operations.scroll);
                if track {
                    assert!(before.1 > 0);
                } else {
                    assert_eq!(before.0, Some(0));
                }
                assert!(view.operations.captured());
                view.track_panel_right_button(MouseButton::Right, true);
                mouse(&mut view, &assets, MouseButton::Right, true);
                pointer(&mut view, next);
                held(&mut view, &assets, false);
                assert_eq!((view.operations.selected, view.operations.scroll), before);
                assert!(view.operations.captured());
                view.track_panel_right_button(MouseButton::Right, false);
                mouse(&mut view, &assets, MouseButton::Right, false);
                mouse(&mut view, &assets, MouseButton::Left, false);
                held(&mut view, &assets, false);
                assert_eq!((view.operations.selected, view.operations.scroll), before);
                mouse(&mut view, &assets, MouseButton::Left, true);
                held(&mut view, &assets, false);
                assert_ne!((view.operations.selected, view.operations.scroll), before);
                mouse(&mut view, &assets, MouseButton::Left, false);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn player_pause_suspends_held_management_service_without_replaying_clicks() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.player_panels = [true; 2];
            view.live_status = Some(status);
            let top = assets.layout.list_top as i32;
            pointer(&mut view, [20, top + 5]);
            view.live_status.as_mut().unwrap().interface_input_enabled = false;
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets, false);
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(view.operations.selected, None);
            assert!(!view.operations.captured());
            view.live_status.as_mut().unwrap().interface_input_enabled = true;
            mouse(&mut view, &assets, MouseButton::Left, true);
            view.live_status.as_mut().unwrap().interface_input_enabled = false;
            held(&mut view, &assets, false);
            assert_eq!(view.operations.selected, None);
            assert!(view.operations.captured());
            view.live_status.as_mut().unwrap().interface_input_enabled = true;
            held(&mut view, &assets, false);
            assert_eq!(view.operations.selected, Some(0));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn blank_and_continuation_list_presses_can_drag_to_enabled_candidates_beside_prompts() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for wrapped in [false, true] {
                let (assets, mut view) = fixture();
                let (assets, mut operations) = if wrapped {
                    crate::business_view::wrapped_candidate_input_fixture()
                } else {
                    (assets, std::mem::take(&mut view.operations))
                };
                operations.mode = 3;
                if !wrapped {
                    operations
                        .inspection
                        .as_mut()
                        .unwrap()
                        .conversions
                        .truncate(1);
                }
                view.operations = operations;
                let mut status = crate::live_host::Status::routing_test_fixture();
                status.player_panels = [true; 2];
                status.tutorial_session = true;
                status.tutorial_enabled_controls = vec![40];
                view.live_status = Some(status);
                view.prompts.submit(crate::prompt::Request {
                    script: None,
                    dialog: None,
                    title: 0,
                    body: 0,
                    dismissal_id: 0,
                    card: None,
                });
                assert!(view.prompts.blocks_controls());
                let top = assets.layout.list_top as i32;
                pointer(&mut view, [20, top + if wrapped { 15 } else { 25 }]);
                mouse(&mut view, &assets, MouseButton::Left, true);
                held(&mut view, &assets, false);
                assert_eq!(view.operations.selected, None);
                assert!(view.operations.captured());
                pointer(&mut view, [20, top + 5]);
                held(&mut view, &assets, false);
                assert_eq!(view.operations.selected, Some(0));
                mouse(&mut view, &assets, MouseButton::Left, false);
                assert!(!view.operations.captured());
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn opening_body_keeps_pause_and_right_override_gates_until_activation() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.player_panels = [true; 2];
            view.live_status = Some(status);
            pointer(&mut view, [20, assets.layout.list_top as i32 + 5]);
            assert!(mouse(&mut view, &assets, MouseButton::Left, true));
            assert!(view.operations.captured());
            view.track_panel_right_button(MouseButton::Right, true);
            view.details_visible = false;
            for _ in 0..9 {
                view.details_transition.advance(false);
            }
            view.details_visible = true;
            held(&mut view, &assets, false);
            assert!(
                view.operations.captured(),
                "right override retains the armed child"
            );
            assert_eq!(view.operations.selected, None);
            view.track_panel_right_button(MouseButton::Right, false);
            held(&mut view, &assets, false);
            assert!(
                !view.operations.captured(),
                "inactive body retires the old gesture"
            );
            view.live_status.as_mut().unwrap().interface_input_enabled = false;
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets, false);
            assert!(!view.operations.captured());
            assert_eq!(view.operations.selected, None);
            view.live_status.as_mut().unwrap().interface_input_enabled = true;
            for _ in 0..8 {
                view.details_transition.advance(true);
                assert!(!mouse(&mut view, &assets, MouseButton::Left, true));
                held(&mut view, &assets, false);
                mouse(&mut view, &assets, MouseButton::Left, false);
                assert!(!view.operations.captured());
                assert_eq!(view.operations.selected, None);
            }
            view.details_transition.advance(true);
            assert!(mouse(&mut view, &assets, MouseButton::Left, true));
            held(&mut view, &assets, false);
            assert_eq!(view.operations.selected, Some(0));
            mouse(&mut view, &assets, MouseButton::Left, false);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn candidate_quick_tap_publishes_once_and_serviced_drag_does_not_reselect_on_release() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.player_panels[0] = true;
            status.tutorial_enabled_controls = vec![40];
            view.live_status = Some(status);
            let (sender, events) = mpsc::channel();
            view._fresh_session = Some(sender);
            let row = |index| [20, assets.layout.list_top as i32 + 5 + index * 10];
            let selected_event = |events: &mpsc::Receiver<FreshRequest>| {
                assert!(matches!(
                    events.try_recv().unwrap(),
                    FreshRequest::TutorialProducer {
                        control: 40,
                        event: 7
                    }
                ));
                assert!(
                    events.try_recv().is_err(),
                    "one tutorial event per selection"
                );
            };
            pointer(&mut view, row(0));
            mouse(&mut view, &assets, MouseButton::Left, true);
            assert_eq!(view.operations.selected, None);
            assert!(events.try_recv().is_err());
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(view.operations.selected, Some(0));
            selected_event(&events);
            held(&mut view, &assets, false);
            assert!(
                events.try_recv().is_err(),
                "completed tap cannot publish again"
            );

            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets, false);
            selected_event(&events);
            pointer(&mut view, row(1));
            held(&mut view, &assets, false);
            assert_eq!(view.operations.selected, Some(1));
            selected_event(&events);
            pointer(&mut view, row(0));
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "release keeps the last serviced row"
            );
            assert!(
                events.try_recv().is_err(),
                "serviced drag has no release fallback"
            );

            mouse(&mut view, &assets, MouseButton::Left, true);
            view.operations.cancel_press();
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(view.operations.selected, Some(1));
            assert!(
                events.try_recv().is_err(),
                "cancellation retires a pending tap"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            pointer(&mut view, [300, 400]);
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(view.operations.selected, Some(1));
            assert!(
                events.try_recv().is_err(),
                "release outside the row is not a quick tap"
            );

            pointer(&mut view, row(0));
            mouse(&mut view, &assets, MouseButton::Left, true);
            view.track_panel_right_button(MouseButton::Right, true);
            held(&mut view, &assets, false);
            assert!(
                events.try_recv().is_err(),
                "right override suppresses dispatch"
            );
            view.track_panel_right_button(MouseButton::Right, false);
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert_eq!(view.operations.selected, Some(0));
            selected_event(&events);
            mouse(&mut view, &assets, MouseButton::Left, false);
            assert!(events.try_recv().is_err(), "release cannot publish twice");
        })
        .unwrap()
        .join()
        .unwrap();
}

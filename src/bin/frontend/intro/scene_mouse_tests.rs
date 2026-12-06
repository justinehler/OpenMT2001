//! CPU events through the world mouse dispatcher used by Intro::inspection_mouse.
//! Geometry, text and UI state are invented; no original assets or window.
use super::*;
use crate::selection::Hit;
use winit::event::MouseButton;

fn fixture() -> (Inspection, crate::selection::Assets) {
    let mut scene = Scene::routing_test_fixture();
    scene.world_size = [1280., 960.];
    scene
        .inspection_buildings
        .push(openmt2001::render_scene::InspectionBuilding {
            category: 0,
            category_position: 0,
            runtime_slot: Some(7),
            saved_slot: None,
            lot: [0; 4],
            height: 8,
            kind: 0,
            quality: 0,
            saved_business: Some(openmt2001::render_scene::SavedBusinessInspection {
                slot: 3,
                record: [0; 544],
                owner_character: None,
                business_type: 0,
                name_text_id: 0,
                account: openmt2001::economy::BusinessAccount {
                    cost_balance: 0.,
                    balance: 0.,
                },
            }),
            initialized_business: None,
            initialized_apartment: None,
            saved_owner_character: None,
            camera_entrance: None,
            bounds: std::array::from_fn(|i| {
                [
                    if i & 1 == 0 { -6. } else { 6. },
                    if i & 2 == 0 { 0. } else { 12. },
                    if i & 4 == 0 { -6. } else { 6. },
                ]
            }),
            center: [0., 6., 0.],
            radius: 12.,
            translation: [0.; 3],
        });
    let mut view = camera_live::host_primary_containing_tests::inspection_products(
        scene,
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    );
    view.camera = CameraSample {
        eye: [0., 5., -100.],
        target: [0., 5., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    view.world_pointer = Some([0, 0]);
    view.selected = Some(Hit {
        category: 0,
        building: Some(0),
    });
    view.hovered = view.selected;
    view.operations.building = Some(0);
    let blocks = vec![openmt2001::board::Block {
        id: 0,
        name: "Alpha Street".into(),
        text_id: 0,
        kind: 0,
        center: [0.; 2],
        size: [80.; 2],
        pavement_color: 0,
        flags: 0,
        street_sides: 0,
    }];
    (
        view,
        crate::selection::Assets::descriptor_test_assets(blocks, [0; 116]),
    )
}

fn click(view: &mut Inspection, assets: &crate::selection::Assets, shift: bool) {
    let mut physical = camera_live::PhysicalInput::default();
    physical.key(
        winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ShiftLeft),
        shift,
    );
    for pressed in [true, false] {
        mouse(view, assets, &physical, None, MouseButton::Left, pressed);
    }
}

fn miss_retains_target(view: &mut Inspection, assets: &crate::selection::Assets, shift: bool) {
    let selected = view.selected;
    let camera = view.camera;
    let controls = view.controls;
    let raw = view
        .camera_producer
        .as_ref()
        .map(camera_producer::Producer::capture);
    let hovered = view.hovered;
    let report = view.operations.building;
    let details = view.details_visible;
    click(view, assets, shift);
    assert_eq!(view.selected, selected);
    assert_eq!(view.operations.building, report);
    assert_eq!(view.details_visible, details);
    assert_eq!(view.camera.eye, camera.eye);
    assert_eq!(view.camera.target, camera.target);
    assert_eq!(view.controls.center, controls.center);
    assert_eq!(view.controls.height, controls.height);
    assert_eq!(
        view.camera_producer
            .as_ref()
            .map(camera_producer::Producer::capture),
        raw
    );
    assert!(
        view.camera_turns.is_empty(),
        "miss must not enqueue a camera/UI target change"
    );
    assert!(view.save_dialog.message.is_none());
    assert_eq!(view.hovered, hovered, "presentation owns transient hover");
}

#[test]
fn city_miss_keeps_property_building_or_no_selection() {
    let (mut view, assets) = fixture();
    for selected in [
        view.selected,
        Some(Hit {
            category: 0,
            building: None,
        }),
        None,
    ] {
        view.selected = selected;
        miss_retains_target(&mut view, &assets, false);
    }
}

#[test]
fn live_city_miss_does_not_queue_deselect_or_touch_raw_camera() {
    let (mut view, assets) = fixture();
    let epoch = crate::intro::citizen::tests::epoch();
    let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
    let initial =
        camera_producer::Initial::prepare(None, None, camera_producer::Controls::read(&view))
            .unwrap();
    let mut parked = Some(camera_producer::new_process_owner().unwrap());
    view.camera_producer =
        Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
    // There is deliberately no worker: an erroneous queued miss reports an error.
    miss_retains_target(&mut view, &assets, false);
}

#[test]
fn strategic_miss_keeps_committed_property_and_report() {
    let (mut view, assets) = fixture();
    view.strategic = true;
    view.selected.as_mut().unwrap().building = None;
    miss_retains_target(&mut view, &assets, false);
}

#[test]
fn tutorial_misses_and_rejected_hits_keep_selection_in_both_views() {
    for strategic in [false, true] {
        let (mut view, assets) = fixture();
        view.strategic = strategic;
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.tutorial_interaction.enable_block_picking(Some(9));
        view.live_status = Some(status);
        miss_retains_target(&mut view, &assets, false);
        view.world_pointer = Some([640, 480]);
        miss_retains_target(&mut view, &assets, false);
        // Strategic building-only mode still admits the parent property;
        // use actual empty ground when exercising its miss.
        view.world_pointer = Some([0, 0]);
        view.live_status
            .as_mut()
            .unwrap()
            .tutorial_interaction
            .enable_building_picking(Some(99));
        miss_retains_target(&mut view, &assets, false);
        view.live_status
            .as_mut()
            .unwrap()
            .tutorial_interaction
            .disable_all_picking();
        view.live_status
            .as_mut()
            .unwrap()
            .tutorial_controls
            .picking_disabled = true;
        miss_retains_target(&mut view, &assets, false);
    }
}

#[test]
fn resident_pool_miss_keeps_property_selection() {
    let (mut view, assets) = fixture();
    miss_retains_target(&mut view, &assets, true);
}

#[test]
fn successful_city_and_strategic_clicks_still_replace_the_target() {
    for strategic in [false, true] {
        let (mut view, assets) = fixture();
        view.strategic = strategic;
        view.selected = None;
        view.world_pointer = Some([640, 480]);
        click(&mut view, &assets, false);
        assert_eq!(
            view.selected,
            Some(Hit {
                category: 0,
                building: (!strategic).then_some(0)
            })
        );
    }
}

#[test]
fn miss_presentation_clears_hover_and_caption_without_committing_null() {
    let (mut view, assets) = fixture();
    view.camera_focus.show_world(
        Some((view.selected.unwrap().into(), b"Invented caption".to_vec())),
        true,
    );
    assert!(view.camera_focus.world_caption().is_some());
    miss_retains_target(&mut view, &assets, false);
    // Same independent presentation producers used by draw/inspection.rs.
    let policy = view.pick_policy();
    view.hovered = policy.hover_mode().update_hover(view.hovered, || {
        assets.pick_with_policy(
            view.camera,
            &view.scene,
            view.scene_pointer().unwrap(),
            view.selected,
            policy,
            view.strategic,
        )
    });
    view.camera_focus
        .update_world(0, false, || Ok(view.hovered.map(Into::into)), |_| Ok(None))
        .unwrap();
    assert_eq!(view.hovered, None);
    assert_eq!(view.camera_focus.world_caption(), None);
    assert_eq!(
        view.selected,
        Some(Hit {
            category: 0,
            building: Some(0)
        })
    );
}

#[test]
fn adjustment_city_clicks_and_hover_admit_only_uncovered_world() {
    for apartment in [false, true] {
        let (mut view, assets) = fixture();
        view.adjustment = Some(crate::business_adjustment::State::input_test_fixture(
            apartment, false,
        ));
        view.selected = None;
        view.operations.building = None;
        view.pointer = Some([100, 100]);
        view.world_pointer = Some([640, 480]);
        assert_eq!(view.scene_pointer(), None);
        click(&mut view, &assets, false);
        assert_eq!(view.selected, None);
        assert!(view.adjustment.is_some());
        view.pointer = Some([640, 480]);
        // The same admitted pointer supplies draw/inspection's hover query.
        let point = view.scene_pointer().unwrap();
        assert!(
            assets
                .pick_with_policy(
                    view.camera,
                    &view.scene,
                    point,
                    view.selected,
                    view.pick_policy(),
                    false
                )
                .is_some()
        );
        click(&mut view, &assets, false);
        assert_eq!(
            view.selected,
            Some(Hit {
                category: 0,
                building: Some(0)
            })
        );
        assert!(view.adjustment.is_none());
    }
}

#[test]
fn adjustment_outside_miss_keeps_panel_and_pending_edits_survive_selection() {
    use crate::business_edit::Action;
    for apartment in [false, true] {
        let (mut view, assets) = fixture();
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        let mut panel = crate::business_adjustment::State::input_test_fixture(apartment, true);
        let edit = if apartment {
            Action::Rent { increase: true }
        } else {
            Action::Price {
                slot: 0,
                increase: true,
            }
        };
        panel.edit_request = Some(edit);
        view.adjustment = Some(panel);
        view.pointer = Some([640, 480]);
        view.world_pointer = Some([0, 0]);
        click(&mut view, &assets, false);
        assert!(view.adjustment.is_some());
        assert!(view.retiring_adjustments.is_empty());
        view.selected = None;
        view.world_pointer = Some([640, 480]);
        click(&mut view, &assets, false);
        assert!(view.adjustment.is_none());
        assert_eq!(view.retiring_adjustments.len(), 1);
        view.poll_retiring_adjustments();
        let FreshRequest::EditBusiness { action, reply, .. } = requests.try_recv().unwrap() else {
            panic!("expected pending edit")
        };
        assert_eq!(action, edit);
        view.poll_retiring_adjustments();
        assert!(
            requests.try_recv().is_err(),
            "Apply waits for the queued arrow reply"
        );
        let mut record = [0; 544];
        if apartment {
            record[..4].copy_from_slice(&1u32.to_le_bytes());
        }
        reply.send(Ok(record)).unwrap();
        view.poll_retiring_adjustments();
        let FreshRequest::EditBusiness { action, reply, .. } = requests.try_recv().unwrap() else {
            panic!("expected hide submission")
        };
        assert_eq!(action, Action::Apply);
        reply.send(Ok(record)).unwrap();
        view.poll_retiring_adjustments();
        assert!(view.retiring_adjustments.is_empty());
        assert!(
            requests.try_recv().is_err(),
            "hiding does not synthesize an OK event"
        );
    }
}

#[test]
fn unlinked_city_building_click_keeps_selection_but_pavement_still_selects() {
    for live in [false, true] {
        let (mut view, assets) = fixture();
        view.scene.inspection_buildings[0].saved_business = None;
        view.selected = None;
        view.adjustment = Some(crate::business_adjustment::State::input_test_fixture(
            false, false,
        ));
        view.pointer = Some([640, 480]);
        view.world_pointer = Some([640, 480]);
        let epoch = crate::intro::citizen::tests::epoch();
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        if live {
            let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
            let initial = camera_producer::Initial::prepare(
                None,
                None,
                camera_producer::Controls::read(&view),
            )
            .unwrap();
            let mut parked = Some(camera_producer::new_process_owner().unwrap());
            view.camera_producer =
                Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
            view.camera_epoch = Some(epoch);
        }
        let camera = view.camera;
        let raw = view
            .camera_producer
            .as_ref()
            .map(camera_producer::Producer::capture);
        click(&mut view, &assets, false);
        if live {
            let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap() else {
                panic!("expected world turn")
            };
            let (payload, completed) = camera_producer::tests::selection_payload(
                turn,
                camera_producer::Resolved::UnlinkedBlock(0),
            );
            reply.send(Ok(payload)).unwrap();
            view.service_camera_turns(&assets, None);
            assert_eq!(completed.try_recv().unwrap(), Ok(vec![]));
        }
        assert_eq!(view.selected, None);
        assert!(view.adjustment.is_some());
        assert_eq!(view.camera.eye, camera.eye);
        assert_eq!(view.camera.target, camera.target);
        assert_eq!(
            view.camera_producer
                .as_ref()
                .map(camera_producer::Producer::capture),
            raw
        );
        assert!(view.camera_turns.is_empty());
        assert!(view.save_dialog.message.is_none());
        // Removing only the related descriptor leaves the same property's pavement.
        view.scene.inspection_buildings.clear();
        view.double_click.clear();
        click(&mut view, &assets, false);
        if live {
            let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap() else {
                panic!("expected pavement turn")
            };
            let (payload, completed) =
                camera_producer::tests::selection_payload(turn, camera_producer::Resolved::Local);
            reply.send(Ok(payload)).unwrap();
            view.service_camera_turns(&assets, None);
            assert_eq!(completed.try_recv().unwrap(), Ok(vec![]));
        }
        assert_eq!(
            view.selected,
            Some(Hit {
                category: 0,
                building: None
            })
        );
        assert!(view.adjustment.is_none());
    }
}

fn resident_input_view() -> (Box<Inspection>, mpsc::Receiver<FreshRequest>) {
    use camera_producer::{Controls, Initial, Producer, new_process_owner};
    let mut view = Box::new(fixture().0);
    let epoch = citizen::tests::epoch();
    let fresh = Controls::read(&view);
    let initial = Initial::prepare(None, None, fresh).unwrap();
    let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
    let mut parked = Some(new_process_owner().unwrap());
    view.camera_producer = Some(Producer::attach(&mut parked, publisher, &initial).unwrap());
    view.camera_epoch = Some(epoch);
    view.scene.world_size = [1280., 960.];
    view.camera = CameraSample {
        eye: [0., 2., -20.],
        target: [0., 2., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    view.people = Some(crate::people_scene::Layer::descriptor_input_fixture(29, 2));
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    (view, requests)
}

fn resident_click(view: &mut Inspection, ctrl: bool) {
    let mut physical = camera_live::PhysicalInput::default();
    physical.key(
        winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ShiftLeft),
        true,
    );
    physical.key(
        winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ControlLeft),
        ctrl,
    );
    view.pointer = None;
    view.world_pointer = Some([640, 480]);
    for down in [true, false] {
        mouse(
            view,
            &crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]),
            &physical,
            None,
            MouseButton::Left,
            down,
        );
    }
    assert!(
        view.save_dialog.message.is_none(),
        "{:?}",
        view.save_dialog.message
    );
}

fn reply_resident(
    view: &mut Inspection,
    requests: &mpsc::Receiver<FreshRequest>,
    snapshot: citizen::Snapshot,
) {
    let (query, reply) = loop {
        match requests.try_recv().expect("selection click reaches worker") {
            // A prior accepted resident installs its report subscription before
            // the next selection query, just as in the live worker inbox.
            FreshRequest::WatchResidentReport(_) => (),
            FreshRequest::Citizen { query, reply } => break (query, reply),
            _ => panic!("expected resident query"),
        }
    };
    assert_eq!(query.id, snapshot.query.id);
    assert_eq!(query.kind, snapshot.query.kind);
    reply
        .send(Ok(Some(snapshot)))
        .unwrap_or_else(|_| panic!("reply closed"));
    view.poll_citizen().unwrap();
}

#[test]
fn resident_selection_click_retains_collapsed_and_expanded_main_panel() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for expanded in [false, true] {
                let (mut view, requests) = resident_input_view();
                view.details_visible = expanded;
                let before = view.camera_producer.as_ref().unwrap().capture();
                let (_pool, snapshot) = citizen::snapshot_fixture();
                resident_click(&mut view, false);
                reply_resident(&mut view, &requests, snapshot);
                assert!(view.citizen.active.is_some());
                assert!(view.selected.is_none());
                assert_eq!(view.details_visible, expanded);
                assert_ne!(view.camera_producer.as_ref().unwrap().capture(), before);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn repeated_resident_selection_click_preserves_camera_report_and_follow_mode() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (mut view, requests) = resident_input_view();
            let (pool, snapshot) = citizen::snapshot_fixture();
            let binding = snapshot.binding.clone();
            resident_click(&mut view, false);
            reply_resident(&mut view, &requests, snapshot);
            let before = view.camera_producer.as_ref().unwrap().capture();
            let report = view
                .citizen
                .active
                .as_ref()
                .unwrap()
                .snapshot
                .report
                .clone();
            view.citizen.scroll = 3;
            view.reframe_pending = false;
            for ctrl in [false, true] {
                let (_other_pool, mut same) = citizen::snapshot_fixture();
                same.binding = binding.clone();
                // A repeated selection must not rebuild even a changed report.
                same.report.cash = Some(901.);
                resident_click(&mut view, ctrl);
                reply_resident(&mut view, &requests, same);
                assert_eq!(view.camera_producer.as_ref().unwrap().capture(), before);
                assert_eq!(view.citizen.scroll, 3);
                assert!(!view.citizen.active.as_ref().unwrap().first_person);
                assert_eq!(
                    view.citizen.active.as_ref().unwrap().snapshot.report,
                    report
                );
                assert!(!view.reframe_pending);
            }
            let (_other_pool, mut replacement) = citizen::snapshot_fixture();
            replacement.source = view
                .citizen
                .active
                .as_ref()
                .unwrap()
                .snapshot
                .source
                .clone();
            replacement.binding = pool.bind(1).unwrap();
            resident_click(&mut view, true);
            reply_resident(&mut view, &requests, replacement);
            assert!(view.citizen.active.as_ref().unwrap().first_person);
            assert_eq!(view.citizen.scroll, 0);
            assert!(view.reframe_pending);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn resident_click_closes_adjustment_only_after_accepted_changed_selection() {
    use crate::business_edit::Action;
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            for apartment in [false, true] {
                let (mut view, requests) = resident_input_view();
                let edit = if apartment {
                    Action::Rent { increase: true }
                } else {
                    Action::Price {
                        slot: 0,
                        increase: true,
                    }
                };
                let mut panel =
                    crate::business_adjustment::State::input_test_fixture(apartment, true);
                panel.edit_request = Some(edit);
                view.adjustment = Some(panel);
                resident_click(&mut view, false);
                assert!(
                    view.adjustment.is_some(),
                    "keep editor until selection admission"
                );
                let (_pool, snapshot) = citizen::snapshot_fixture();
                reply_resident(&mut view, &requests, snapshot);
                assert!(view.citizen.active.is_some());
                assert!(view.adjustment.is_none());
                assert_eq!(view.retiring_adjustments.len(), 1);
                assert!(matches!(
                    requests.try_recv(),
                    Ok(FreshRequest::WatchResidentReport(_))
                ));
                view.poll_retiring_adjustments();
                let FreshRequest::EditBusiness { action, reply, .. } = requests.try_recv().unwrap()
                else {
                    panic!("expected retained edit");
                };
                assert_eq!(action, edit);
                let mut record = [0; 544];
                if apartment {
                    record[..4].copy_from_slice(&1u32.to_le_bytes());
                }
                reply.send(Ok(record)).unwrap();
                view.poll_retiring_adjustments();
                let FreshRequest::EditBusiness { action, reply, .. } = requests.try_recv().unwrap()
                else {
                    panic!("expected close submission");
                };
                assert_eq!(action, Action::Apply);
                reply.send(Ok(record)).unwrap();
                view.poll_retiring_adjustments();
                assert!(view.retiring_adjustments.is_empty());
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn unlinked_actor_selection_and_action_keep_active_resident_until_valid_admission() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (mut view, requests) = resident_input_view();
            let (_pool, snapshot) = citizen::snapshot_fixture();
            resident_click(&mut view, false);
            reply_resident(&mut view, &requests, snapshot);
            assert!(matches!(
                requests.try_recv(),
                Ok(FreshRequest::WatchResidentReport(_))
            ));
            let (_, assets) = fixture();
            view.scene.inspection_buildings[0].saved_business = None;
            view.camera = CameraSample {
                eye: [0., 5., -100.],
                target: [0., 5., 0.],
                up: [0., 1., 0.],
                vertical_fov: 45.,
            };
            view.pointer = Some([640, 480]);
            view.world_pointer = Some([640, 480]);
            view.cursor = Some([640., 480.]);
            view.citizen.scroll = 3;
            view.details_visible = false;
            let raw = view.camera_producer.as_ref().unwrap().capture();
            let mut turns = 0;
            for _ in 0..2 {
                click(&mut view, &assets, false);
                assert!(
                    view.citizen.active.is_some(),
                    "queueing must preserve the resident"
                );
                while let Ok(request) = requests.try_recv() {
                    let FreshRequest::CameraTurn { turn, reply } = request else {
                        panic!("expected actor turn");
                    };
                    turns += 1;
                    let (payload, completed) = camera_producer::tests::selection_payload(
                        turn,
                        camera_producer::Resolved::UnlinkedBlock(0),
                    );
                    reply.send(Ok(payload)).unwrap();
                    view.service_camera_turns(&assets, None);
                    assert_eq!(completed.try_recv().unwrap(), Ok(vec![]));
                    assert!(view.citizen.active.is_some());
                    assert_eq!(view.citizen.scroll, 3);
                    assert!(!view.details_visible);
                    assert_eq!(view.camera_producer.as_ref().unwrap().capture(), raw);
                }
            }
            assert_eq!(
                turns, 3,
                "selection plus double-click action must both reject"
            );
            view.scene.inspection_buildings.clear();
            view.double_click.clear();
            click(&mut view, &assets, false);
            let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap() else {
                panic!("expected property turn");
            };
            let (payload, completed) =
                camera_producer::tests::selection_payload(turn, camera_producer::Resolved::Local);
            reply.send(Ok(payload)).unwrap();
            view.service_camera_turns(&assets, None);
            assert_eq!(completed.try_recv().unwrap(), Ok(vec![]));
            assert!(view.citizen.active.is_none());
            assert!(view.selected.is_some());
            assert!(
                view.save_dialog.message.is_none(),
                "{:?}",
                view.save_dialog.message
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn business_world_click_keeps_retained_selector_through_permission_reply() {
    use openmt2001::business_permissions::{Inputs, evaluate};
    for (mode, class, owner) in [(4, 0u32, 200), (3, 2, 100)] {
        for reserved in [0, 1] {
            let (mut view, assets) = fixture();
            let (_, mut old) = crate::business_view::candidate_input_fixture();
            let mut next = old.inspection.take().unwrap();
            next.building = 7;
            next.owned = owner == 100;
            next.permissions = evaluate(&Inputs {
                building_present: true,
                business_class: Some(class),
                business_kind: 9,
                business_owner: owner,
                category_owner: 200,
                current_player: 100,
                category_reserved: reserved,
                pending: [0; 3],
            });
            assert!(!next.permissions.modes[mode]);
            old.building = Some(99);
            old.mode = mode;
            old.info = 1;
            old.detail = 2;
            view.operations = old;
            view.selected = None;
            view.scene.inspection_buildings[0]
                .saved_business
                .as_mut()
                .unwrap()
                .record[..4]
                .copy_from_slice(&class.to_le_bytes());
            view.world_pointer = Some([640, 480]);
            click(&mut view, &assets, false);
            view.sync_business_report_selection();
            let (reply, result) = mpsc::channel();
            view.operations.pending = Some(result);
            reply.send(Ok(next)).unwrap();
            view.operations.poll();
            assert_eq!(view.operations.building, Some(7));
            assert_eq!(view.operations.mode, if reserved == 1 { 0 } else { mode });
            assert_eq!(view.operations.info, 1);
            assert_eq!(view.operations.detail, 2);
            let data = view.operations.inspection.as_ref().unwrap();
            assert!(!data.permissions.convert && !data.permissions.demolish);
        }
    }
}

// ---- Player pause (#1509): 0x4ba580 freezes the widget traversal, not the world pick.

fn paused_fixture() -> (
    Inspection,
    crate::selection::Assets,
    crate::time_panel::Assets,
) {
    let (mut view, assets) = fixture();
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.interface_input_enabled = false;
    view.live_status = Some(status);
    view.selected = None;
    view.hovered = None;
    view.operations.building = None;
    view.world_pointer = Some([640, 480]);
    (
        view,
        assets,
        crate::time_panel::Assets::routing_test_fixture(),
    )
}

fn paused_click(
    view: &mut Inspection,
    assets: &crate::selection::Assets,
    time: &crate::time_panel::Assets,
) {
    let physical = camera_live::PhysicalInput::default();
    for pressed in [true, false] {
        view.paused_mouse(assets, &physical, time, None, MouseButton::Left, pressed);
    }
}

fn attach_camera(view: &mut Inspection) -> mpsc::Receiver<FreshRequest> {
    let epoch = crate::intro::citizen::tests::epoch();
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
    let initial =
        camera_producer::Initial::prepare(None, None, camera_producer::Controls::read(view))
            .unwrap();
    let mut parked = Some(camera_producer::new_process_owner().unwrap());
    view.camera_producer =
        Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
    view.camera_epoch = Some(epoch);
    requests
}

/// The status fixture carries tutorial pick state, so the turn may travel as
/// a picked turn; both are the selection's camera/UI suffix.
fn camera_request(
    requests: &mpsc::Receiver<FreshRequest>,
) -> Option<(
    camera_producer::Turn,
    mpsc::Sender<Result<camera_producer::Payload, String>>,
)> {
    match requests.try_recv().ok()? {
        FreshRequest::CameraTurn { turn, reply }
        | FreshRequest::PickedCameraTurn { turn, reply, .. } => Some((turn, reply)),
        _ => None,
    }
}

#[test]
fn paused_click_on_a_block_selects_it_and_produces_the_camera_event() {
    let (mut view, assets, time) = paused_fixture();
    // Pavement only: the click picks the block, not a building in it.
    view.scene.inspection_buildings.clear();
    let requests = attach_camera(&mut view);
    assert!(!view.interface_input_enabled());
    paused_click(&mut view, &assets, &time);
    let (turn, reply) =
        camera_request(&requests).expect("a paused block click queues its camera turn");
    let (payload, completed) =
        camera_producer::tests::selection_payload(turn, camera_producer::Resolved::Local);
    reply.send(Ok(payload)).unwrap();
    view.service_camera_turns(&assets, None);
    assert_eq!(completed.try_recv().unwrap(), Ok(vec![]));
    assert_eq!(
        view.selected,
        Some(Hit {
            category: 0,
            building: None
        })
    );
    assert!(view.camera_turns.is_empty());
    assert!(view.save_dialog.message.is_none());
    assert!(!view.interface_input_enabled(), "the clock stays stopped");
    assert_eq!(
        view.mouse_buttons, [false; 2],
        "no drag survives a paused click"
    );
}

#[test]
fn paused_click_on_a_block_selects_without_a_camera_producer_too() {
    for strategic in [false, true] {
        let (mut view, assets, time) = paused_fixture();
        view.strategic = strategic;
        paused_click(&mut view, &assets, &time);
        assert_eq!(
            view.selected,
            Some(Hit {
                category: 0,
                building: (!strategic).then_some(0)
            })
        );
    }
}

#[test]
fn paused_second_click_selects_another_block() {
    let (mut view, assets, time) = paused_fixture();
    view.scene.inspection_buildings.clear();
    let mut blocks = assets.blocks.clone();
    blocks.push(openmt2001::board::Block {
        id: 1,
        name: "Beta Street".into(),
        center: [300., 0.],
        ..blocks[0].clone()
    });
    let assets = crate::selection::Assets::descriptor_test_assets(blocks, [0; 116]);
    paused_click(&mut view, &assets, &time);
    assert_eq!(view.selected.map(|hit| hit.category), Some(0));
    view.camera = CameraSample {
        eye: [300., 5., -100.],
        target: [300., 5., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    view.double_click.clear();
    paused_click(&mut view, &assets, &time);
    assert_eq!(view.selected.map(|hit| hit.category), Some(1));
}

#[test]
fn paused_double_click_selects_but_does_not_run_the_pick_action() {
    let (mut view, assets, time) = paused_fixture();
    let started = Instant::now();
    view.started = started;
    view.cursor = Some([640., 480.]);
    paused_click(&mut view, &assets, &time);
    paused_click(&mut view, &assets, &time);
    assert!(view.selected.is_some());
    assert!(
        view.adjustment.is_none(),
        "0x4ba580 gates the picked-object action while paused"
    );
}

#[test]
fn paused_clicks_on_panels_icons_tabs_speed_and_minimap_stay_inert() {
    let (mut view, assets, time) = paused_fixture();
    let requests = attach_camera(&mut view);
    view.scene.inspection_buildings.clear();
    view.live_status.as_mut().unwrap().time_display.visible = true;
    view.live_status.as_mut().unwrap().player_panels[0] = true;
    view.navigator_bounds = [20., 20., 100., 100.];
    view.detail_bounds = [200., 20., 240., 60.];
    view.toolbar_regions = [Some([300., 20., 340., 60.]), None, None];
    let cases = [
        ("speed button", [1210, 910]),
        ("clock panel", [1100, 900]),
        ("minimap", [100, 100]),
        ("block panel tab", [440, 80]),
        ("side icon", [640, 80]),
    ];
    for (name, point) in cases {
        view.pointer = Some(point);
        paused_click(&mut view, &assets, &time);
        assert_eq!(
            view.selected, None,
            "{name} must not select the block behind it"
        );
        assert!(requests.try_recv().is_err(), "{name} queued a request");
    }
    // The same press on bare ground still selects: the gate is the occupancy.
    view.pointer = Some([640, 480]);
    paused_click(&mut view, &assets, &time);
    assert!(camera_request(&requests).is_some());
}

#[test]
fn paused_click_is_refused_when_input_is_suppressed_not_player_paused() {
    let (mut view, assets, time) = paused_fixture();
    view.live_status.as_mut().unwrap().input_suppressed = true;
    paused_click(&mut view, &assets, &time);
    assert_eq!(view.selected, None, "0x8b0700 cuts the whole branch");
    view.live_status.as_mut().unwrap().input_suppressed = false;
    paused_click(&mut view, &assets, &time);
    assert!(view.selected.is_some());
}

#[test]
fn paused_click_with_all_tutorial_controls_disabled_selects_nothing() {
    let (mut view, assets, time) = paused_fixture();
    view.live_status
        .as_mut()
        .unwrap()
        .tutorial_controls
        .all_disabled = true;
    paused_click(&mut view, &assets, &time);
    assert_eq!(view.selected, None);
}

#[test]
fn paused_shift_click_on_a_resident_selects_it() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (mut view, requests) = resident_input_view();
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.interface_input_enabled = false;
            view.live_status = Some(status);
            let (_pool, snapshot) = citizen::snapshot_fixture();
            let mut physical = camera_live::PhysicalInput::default();
            physical.key(
                winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ShiftLeft),
                true,
            );
            view.pointer = None;
            view.world_pointer = Some([640, 480]);
            let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
            let time = crate::time_panel::Assets::routing_test_fixture();
            for down in [true, false] {
                view.paused_mouse(&assets, &physical, &time, None, MouseButton::Left, down);
            }
            reply_resident(&mut view, &requests, snapshot);
            assert!(view.citizen.active.is_some());
            assert!(!view.interface_input_enabled(), "the clock stays stopped");
        })
        .unwrap()
        .join()
        .unwrap();
}

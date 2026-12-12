use super::*;
use openmt2001::camera::bank::RECORD_BYTES;

pub(super) fn row(seed: u8, kind: u32, eye: [f32; 3], target: [f32; 3]) -> RawRecord {
    let mut raw = std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(seed));
    raw[..4].copy_from_slice(&kind.to_le_bytes());
    for (at, values) in [(0x4c, eye), (0x58, target), (0x64, [0., 1., 0.])] {
        for (axis, value) in values.into_iter().enumerate() {
            raw[at + axis * 4..at + axis * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    raw
}
pub(super) fn pair() -> Capture {
    Capture::from_records([
        row(
            11,
            4,
            openmt2001::gameplay_values::camera::STRATEGIC_VIEW_EYE,
            [-300., 5., -30.],
        ),
        row(79, 12, [100., 120., 0.], [20., 5., 0.]),
    ])
}
fn core(capture: Capture) -> Core {
    Core::new(camera_live::owner::Owner::new(
        Bank::from_capture(capture),
        0x5a,
    ))
}
pub(super) fn fresh() -> Controls {
    let (camera, controls) = super::super::fresh_city_camera();
    Controls {
        camera,
        controls,
        inertia: BlockCameraInertia::new(camera.eye, camera.target),
        saved: false,
        building: false,
        building_angle: 0.,
        selected: None,
    }
}
#[test]
fn an_auction_room_save_attaches_once_its_room_camera_has_a_city_return() {
    use openmt2001::save_menu::camera_records::{fresh_city, room_return};
    let city = fresh_city().unwrap()[0];
    let mut room = city;
    room[..4].copy_from_slice(&16u32.to_le_bytes());
    let eye = |row: &RawRecord| {
        std::array::from_fn(|axis| {
            f32::from_le_bytes(row[0x4c + 4 * axis..0x50 + 4 * axis].try_into().unwrap())
        })
    };
    for prior in [0, 3] {
        let mut rows = [room, city];
        assert!(Initial::prepare(Some(Capture::from_records(rows)), Some(prior), fresh()).is_err());
        assert!(room_return(&mut rows, prior, None).unwrap());
        let initial =
            Initial::prepare(Some(Capture::from_records(rows)), Some(prior), fresh()).unwrap();
        assert_eq!(initial.strategic(), prior == 3);
        assert_eq!(initial.provenance, Attachment::Explicit(prior));
        assert_eq!(
            initial.active.camera.eye,
            if prior == 3 {
                openmt2001::save_menu::camera_records::strategic_sampled_eye()
            } else {
                eye(&city)
            },
            "prior {prior}"
        );
        // The retained city record is what the room hands back at its end.
        let (publisher, _reader) = crate::save_menu::camera_source::routing_test_fixture();
        let mut parked = Some(new_process_owner().unwrap());
        let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
        let attached = producer.capture();
        let mut camera = initial.active.camera;
        producer.activate_auction(&mut camera).unwrap();
        producer.commit(camera, prior).unwrap();
        producer.restore_auction(&mut camera).unwrap();
        assert_eq!(producer.capture(), attached);
        assert_eq!(producer.kind(), if prior == 3 { 4 } else { 6 });
        producer.retire().1.unwrap();
    }
}
#[test]
fn follow_kinds_never_become_the_loaded_camera() {
    use openmt2001::save_menu::camera_records::fresh_city;
    let city = fresh_city().unwrap()[0];
    for kind in [9u32, 10] {
        let mut follow = city;
        follow[..4].copy_from_slice(&kind.to_le_bytes());
        // A follow pose looking at the sky (the target high above the eye).
        follow[0x58 + 4..0x58 + 8].copy_from_slice(&900f32.to_le_bytes());
        let capture = Capture::from_records([follow, city]);
        let initial = Initial::prepare(Some(capture), Some(0), fresh()).unwrap();
        let rows = initial.imported.unwrap().into_records();
        assert_eq!(rows[0], city, "kind {kind}");
        let (publisher, _reader) = crate::save_menu::camera_source::routing_test_fixture();
        let mut parked = Some(new_process_owner().unwrap());
        let producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
        assert_eq!(producer.kind(), 6);
        assert!(initial.active.same_pose(&city));
        producer.retire().1.unwrap();
    }
}
#[test]
fn primary_projection_validates_all_operands_and_changes_only_literal_nine_words() {
    let before = pair();
    let mut core = core(before);
    let sample = CameraSample {
        eye: [-0., 26., 586.],
        target: [3., -4., 5.],
        up: [0., 0., 1.],
        vertical_fov: openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV,
    };
    core.project(sample).unwrap();
    let after = core.capture();
    assert_eq!(after.records()[1], before.records()[1]);
    assert_eq!(core.owner.kind_dirty(), 0x5a);
    for i in 0..RECORD_BYTES {
        if !(0x4c..0x70).contains(&i) {
            assert_eq!(after.records()[0][i], before.records()[0][i], "byte{i:x}");
        }
    }
    let literal: [u32; 9] = [
        0x80000000, 0x41d00000, 0x44128000, 0x40400000, 0xc0800000, 0x40a00000, 0, 0, 0x3f800000,
    ];
    assert_eq!(
        &after.records()[0][0x4c..0x70],
        literal
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>()
    );
    for bad in [
        CameraSample {
            eye: [f32::NAN, 0., 0.],
            ..sample
        },
        CameraSample {
            target: [0., f32::INFINITY, 0.],
            ..sample
        },
        CameraSample {
            up: [0.; 3],
            ..sample
        },
    ] {
        assert!(core.project(bad).is_err());
        assert_eq!(core.capture(), after);
        assert_eq!(core.owner.kind_dirty(), 0x5a);
    }
}
#[test]
fn cold_kind4_first_return_preserves_full_secondary_and_next_callback_pose() {
    let original = pair();
    let initial = Initial::prepare(Some(original), Some(3), fresh()).unwrap();
    assert_eq!(
        initial.active.camera.vertical_fov,
        openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV
    );
    assert_eq!(
        initial.active.camera.eye,
        openmt2001::gameplay_values::camera::STRATEGIC_VIEW_EYE
    );
    let mut core = core(original);
    let next = core
        .navigate(initial.active, None, initial.active.camera)
        .unwrap();
    assert!(!next.strategic);
    assert!(next.normal_return.is_none());
    let mut returned = next.active;
    assert_eq!(returned.camera.vertical_fov, 53.);
    assert!(returned.saved);
    assert!(!returned.building);
    assert_eq!(returned.controls.center, [20., 5., 25.]);
    assert_eq!(returned.controls.angle, 0.);
    assert_eq!(returned.controls.radius, 80.);
    assert_eq!(returned.controls.height, 120.);
    assert_eq!(core.capture().into_records(), [original.records()[1]; 2]);
    assert_eq!(core.owner.kind_dirty(), 0x5a);
    let pose = super::super::mode12_input_tick_with_height(
        &mut returned.controls,
        true,
        [false; 4],
        [0; 2],
        50,
        false,
        false,
    )
    .unwrap();
    assert_eq!(pose, ([100., 120., 0.], [20., 5., 0.]));
    returned.inertia.tick(pose.0, pose.1);
    for fraction in [0., 0.5, 1.] {
        assert_eq!(
            returned.inertia.sample(fraction).unwrap(),
            ([100., 120., 0.], [20., 5., 0.])
        );
    }
    core.project(returned.camera).unwrap();
    assert_eq!(core.capture().into_records(), [original.records()[1]; 2]);
}
#[test]
fn entry_copies_entire_current_primary_and_return_never_runs_kind_setter() {
    let original = pair();
    let normal = Capture::from_records([original.records()[1], original.records()[0]]);
    let mut core = core(normal);
    let active = Controls::from_raw(&normal.records()[0], false).unwrap();
    let next = core.navigate(active, None, fresh().camera).unwrap();
    assert!(next.strategic);
    assert_eq!(next.normal_return.unwrap().camera.eye, active.camera.eye);
    let entry = core.capture();
    assert_eq!(entry.records()[1], normal.records()[0]);
    assert_eq!(core.kind(), 4);
    // Literal independent native store oracles; sampled/current bytes are not a callback.
    let [sx, sy, sz] = openmt2001::gameplay_values::camera::STRATEGIC_VIEW_EYE.map(f32::to_bits);
    assert_eq!(
        &entry.records()[0][0x34..0x40],
        &[sx, sy, 0xc1f0cccd]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        &entry.records()[0][0x40..0x4c],
        &[sx, 0, sz]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        &entry.records()[0][0x4c..0x64],
        &normal.records()[0][0x4c..0x64]
    );
    assert_eq!(&entry.records()[0][0x70..0x73], &[0, 0, 0]);
    assert_eq!(core.owner.kind_dirty(), 1);
    assert_eq!(
        core.strategic_after_ui_clear(),
        StrategicTransition::Returned
    );
    assert_eq!(core.capture().into_records(), [normal.records()[0]; 2]);
    assert_eq!(core.owner.kind_dirty(), 1);
}
#[test]
fn mismatch_and_unsupported_return_preflight_never_normalize_raw_pair() {
    let original = pair();
    // Root CityView correction supersedes the former biconditional oracle:
    // UI mode0 has no raw setter and can legitimately retain rawkind4.
    let city = Initial::prepare(Some(original), Some(0), fresh()).unwrap();
    assert!(!city.strategic());
    assert_eq!(city.metadata, Some(0));
    assert_eq!(city.active.camera.vertical_fov, 53.);
    assert_eq!(city.imported, Some(original));
    let normal = Capture::from_records([original.records()[1], original.records()[0]]);
    assert!(Initial::prepare(Some(normal), Some(3), fresh()).is_err());
    assert!(Initial::prepare(Some(normal), Some(2), fresh()).is_err());
    let mut rows = original.into_records();
    rows[1][..4].copy_from_slice(&0xfeedbeefu32.to_le_bytes());
    let unknown = Capture::from_records(rows);
    let initial = Initial::prepare(Some(unknown), Some(3), fresh()).unwrap();
    assert!(initial.normal_return.is_none());
    let core = core(unknown);
    assert!(core.preflight_return(None).is_err());
    assert_eq!(core.capture(), unknown);
    // The raw core itself does copy an opaque unknown return; the UI refuses
    // only its required rendering boundary before invoking it.
    let mut raw = core;
    assert_eq!(
        raw.strategic_after_ui_clear(),
        StrategicTransition::Returned
    );
    assert_eq!(raw.capture().into_records(), [unknown.records()[1]; 2]);
}
#[test]
fn warm_return_retains_controls_inertia_selection_and_checks_raw_pose() {
    let original = pair();
    let core = core(original);
    let mut cached = Controls::from_raw(&original.records()[1], false).unwrap();
    cached.controls.angle = 0.75;
    cached.building_angle = 2.;
    cached.saved = false;
    cached.selected = Some(crate::selection::Hit {
        category: 7,
        building: None,
    });
    cached.inertia.tick([80., 100., -10.], [1., 2., 3.]);
    let expected = cached.inertia.sample(0.5).unwrap();
    let warm = core.preflight_return(Some(cached)).unwrap();
    assert_eq!(warm.controls.angle, 0.75);
    assert_eq!(warm.building_angle, 2.);
    assert_eq!(warm.selected, cached.selected);
    assert!(!warm.saved);
    assert_eq!(warm.inertia.sample(0.5).unwrap(), expected);
    cached.camera.target[2] = 1.;
    assert!(core.preflight_return(Some(cached)).is_err());
    assert_eq!(core.capture(), original);
}
#[test]
fn same_owner_moves_legacy_park_native_park_legacy_without_losing_containing_state() {
    use camera_live::ui_selection::{RelatedKey, SelectionState};
    let mut owner = new_process_owner().unwrap();
    owner
        .install_ui_selection(SelectionState::installed(
            None,
            None,
            None,
            RelatedKey::from_native_cell(0x12345678),
            Some(19),
            Some(23),
            29,
            31,
        ))
        .unwrap();
    owner.restore(pair());
    let dirty = owner.kind_dirty();
    let core = Core::new(owner);
    let before = core.capture();
    let mut parked = Some(core.into_owner());
    let (worker, inbox) = crate::live_host::camera_bridge::channel(71);
    let endpoint = camera_live::endpoint::Endpoint::new(parked.take().unwrap(), inbox);
    assert!(parked.is_none());
    assert_eq!(endpoint.capture(), before);
    parked = Some(endpoint.into_owner());
    drop(worker);
    let core = Core::new(parked.take().unwrap());
    let owner = core.into_owner();
    assert_eq!(owner.capture(), before);
    assert_eq!(owner.kind_dirty(), dirty);
    let state = owner.ui_selection().unwrap();
    assert_eq!(state.related.unwrap().native_key(), 0x12345678);
    assert_eq!(
        (
            state.selected_building,
            state.sequence_index,
            state.list_business,
            state.list_commodity
        ),
        (Some(19), Some(23), 29, 31)
    );
}
#[test]
fn separate_world_reset_stores_preserve_process_secondary_and_intervening_yaw() {
    let mut owner = new_process_owner().unwrap();
    owner.restore(pair());
    let secondary = owner.capture().records()[1];
    owner.reset_yaw();
    let mut rows = owner.capture().into_records();
    rows[0][0x7c..0x80].copy_from_slice(&0.75f32.to_le_bytes());
    owner.restore(Capture::from_records(rows));
    owner.world_reset_final_fields();
    let after = owner.capture();
    assert_eq!(after.records()[1], secondary);
    assert_eq!(owner.kind(), 6);
    assert_eq!(owner.kind_dirty(), 1);
    assert_eq!(&after.records()[0][0x7c..0x80], &0.75f32.to_le_bytes());
    assert_eq!(
        &after.records()[0][0x34..0x40],
        &openmt2001::gameplay_values::camera::WORLD_RESET_EYE
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>()
    );
}

#[test]
fn absent_metadata_legacy_attachment_is_distinct_from_explicit_city_view_without_raw_normalization()
{
    let raw = pair();
    let absent = Initial::prepare(Some(raw), None, fresh()).unwrap();
    assert_eq!(absent.provenance, Attachment::LegacyRawKind4);
    assert_eq!(absent.metadata, None);
    assert!(absent.strategic());
    assert_eq!(absent.active.camera.vertical_fov, 53.);
    assert_eq!(absent.imported, Some(raw));
    let city = Initial::prepare(Some(raw), Some(0), fresh()).unwrap();
    assert_eq!(city.provenance, Attachment::Explicit(0));
    assert!(!city.strategic());
    assert_eq!(city.active.camera.vertical_fov, 53.);
    assert_eq!(city.imported, Some(raw));
    let normal = Capture::from_records([raw.records()[1]; 2]);
    assert!(Initial::prepare(Some(normal), Some(3), fresh()).is_err());
}
#[test]
fn every_receipt_has_exactly_one_terminal_success_or_drop_cancellation() {
    let (sender, answer) = std::sync::mpsc::channel();
    Receipt(Some(sender)).complete(Ok(Vec::new()));
    assert_eq!(answer.recv().unwrap(), Ok(Vec::new()));
    assert!(matches!(
        answer.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    let (sender, answer) = std::sync::mpsc::channel();
    drop(Receipt(Some(sender)));
    assert!(answer.recv().unwrap().is_err());
    assert!(matches!(
        answer.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn successful_receipt_preserves_typed_post_order_and_drop_emits_none() {
    let (sender, answer) = std::sync::mpsc::channel();
    let posts = vec![
        Post::TutorialControl(73),
        Post::TutorialPick(crate::tutorial_two_interaction::Pick::BlockEntry { category_id: 5 }),
    ];
    Receipt(Some(sender)).complete(Ok(posts.clone()));
    assert_eq!(answer.recv().unwrap(), Ok(posts));
    assert!(matches!(
        answer.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    let (sender, answer) = std::sync::mpsc::channel();
    drop(Receipt(Some(sender)));
    assert!(answer.recv().unwrap().is_err());
    assert!(matches!(
        answer.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}
#[test]
fn worker_terminal_disconnect_is_not_clean_completion_and_is_consumed_once() {
    let (sender, answer) = std::sync::mpsc::channel();
    let mut worker = WorkerExit {
        receiver: Some(answer),
        custody: None,
        end_failure: None,
    };
    assert!(worker.poll().is_none());
    drop(sender);
    assert!(worker.poll().unwrap().is_err());
    assert!(worker.poll().is_none());
    let slot = None;
    let failure = Some("terminal outcome unknown".to_owned());
    assert!(!startup_ready(&slot, &failure));
}
#[test]
fn off_ui_join_reports_callback_failure_and_panic_without_releasing_startup() {
    for panic in [false, true] {
        let failures = ExitFailures::default();
        let errors = std::sync::Arc::clone(&failures);
        let worker = std::thread::spawn(move || {
            if panic {
                panic!("terminal fixture panic");
            }
            record_exit(&errors, "partial callback failed after commit".into());
        });
        let mut slot = Some(supervise(worker, failures, "camera-terminal-fixture"));
        assert!(!startup_ready(&slot, &None));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let outcome = loop {
            if let Some(result) = slot.as_mut().unwrap().poll() {
                break result;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        };
        assert!(outcome.is_err());
        let failure = outcome.err();
        slot = None;
        assert!(!startup_ready(&slot, &failure));
    }
}

#[test]
fn end_presentation_diagnostic_returns_menu_custody_without_weakening_fatal_gates() {
    for (fatal, missing_custody) in [(false, false), (true, false), (false, true)] {
        let (process, receipt) = crate::live_host::process_runtime::test_frontend_startup();
        let owner = super::super::process_frontend::ProcessFrontend::new(
            receipt,
            process,
            winit::window::WindowId::from(7),
            crate::settings_menu::Levels {
                music: 63,
                effects: 83,
            },
        )
        .unwrap();
        let mut custody = owner.borrow_mut().take_custody(true).unwrap();
        owner.borrow_mut().draining();
        owner.borrow_mut().observe(false).unwrap(); // loss while worker is retiring
        let failures = ExitFailures::default();
        let errors = std::sync::Arc::clone(&failures);
        let worker = std::thread::spawn(move || {
            custody.retire_session().unwrap();
            errors.lock().unwrap().push(ExitFailure::EndPresentation(
                "Direct End Frontend: presenter failed".into(),
            ));
            if fatal {
                // Wording alone must never turn an unrelated failure into
                // recoverable presentation retirement.
                let mut host = crate::live_host::Host::new([0.; 3]);
                host.fail("Direct End: unrelated teardown failure".into());
                record_host_exit(&errors, &host);
            }
            (!missing_custody).then_some(custody)
        });
        let mut worker = supervise_worker(worker, failures, "end-recovery-fixture", joined_custody);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let result = loop {
            if let Some(result) = worker.poll() {
                break result;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        };
        if fatal || missing_custody {
            let error = result.unwrap_err();
            assert!(worker.take_custody().is_none());
            assert!(worker.take_end_failure().is_none());
            owner.borrow_mut().fail(error);
            assert!(owner.borrow_mut().menu_event1_steps().is_err());
        } else {
            result.unwrap();
            assert_eq!(
                worker.take_end_failure().as_deref(),
                Some("Direct End Frontend: presenter failed")
            );
            owner
                .borrow_mut()
                .return_custody(worker.take_custody().unwrap())
                .unwrap();
            // Exercise the same process services that App calls on the next
            // event: the notice must not be followed by a fatal process error.
            owner.borrow_mut().observe(false).unwrap();
            owner.borrow_mut().observe(true).unwrap();
            owner.borrow_mut().menu_event1_steps().unwrap();
            assert!(owner.borrow_mut().take_custody(true).is_ok());
        }
    }
}

#[test]
fn fresh_mode6_keeps_start_camera_outside_block_pan_bounds() {
    // The same setup and callback gate used by Intro::draw/inspection_update.
    let initial = Initial::prepare(None, Some(0), fresh()).unwrap();
    let mut active = initial.active;
    let mut owner = new_process_owner().unwrap();
    owner.reset_yaw();
    owner.world_reset_final_fields();
    let mut core = Core::new(owner);
    core.project(active.camera).unwrap();
    assert_eq!(core.kind(), 6);
    for _ in 0..500 {
        if core.legacy_callback_enabled(false) {
            let (eye, target) = super::super::mode12_input_tick(
                &mut active.controls,
                active.saved,
                [false; 4],
                [0; 2],
                50,
                false,
            )
            .unwrap();
            active.inertia.tick(eye, target);
            let (eye, target) = active.inertia.sample(0.5).unwrap();
            active.camera.eye = eye;
            active.camera.target = target;
        }
        core.project(active.camera).unwrap();
    }
    use openmt2001::gameplay_values::camera as camera_values;
    assert_eq!(active.camera.eye, camera_values::WORLD_RESET_EYE);
    assert_eq!(active.camera.target, camera_values::WORLD_RESET_TARGET);
    assert_eq!(active.camera.up, [0., 1., 0.]);
    assert_eq!(active.camera.vertical_fov, camera_values::CITY_VERTICAL_FOV);
    assert_eq!(
        active.controls.center,
        camera_values::FRESH_CITY_BLOCK_CENTER
    );
    assert!(active.same_pose(&core.capture().records()[0]));
    // A subsequent block/district selection still admits normal controls.
    for kind in [12, 13] {
        core.owner.set_kind(kind);
        assert!(core.legacy_callback_enabled(false));
        assert!(!core.legacy_callback_enabled(true));
    }
}

#[cfg(feature = "capture")]
#[test]
#[ignore = "requires supplied assets and GPU; writes initial-view comparison captures"]
fn capture_untouched_campaign_and_skirmish_start() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            use openmt2001::skirmish::roster::{Kind, Participant};
            let output = openmt2001::fixtures::scratch("INITIAL_CAMERA_CAPTURE");
            std::fs::create_dir_all(&output).unwrap();
            let inputs = crate::intro::camera_producer_live_tests::inputs(output.join("profile"));
            let mut setup = crate::intro::camera_producer_live_tests::setup(&inputs);
            setup.preview = crate::singleplayer::Preview::Scenario(200001);
            let skirmish = crate::menu::skirmish_route::Request {
                catalog: setup.catalog.clone(),
                save_root: output.join("skirmish"),
                launch: crate::fresh_city::SkirmishLaunch {
                    level_id: 300001,
                    directory: "net1".into(),
                    map: "empty.lua".into(),
                    objective_kind: 6,
                    target: 3500.,
                    difficulty: 1,
                    participants: vec![
                        Participant {
                            kind: Kind::Human,
                            token: Some(4),
                            name: b"Camera human".to_vec(),
                            ready: true,
                            difficulty: 1,
                        },
                        Participant {
                            kind: Kind::Ai,
                            token: Some(1),
                            name: b"Camera AI".to_vec(),
                            ready: true,
                            difficulty: 1,
                        },
                    ],
                },
            };
            let camera = super::super::fresh_city_camera().0;
            let descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
            let renderer =
                pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
            for (name, (mut loaded, session)) in [
                (
                    "starting-out",
                    inputs
                        .fresh_preview(setup, camera, &mut super::super::SnapshotCache::default())
                        .unwrap(),
                ),
                (
                    "skirmish-empty",
                    inputs
                        .fresh_skirmish(
                            skirmish,
                            camera,
                            &mut super::super::SnapshotCache::default(),
                        )
                        .unwrap(),
                ),
            ] {
                let (publisher, _reader) =
                    crate::save_menu::camera_source::channel(session.world.topology.epoch());
                let initial = Initial::from_loaded(&loaded, fresh()).unwrap();
                let mut parked = Some(new_process_owner().unwrap());
                let producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
                assert!(!producer.legacy_callback_enabled(false));
                // Replay the former erroneous idle mode12 route for a controlled
                // before image. The after image retains the production kind6 pose.
                let mut before = initial.active;
                for _ in 0..500 {
                    let pose = super::super::mode12_input_tick(
                        &mut before.controls,
                        false,
                        [false; 4],
                        [0; 2],
                        50,
                        false,
                    )
                    .unwrap();
                    before.inertia.tick(pose.0, pose.1);
                }
                let (eye, target) = before.inertia.sample(0.5).unwrap();
                before.camera.eye = eye;
                before.camera.target = target;
                for (suffix, sample) in
                    [("before", before.camera), ("after", initial.active.camera)]
                {
                    let scene = loaded.full_scene_mut();
                    scene.reframe(sample).unwrap();
                    let path = output.join(format!("{name}-{suffix}.png"));
                    crate::capture_test::capture_scene_at_size(
                        &renderer,
                        scene,
                        path.to_str().unwrap(),
                        [1024, 768],
                    );
                    eprintln!(
                        "{name}-{suffix}: eye {:?}, target {:?}, FOV {} -> {}",
                        sample.eye,
                        sample.target,
                        sample.vertical_fov,
                        path.display()
                    );
                }
                producer.retire().1.unwrap();
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn ordinary_level_blockcam_uses_player_block_entry_and_information_target() {
    use openmt2001::{
        board::Block,
        level_script,
        lua4::{Runtime, Value},
    };
    // IDs deliberately differ from vector indices: scripts pass board IDs.
    let assets = crate::selection::Assets::descriptor_test_assets(
        [2, 7]
            .into_iter()
            .enumerate()
            .map(|(index, id)| Block {
                id,
                name: format!("Authored block {id}"),
                text_id: 0,
                kind: 0,
                center: [100. * index as f32, 30.],
                size: [82.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            })
            .collect(),
        [0; 116],
    );
    let initial = View {
        active: fresh(),
        strategic: true,
        normal_return: Some(fresh()),
    };
    let mut startup = TutorialStart::new(true);
    assert!(startup.holds_loading(0, false, false));
    // Receiving the event alone is insufficient: the UI turn still has to commit.
    assert!(startup.holds_loading(1, true, false));
    let mut scripted = initial;
    let mut script_core = Core::new(new_process_owner().unwrap());
    script_core.project(initial.active.camera).unwrap();
    let mut vm = Runtime::new().unwrap();
    vm.execute(
        "Camera table",
        b"Camera={}; BLOCKCAM=12",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    level_script::camera::register(&mut vm).unwrap();
    vm.execute(
        "ordinary level event",
        b"function EVENT_Level() Camera.SetMode(BLOCKCAM, 7) end",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    vm.call("EVENT_Level", &[0.], &mut |id, args| {
        assert_eq!(id, 701);
        let (command, args) = level_script::camera::command(args)?;
        assert!(matches!(command, level_script::Command::TutorialCameraMode));
        let [Value::Number(12.), Value::Number(target)] = args else {
            panic!("block camera arguments")
        };
        script_core.event(
            &mut scripted,
            Event::script_block(*target as u32, &assets)?,
            Resolved::Local,
            &assets,
        )?;
        Ok(None)
    })
    .unwrap();
    let selected = crate::selection::Hit {
        category: 1,
        building: None,
    };
    let mut clicked = initial;
    let mut click_core = Core::new(new_process_owner().unwrap());
    click_core.project(initial.active.camera).unwrap();
    click_core
        .event(
            &mut clicked,
            Event::Block {
                category: 7,
                selected,
                origin: BlockOrigin::Selection,
            },
            Resolved::Local,
            &assets,
        )
        .unwrap();
    assert!(!startup.holds_loading(1, false, false));
    // Later camera turns must not re-enter startup loading.
    assert!(!startup.holds_loading(2, true, false));
    assert!(!TutorialStart::new(false).holds_loading(0, false, false));
    assert!(!TutorialStart::new(true).holds_loading(0, false, true));
    // A tutorial that never sends a camera event still leaves loading.
    let mut silent = TutorialStart::new(true);
    for _ in 0..TutorialStart::MAX_HELD_FRAMES {
        assert!(silent.holds_loading(0, false, false));
    }
    assert!(!silent.holds_loading(0, false, false));
    assert_eq!(script_core.kind(), 12);
    assert_eq!(script_core.capture(), click_core.capture());
    assert_eq!(scripted.active.selected, Some(selected));
    assert!(!scripted.strategic);
    assert!(scripted.normal_return.is_none());
    assert!(
        matches!(super::super::information_target(scripted.active.selected, &[]), super::super::InformationTarget::Block(hit) if hit == selected)
    );
}

#[test]
fn tutorial_blockcam_flies_into_block_view_while_camera_control_is_disabled() {
    use super::super::{CameraCallbackInput, LegacyCamera, legacy_camera_callback};
    let assets = crate::selection::Assets::descriptor_test_assets(
        vec![openmt2001::board::Block {
            id: 7,
            name: "Authored block 7".into(),
            text_id: 0,
            kind: 0,
            center: [200., -150.],
            size: [82.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }],
        [0; 116],
    );
    // A fresh tutorial starts on the passive mode6 overview.
    let mut view = View {
        active: fresh(),
        strategic: false,
        normal_return: None,
    };
    let overview = view.active.camera;
    // The same reset boundaries as Producer::attach on a fresh world.
    let mut owner = new_process_owner().unwrap();
    owner.reset_yaw();
    owner.world_reset_final_fields();
    let mut core = Core::new(owner);
    core.project(overview).unwrap();
    assert_eq!(core.kind(), 6);
    assert!(!core.legacy_callback_enabled(view.strategic));
    // EVENT_Level: BlockCam (Camera.SetMode(BLOCKCAM, 7)), then
    // Interface.DisableCameraControl before the first callback.
    core.event(
        &mut view,
        Event::script_block(7, &assets).unwrap(),
        Resolved::Local,
        &assets,
    )
    .unwrap();
    assert_eq!(core.kind(), 12);
    assert!(core.legacy_callback_enabled(view.strategic));
    let mut active = view.active;
    let mut block_view = active.controls;
    let (block_eye, block_target) = block_view.tick([false; 4]);
    // The player holds every key and drags with both buttons: none of it may
    // reach the camera, but the callback still eases toward the block.
    let held = CameraCallbackInput {
        keys: [true; 4],
        drag: [14, 9],
        buttons: [true, true],
    }
    .gated(true);
    let mut sampled = Vec::new();
    for _ in 0..250 {
        legacy_camera_callback(
            LegacyCamera {
                controls: &mut active.controls,
                building_angle: &mut active.building_angle,
                building_camera: active.building,
                build_visible: false,
                saved_camera: active.saved,
                inertia: &mut active.inertia,
            },
            held,
            50,
            false,
            false,
        )
        .unwrap();
        sampled.push(active.inertia.sample(0.).unwrap());
    }
    assert_eq!(active.controls.center, view.active.controls.center);
    assert_eq!(active.controls.angle, view.active.controls.angle);
    // The camera has left the overview within the first second ...
    assert!(sampled[50].0[1] < overview.eye[1] - 200.);
    // ... and after five seconds holds the close, low block view.
    let (eye, target) = *sampled.last().unwrap();
    for (actual, expected) in eye
        .into_iter()
        .zip(block_eye)
        .chain(target.into_iter().zip(block_target))
    {
        assert!((actual - expected).abs() < 0.01, "{eye:?} {target:?}");
    }
    assert!(eye[1] < 200.);
}

#[test]
fn camera_control_gate_tracks_the_independent_tutorial_camera_flags() {
    use super::super::camera_input_disabled;
    use crate::live_host::TutorialControls;
    assert!(!camera_input_disabled(None));
    assert!(!camera_input_disabled(Some(TutorialControls::default())));
    assert!(camera_input_disabled(Some(TutorialControls {
        camera_disabled: true,
        ..Default::default()
    })));
    // DisableAllControls (0x4db7f0) only walks the UI control list; the lesson
    // that asks the player to drag the 3D view runs under it with the camera
    // byte (0x920889) still set.
    for controls in [
        TutorialControls {
            all_disabled: true,
            ..Default::default()
        },
        TutorialControls {
            picking_disabled: true,
            ..Default::default()
        },
    ] {
        assert!(!camera_input_disabled(Some(controls)));
    }
}

#[test]
fn city_view_notice_click_leaves_city_view_for_the_hidden_rows_block() {
    use super::super::{InformationTarget, information_target, notice_click_block};
    // Board IDs deliberately differ from vector indices: notices carry IDs.
    let block = |id, x| openmt2001::board::Block {
        id,
        name: format!("Authored block {id}"),
        text_id: 0,
        kind: 0,
        center: [x, 30.],
        size: [82.; 2],
        pavement_color: 0,
        flags: 0,
        street_sides: 0,
    };
    let assets = crate::selection::Assets::descriptor_test_assets(
        vec![block(2, 0.), block(7, 100.), block(9, 200.)],
        [0; 116],
    );
    let notice = |category| openmt2001::notifications::Notice {
        category,
        category_kind: 0,
        character: 0,
        actor: Vec::new(),
        business_kind: None,
    };
    // More active notices than the three collapsed rows, and one whose block
    // is not presented.
    let notices = [notice(2), notice(9), notice(2), notice(7), notice(40)];
    // Logical 640x480 row rectangles: x 191..=492, y 5+12i..=16+12i.
    let row = |i: usize| Some([340., 11. + 12. * i as f32]);
    assert_eq!(
        notice_click_block(&notices, row(0), &assets.blocks),
        Some(Some(0))
    );
    assert_eq!(
        notice_click_block(&notices, row(1), &assets.blocks),
        Some(Some(2))
    );
    // 0x420a70 tests every active row, not only the visible ones.
    assert_eq!(
        notice_click_block(&notices, row(3), &assets.blocks),
        Some(Some(1))
    );
    // A hit whose block is absent is still consumed, with nothing to focus.
    assert_eq!(
        notice_click_block(&notices, row(4), &assets.blocks),
        Some(None)
    );
    // Outside every active row the click is not a notice click, so it goes on
    // to the strategic map.
    for pointer in [
        Some([190., 11.]),
        Some([493., 11.]),
        Some([340., 4.]),
        Some([340., 11. + 12. * 5.]),
        None,
    ] {
        assert_eq!(notice_click_block(&notices, pointer, &assets.blocks), None);
    }
    assert_eq!(notice_click_block(&[], row(0), &assets.blocks), None);

    // Enter City View from the compass button and from the choose-view
    // transaction (scripts and the Escape menu).
    let strategic = crate::navigation::strategic_camera(0.1);
    let strategic = CameraSample {
        vertical_fov: openmt2001::gameplay_values::camera::MENU_VERTICAL_FOV,
        ..strategic
    };
    for entry in [
        Event::Compass { strategic },
        Event::ChooseView { mode: 3, strategic },
    ] {
        let mut view = View {
            active: fresh(),
            strategic: false,
            normal_return: None,
        };
        let mut core = Core::new(new_process_owner().unwrap());
        core.project(view.active.camera).unwrap();
        core.event(&mut view, entry, Resolved::Local, &assets)
            .unwrap();
        assert!(view.strategic);
        assert_eq!(core.kind(), 4);
        assert_eq!(view.active.selected, None);

        // The click on hidden row 3 focuses block 7 through the same event the
        // input path queues (Inspection::focus_category).
        let Some(Some(index)) = notice_click_block(&notices, row(3), &assets.blocks) else {
            panic!("row 3 must hit block 7")
        };
        core.event(
            &mut view,
            Event::select_block(index, &assets),
            Resolved::Local,
            &assets,
        )
        .unwrap();
        let selected = crate::selection::Hit {
            category: 1,
            building: None,
        };
        assert!(!view.strategic, "the notice click leaves City View");
        assert_eq!(core.kind(), 0xc, "block camera kind");
        assert_eq!(view.active.selected, Some(selected));
        assert!(view.normal_return.is_none());
        assert_eq!(
            information_target(view.active.selected, &[]),
            InformationTarget::Block(selected),
            "the main panel shows Block Information"
        );
    }
}

#[test]
fn citizen_save_during_follow_keeps_follow_kinds_in_the_file_and_loads_a_city_camera() {
    use openmt2001::save::{SaveFile, writer};
    let (_pool, snapshot) = super::super::citizen::snapshot_fixture();
    for first_person in [false, true] {
        let mut owner = new_process_owner().unwrap();
        owner.world_reset_final_fields();
        let mut core = Core::new(owner);
        core.project(fresh().camera).unwrap();
        core.select_citizen(&snapshot, first_person).unwrap();
        let capture = core.capture();
        let mut state = writer::State {
            compatibility: &[0; 40],
            level: 0,
            difficulty: 0,
            current_cash: 0.,
            players: &[],
            businesses: &[],
            buildings: &[],
            building_base: 0,
            building_sentinel_next: 0,
            categories: &mut [[0; 380]; 52],
            residents: &[],
            cameras: capture.records(),
            calendar: [0; 5],
            timing: [0; 6],
            pending: &[0; 3588],
            resident_accounts: &[],
            scheduled: &[],
            auction: None,
            objective: &[0; 60],
            business_info: &[[0; 116]; 45],
            commodities: &[[0; 28]; 32],
            history: &[0; 0x10f44],
            session_option_word: 0,
        };
        // 0x483da0 emits both complete camera rows; 0x483dd0 restores
        // the primary literally. Follow kinds remain 9/10 in the save.
        let bytes = writer::encode(&mut state, 0x100, [0; 4]).unwrap();
        let save = SaveFile::parse(&bytes).unwrap();
        let restored = Capture::from_records(save.cameras().unwrap().map(|row| *row));
        assert_eq!(restored, capture);
        // The followed actor is a pointer inside the original's record, stale
        // after a load, so the load continues from a city camera (the saved
        // secondary is unusable here: never entered strategic view).
        let city = openmt2001::save_menu::camera_records::fresh_city().unwrap();
        for metadata in [None, Some(0)] {
            let initial = Initial::prepare(Some(restored), metadata, fresh()).unwrap();
            let imported = initial.imported.unwrap();
            assert_eq!(imported.records()[0], city[0]);
            assert_eq!(imported.records()[1], capture.records()[1]);
            assert!(!initial.strategic());
            assert!(initial.active.same_pose(&city[0]));
        }
    }
}

#[test]
fn citizen_shift_click_publishes_picked_binding_and_exit_restores_business_and_raw_pair() {
    use camera_live::ui_selection::{RelatedKey, Selected, SelectionKey, SelectionState};
    let (mut pool, snapshot) = super::super::citizen::snapshot_fixture();
    let binding = snapshot.binding.clone();
    let mut owner = new_process_owner().unwrap();
    owner.world_reset_final_fields();
    let selected = Selected {
        key: SelectionKey::NativeObject(0x1234),
        kind: 4,
        category: 7,
        hit: Some(crate::selection::Hit {
            category: 3,
            building: Some(2),
        }),
    };
    owner
        .install_ui_selection(SelectionState::installed(
            Some(selected),
            Some(selected),
            Some(selected),
            RelatedKey::from_native_cell(0x4321),
            Some(12),
            None,
            3,
            4,
        ))
        .unwrap();
    let mut core = Core::new(owner);
    let before = core.capture();
    for first_person in [false, true] {
        let previous = core.select_citizen(&snapshot, first_person).unwrap();
        assert_eq!(core.kind(), if first_person { 10 } else { 9 });
        let selection = core.owner.ui_selection().unwrap();
        let current = core.owner.current_ui_selected().unwrap().unwrap();
        assert_eq!((current.kind, current.category), (2, 29));
        assert_eq!(selection.published, Some(current));
        assert_eq!(selection.transient, Some(current));
        assert!(selection.related.is_none() && selection.selected_building.is_none());
        let SelectionKey::ResidentDescriptor(handle) = current.key else {
            panic!("expected resident binding")
        };
        assert_eq!(
            core.owner
                .resident_descriptors()
                .unwrap()
                .binding(handle)
                .unwrap(),
            &binding
        );
        core.restore_citizen(before, previous);
        assert_eq!(core.capture(), before);
        let restored = core.owner.ui_selection().unwrap();
        assert_eq!(restored.current, Some(selected));
        assert_eq!(restored.published, Some(selected));
        assert_eq!(restored.related.unwrap().native_key(), 0x4321);
        assert_eq!(restored.selected_building, Some(12));
        assert_eq!((restored.list_business, restored.list_commodity), (3, 4));
    }
    pool.reset_for_residents();
    assert!(core.select_citizen(&snapshot, false).is_err());
    assert_eq!(
        core.capture(),
        before,
        "revoked allocation cannot mutate the camera"
    );
}

#[test]
fn picked3d_building_action_preserves_camera_before_panel_commit() {
    let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
    let mut core = Core::new(new_process_owner().unwrap());
    let mut view = View {
        active: fresh(),
        strategic: false,
        normal_return: None,
    };
    core.project(view.active.camera).unwrap();
    let before = core.capture();
    let selected = crate::selection::Hit {
        category: 8,
        building: Some(7),
    };
    core.event(
        &mut view,
        Event::Actor {
            selected,
            auto_rotate: true,
            origin: ActorOrigin::Action,
        },
        Resolved::Local,
        &assets,
    )
    .unwrap();
    assert_eq!(core.capture(), before);
    assert_eq!(view.active.selected, Some(selected));
}

#[test]
fn alt_f_event_uses_requested_eye_and_tab_returns_to_exact_flight_record() {
    let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
    let mut owner = new_process_owner().unwrap();
    owner.world_reset_final_fields();
    let mut core = Core::new(owner);
    let mut view = View {
        active: fresh(),
        strategic: false,
        normal_return: None,
    };
    core.project(view.active.camera).unwrap();
    let before = core.capture();
    core.event(&mut view, Event::FreeCamera, Resolved::Local, &assets)
        .unwrap();
    assert_eq!(core.kind(), 0);
    let entered = core.capture();
    assert_eq!(
        &entered.records()[0][0x34..0x40],
        &before.records()[0][0x34..0x40]
    );
    assert_eq!(entered.records()[1], before.records()[1]);
    assert!(view.normal_return.is_none());
    let mut i = openmt2001::camera::primary::FlightInput {
        enabled: true,
        ..Default::default()
    };
    i.keys[3] = true;
    i.delta = [10, 5];
    core.owner.flight_central(i).unwrap();
    let pose = core.owner.sample(0.5).unwrap();
    view.active.camera.eye = pose.eye.map(f32::from_bits);
    view.active.camera.target = pose.target.map(f32::from_bits);
    let flight = core.capture();
    core.event(
        &mut view,
        Event::Compass {
            strategic: fresh().camera,
        },
        Resolved::Local,
        &assets,
    )
    .unwrap();
    assert_eq!(core.kind(), 4);
    core.event(
        &mut view,
        Event::Compass {
            strategic: fresh().camera,
        },
        Resolved::Local,
        &assets,
    )
    .unwrap();
    assert_eq!(core.kind(), 0);
    assert_eq!(core.capture().records()[0], flight.records()[0]);
    // Re-entering is the original initializer, not an invented Alt+F toggle.
    core.event(&mut view, Event::FreeCamera, Resolved::Local, &assets)
        .unwrap();
    assert_eq!(core.kind(), 0);
    assert_eq!(
        scalar(&core.capture().records()[0], 0x7c)
            .unwrap()
            .to_bits(),
        0x3fc90fdb
    );
    assert_eq!(core.capture().records()[1], flight.records()[0]);
}

#[test]
fn property_title_same_block_reinitializes_camera_without_resetting_yaw() {
    let assets = crate::selection::Assets::descriptor_test_assets(
        vec![openmt2001::board::Block {
            id: 7,
            name: "Property".into(),
            text_id: 0,
            kind: 0,
            center: [200., -150.],
            size: [82.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }],
        [0; 116],
    );
    let mut view = View {
        active: fresh(),
        strategic: false,
        normal_return: None,
    };
    let mut camera = Core::new(new_process_owner().unwrap());
    camera.project(view.active.camera).unwrap();
    camera
        .event(
            &mut view,
            Event::select_block(0, &assets),
            Resolved::Local,
            &assets,
        )
        .unwrap();
    let center = view.active.controls.center;
    let selected = view.active.selected;
    let mut moved = camera.capture().into_records();
    // A pan, orbit and zoom after selection. 4c38d0 preserves yaw when the
    // title's 404460 path re-runs the block initializer. The live callback
    // orbits only the UI controls, so the owner's heading word stays stale.
    for (at, value) in [(0x38, 300.), (0xb0, 160.), (0xb4, 900f32)] {
        moved[0][at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    camera = core(Capture::from_records(moved));
    view.active.controls.angle = 0.75;
    view.active.controls.height = 300.;
    view.active.controls.radius = 160.;
    view.active.controls.center[0] = 900.;
    let mut report = crate::utility_report::View::default();
    report.select(Some(7));
    report.property_tab = 1;
    for _ in 0..2 {
        report.property_control_pointer(Some(crate::utility_report::PROPERTY_TITLE_CONTROL));
        assert!(report.mouse(true));
        assert!(report.mouse(false));
        let category = report.take_property_reselect().unwrap();
        let index = assets
            .blocks
            .iter()
            .position(|block| block.id == category)
            .unwrap();
        camera
            .event(
                &mut view,
                Event::select_block(index, &assets),
                Resolved::Local,
                &assets,
            )
            .unwrap();
        assert_eq!(view.active.selected, selected);
        assert_eq!(view.active.controls.center, center);
        assert_eq!(view.active.controls.angle, 0.75);
        assert_eq!(scalar(&camera.capture().records()[0], 0x7c), Ok(0.75));
        assert_eq!(view.active.controls.height, 120.);
        assert_eq!(view.active.controls.radius, 80.);
        assert_eq!(camera.kind(), 12);
        assert_eq!(report.property_tab, 1);
        assert!(report.dirty);
    }
}

#[test]
fn ordinary_fixed_free_calls_commit_kind_even_without_raw_pose_writes() {
    let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
    let mut owner = new_process_owner().unwrap();
    owner.world_reset_final_fields();
    let mut core = Core::new(owner);
    let mut view = View {
        active: fresh(),
        strategic: false,
        normal_return: None,
    };
    core.project(view.active.camera).unwrap();
    let before = core.capture();
    for mode in [3, 6, 3] {
        core.event(&mut view, Event::ScriptKind(mode), Resolved::Local, &assets)
            .unwrap();
        assert_eq!(core.kind(), mode);
        assert!(!core.legacy_callback_enabled(false));
        assert_eq!(
            &core.capture().records()[0][0x34..0x64],
            &before.records()[0][0x34..0x64]
        );
        assert_eq!(core.capture().records()[1], before.records()[1]);
    }
}

pub(in crate::intro) fn selection_payload(
    turn: Turn,
    input: Resolved,
) -> (
    Payload,
    std::sync::mpsc::Receiver<Result<Vec<Post>, String>>,
) {
    let (sender, completed) = std::sync::mpsc::channel();
    (
        Payload {
            turn,
            input,
            receipt: Receipt(Some(sender)),
        },
        completed,
    )
}

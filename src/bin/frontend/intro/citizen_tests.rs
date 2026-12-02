use super::*;

// Mint real World epochs from synthetic geometry; no saved files or window.
pub(in crate::intro) fn epoch() -> openmt2001::level_startup::SourceEpoch {
    use openmt2001::{board::Board, level_startup::World, resident};
    let mut bytes = vec![0; 0x200200];
    let put = |bytes: &mut [u8], at, value: u32| {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    put(&mut bytes, 0xb8 + 16, 0x200000);
    put(&mut bytes, 0xb8 + 20, 0x200);
    for y in 1..4 {
        for x in 1..3 {
            bytes[0x1368b8 + y * 113 + x] = b'+';
        }
    }
    synthetic_economy::complete_defaults(&mut bytes);
    openmt2001::executable::world::testing::write_catalogs(&mut bytes, 0x1387a0, 0x139980);
    openmt2001::executable::world::testing::write_city_inputs(&mut bytes, 0x1368b8);
    openmt2001::executable::resident_testing::add_inputs(&mut bytes);
    let image = openmt2001::game_data::test_support::session_image(&bytes).unwrap();
    let board = Board::from_v14(&image).unwrap();
    let timetable = [
        "ADULT",
        "UNHOUSED",
        "SENIOR_CITIZENS",
        "CHILDREN_SCHOOL",
        "TEENAGER_UNI",
        "TOURIST",
    ]
    .map(|name| format!("Add_Daily_Objective 0 {name}\n"))
    .concat();
    let configuration = resident::Configuration::before_defaults("", &timetable, &image).unwrap();
    let creation = openmt2001::startup_rng::Snapshot::from_seed(17)
        .resident_creation(resident::AuxiliaryPool::for_residents());
    World::fresh(&image, &board, configuration, creation)
        .unwrap()
        .topology
        .epoch()
}

fn request(
    state: &mut State,
    epoch: openmt2001::level_startup::SourceEpoch,
    select: Option<bool>,
) -> mpsc::Sender<Result<Option<Snapshot>, String>> {
    let (reply, result) = mpsc::channel();
    state.pending = Some(Pending {
        result,
        select,
        epoch,
    });
    reply
}

#[test]
fn citizen_escape_cancels_pending_and_already_queued_selection_before_options() {
    let epoch = epoch();
    for already_queued in [false, true] {
        let mut state = State::default();
        let (pool, snapshot) = snapshot_fixture();
        let reply = request(&mut state, epoch, Some(false));
        assert!(state.take_reply(Some(epoch)).is_none());
        if already_queued {
            reply
                .send(Ok(Some(snapshot)))
                .unwrap_or_else(|_| panic!("reply closed"));
        }
        // The Escape press cancels before any modal route can open Options.
        state.cancel_pending();
        let mut options = crate::game_options::View::default();
        options.open(true);
        assert!(options.open);
        assert!(state.take_reply(Some(epoch)).is_none());
        assert!(state.active.is_none());
        assert!(reply.send(Err("late reply".into())).is_err());
        drop(pool);
    }
}

#[test]
fn citizen_worker_reply_is_polled_once_for_selection_refresh_and_retired_world() {
    let epoch = epoch();
    let retired = self::epoch();
    let mut state = State::default();
    for select in [Some(false), Some(true), None] {
        let (_pool, snapshot) = snapshot_fixture();
        let binding = snapshot.binding.clone();
        let reply = request(&mut state, epoch, select);
        assert!(state.take_reply(Some(epoch)).is_none());
        reply
            .send(Ok(Some(snapshot)))
            .unwrap_or_else(|_| panic!("reply closed"));
        let (snapshot, received_select) = state.take_reply(Some(epoch)).unwrap();
        assert_eq!(snapshot.unwrap().unwrap().binding, binding);
        assert_eq!(received_select, select);
        assert!(state.take_reply(Some(epoch)).is_none());
    }
    let reply = request(&mut state, retired, Some(false));
    reply
        .send(Err("retired reply".into()))
        .unwrap_or_else(|_| panic!("reply closed"));
    assert!(state.take_reply(Some(epoch)).is_none());
    assert!(state.pending.is_none());
    drop(request(&mut state, epoch, Some(false)));
    assert!(state.take_reply(Some(epoch)).unwrap().0.is_err());
    assert!(state.pending.is_none());
}

#[test]
fn citizen_cycle_serializes_presses_after_selection_and_preserves_empty_reply() {
    let epoch = epoch();
    let mut state = State::default();
    state.queue_next();
    state.queue_next();
    assert_eq!(state.next_request(), Some(None));
    let reply = request(&mut state, epoch, Some(false));
    assert_eq!(state.next_request(), None);
    let (_pool, snapshot) = snapshot_fixture();
    let id = snapshot.query.id;
    let (camera, controls) = super::super::fresh_city_camera();
    state.select(
        snapshot,
        false,
        Return {
            controls: camera_producer::Controls {
                camera,
                controls,
                inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
                saved: false,
                building: false,
                building_angle: 0.,
                selected: None,
            },
            raw: Capture::from_records([[0; 196]; 2]),
            selection: None,
            details: false,
        },
    );
    reply
        .send(Ok(None))
        .unwrap_or_else(|_| panic!("reply closed"));
    assert!(state.take_reply(Some(epoch)).unwrap().0.unwrap().is_none());
    assert_eq!(state.next_request(), Some(Some(id)));
    assert_eq!(state.next_request(), None);
    assert_eq!(state.active.as_ref().unwrap().snapshot.query.id, id);
    state.queue_next();
    state.cancel_pending();
    assert_eq!(state.next_request(), None);
}

#[test]
fn citizen_async_pick_poll_follow_and_close_restores_entry_camera() {
    use camera_producer::{Controls, Initial, Producer, new_process_owner};
    let epoch = epoch();
    let (camera, controls) = super::super::fresh_city_camera();
    let fresh = Controls {
        camera,
        controls,
        inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
        saved: false,
        building: false,
        building_angle: 0.,
        selected: None,
    };
    let initial = Initial::prepare(None, None, fresh).unwrap();
    let (publisher, reader) = crate::save_menu::camera_source::channel(epoch);
    let mut parked = Some(new_process_owner().unwrap());
    let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
    let before = producer.capture();
    let mut state = State::default();
    let (_pool, snapshot) = snapshot_fixture();
    let reply = request(&mut state, epoch, Some(false));
    assert!(state.take_reply(Some(epoch)).is_none());
    reply
        .send(Ok(Some(snapshot)))
        .unwrap_or_else(|_| panic!("reply closed"));
    let (snapshot, first_person) = state.take_reply(Some(epoch)).unwrap();
    let snapshot = snapshot.unwrap().unwrap();
    let first_person = first_person.unwrap();
    let selection = producer.select_citizen(&snapshot, first_person).unwrap();
    state.select(
        snapshot,
        first_person,
        Return {
            controls: fresh,
            raw: before,
            selection,
            details: false,
        },
    );
    let active = state.active.as_ref().unwrap();
    let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
    producer
        .follow_citizen(
            &active.snapshot,
            active.first_person,
            &assets,
            1.,
            idle_camera_input(),
        )
        .unwrap();
    assert_eq!(producer.kind(), 9);
    assert_ne!(producer.capture(), before);
    assert_eq!(reader.read(epoch).unwrap().capture(), producer.capture());
    // Closing also retires a refresh that has not replied yet.
    let refresh = request(&mut state, epoch, None);
    let prior = state.close().unwrap();
    producer
        .restore_citizen(prior.raw, prior.selection)
        .unwrap();
    assert!(!prior.details);
    assert!(state.active.is_none());
    assert!(state.take_reply(Some(epoch)).is_none());
    assert!(refresh.send(Err("late refresh".into())).is_err());
    assert_eq!(producer.capture(), before);
    assert_eq!(reader.read(epoch).unwrap().capture(), before);
}

#[test]
fn citizen_shortcut_queries_selected_level_not_session_tutorial_state() {
    use openmt2001::level_catalog::{Catalog, Level, RECORD_SIZE};
    let mut catalog = Catalog::default();
    assert_eq!(selected_level_busy(&catalog), 0);
    catalog.levels.push(Level {
        bytes: [0; RECORD_SIZE],
    });
    catalog.selected = Some(0);
    for (byte, busy) in [(0, 0), (1, 1), (2, 1), (255, 1)] {
        catalog.levels[0].bytes[0x85c] = byte;
        assert_eq!(selected_level_busy(&catalog), busy);
    }
    catalog.selected = None;
    assert_eq!(selected_level_busy(&catalog), 0);
}

#[test]
fn citizen_links_resolve_original_slots_instead_of_render_indices() {
    use openmt2001::{board::Block, citizen::Link, render_scene::InspectionBuilding};
    let blocks = [Block {
        id: 4,
        name: String::new(),
        text_id: 0,
        kind: 0,
        center: [0.; 2],
        size: [1.; 2],
        pavement_color: 0,
        flags: 0,
        street_sides: 0,
    }];
    let building = |category, runtime_slot, saved_slot| InspectionBuilding {
        category,
        category_position: 0,
        runtime_slot,
        saved_slot,
        lot: [0; 4],
        height: 1,
        kind: 0,
        quality: 0,
        saved_business: None,
        initialized_business: None,
        initialized_apartment: None,
        saved_owner_character: None,
        camera_entrance: None,
        bounds: [[0.; 3]; 8],
        center: [0.; 3],
        radius: 1.,
        translation: [0.; 3],
    };
    let buildings = [
        building(9, Some(37), None),
        building(4, Some(37), Some(99)),
        building(4, None, Some(82)),
    ];
    let mut home = Link {
        category: 4,
        building: 37,
        category_kind: 0,
        business_kind: None,
    };
    assert_eq!(
        link_hit(&home, &blocks, &buildings),
        Some(crate::selection::Hit {
            category: 0,
            building: Some(1)
        })
    );
    home.building = 82;
    assert_eq!(
        link_hit(&home, &blocks, &buildings).unwrap().building,
        Some(2)
    );
    home.building = 99;
    assert!(link_hit(&home, &blocks, &buildings).is_none());
    home.category = 9;
    assert!(link_hit(&home, &blocks, &buildings).is_none());
}

#[test]
fn citizen_home_and_workplace_links_require_matching_press_and_release() {
    use openmt2001::citizen::Link;
    let home = Link {
        category: 2,
        building: 27,
        business_kind: None,
        category_kind: 1,
    };
    let workplace = Link {
        category: 7,
        building: 94,
        business_kind: Some(5),
        category_kind: 3,
    };
    let mut held = None;
    for link in [&home, &workplace] {
        assert!(activate_link(&mut held, Some(link.clone()), false).is_none());
        assert!(activate_link(&mut held, Some(link.clone()), true).is_none());
        assert_eq!(
            activate_link(&mut held, Some(link.clone()), false),
            Some(link.clone())
        );
        assert!(held.is_none());
    }
    activate_link(&mut held, Some(home.clone()), true);
    assert!(activate_link(&mut held, Some(workplace.clone()), false).is_none());
    activate_link(&mut held, Some(home), true);
    assert!(activate_link(&mut held, None, false).is_none());
}

fn linked_panel() -> (openmt2001::resident::AuxiliaryPool, State) {
    let (pool, mut snapshot) = snapshot_fixture();
    let link = openmt2001::citizen::Link {
        category: 2,
        building: 27,
        business_kind: None,
        category_kind: 1,
    };
    snapshot.report.home = Some(link.clone());
    let report = snapshot.report.clone();
    let (camera, controls) = super::super::fresh_city_camera();
    let mut state = State::default();
    state.select(
        snapshot,
        false,
        Return {
            controls: camera_producer::Controls {
                camera,
                controls,
                inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
                saved: false,
                building: false,
                building_angle: 0.,
                selected: None,
            },
            raw: Capture::from_records([[0; 196]; 2]),
            selection: None,
            details: true,
        },
    );
    state.panel = Some(Panel {
        report,
        scroll: 0,
        prepared: Default::default(),
        targets: vec![crate::locator::CitizenTarget {
            bounds: [30., 100., 190., 120.],
            link,
        }],
    });
    (pool, state)
}

#[test]
fn citizen_link_capture_passes_collapse_buttons_selector_arrows_and_panel_body() {
    use winit::event::MouseButton::{Left, Middle, Right};
    let (_pool, mut state) = linked_panel();
    // Main toggle, Comparison toggle and its two selector arrows all lie in
    // the old blanket report rectangle. None belongs to the synthetic link.
    for point in [
        [18., 18.],
        [18., 315.],
        [43., 315.],
        [177., 315.],
        [90., 270.],
    ] {
        for button in [Left, Right, Middle] {
            for pressed in [true, false] {
                assert_eq!(
                    state.link_mouse(button, Some(point), pressed),
                    (false, None)
                );
            }
        }
    }
    assert!(state.active.is_some());
}

#[test]
fn citizen_link_capture_owns_only_left_link_gestures_and_retires_outside_releases() {
    use winit::event::MouseButton::{Left, Middle, Right};
    let (_pool, mut state) = linked_panel();
    let point = Some([70., 110.]);
    for button in [Right, Middle] {
        for pressed in [true, false] {
            assert_eq!(state.link_mouse(button, point, pressed), (false, None));
        }
    }
    // A drag that began in the world must release through the ordinary path.
    assert_eq!(state.link_mouse(Left, None, true), (false, None));
    assert_eq!(state.link_mouse(Left, point, false), (false, None));
    assert_eq!(state.link_mouse(Left, point, true), (true, None));
    assert_eq!(state.link_mouse(Left, None, false), (true, None));
    assert_eq!(state.link_mouse(Left, point, false), (false, None));
    assert_eq!(state.link_mouse(Left, point, true), (true, None));
    let (consumed, link) = state.link_mouse(Left, point, false);
    assert!(consumed);
    assert_eq!(link, state.panel.as_ref().unwrap().report.home);
    state.link_mouse(Left, point, true);
    state.link_mouse(Right, point, true);
    assert_eq!(state.link_mouse(Left, point, false), (false, None));
    state.link_mouse(Left, point, true);
    state.scroll = 1;
    assert_eq!(state.link_mouse(Left, point, false), (true, None));
}

#[test]
fn citizen_g_is_blocked_by_registered_tutorial_levels() {
    use super::super::{camera_keys, process_frontend::PhysicalSample};
    use openmt2001::level_catalog::{Catalog, Labels, Registration};
    use winit::keyboard::{KeyCode, PhysicalKey};
    let mut catalog = Catalog::default();
    // 48d320 sets +85c for registration categories 1 and 7.
    for (id, blocked) in [
        (100000, true),
        (700000, true),
        (200000, false),
        (300000, false),
    ] {
        let index = catalog
            .register(
                Registration {
                    id,
                    directory: vec![],
                    checksum: 0,
                    labels: Labels::Literal {
                        title: vec![],
                        description: vec![],
                    },
                },
                true,
                true,
            )
            .unwrap()
            .unwrap();
        catalog.selected = Some(index);
        assert_eq!(catalog.selected_level().unwrap().tutorial(), blocked);
        let action = camera_keys::Input::default().sample(
            PhysicalSample::Key {
                key: PhysicalKey::Code(KeyCode::KeyG),
                down: true,
                repeat: false,
            },
            camera_keys::Gates {
                active: true,
                resident_cycle: selected_level_busy(&catalog) == 0,
                ..Default::default()
            },
        );
        assert_eq!(
            action,
            (!blocked).then_some(camera_keys::Action::NextResident)
        );
    }
}

mod synthetic_economy {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/economy_code.rs"
    ));
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/economy_defaults.rs"
    ));
}

#[test]
fn resident_escape_input_keeps_inspection_and_camera_with_the_pause_gate() {
    use camera_producer::{Controls, Initial, Producer, new_process_owner};
    for paused in [true, false] {
        let epoch = epoch();
        let (camera, controls) = super::super::fresh_city_camera();
        let fresh = Controls {
            camera,
            controls,
            inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
            saved: false,
            building: false,
            building_angle: 0.,
            selected: None,
        };
        let initial = Initial::prepare(None, None, fresh).unwrap();
        let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
        let mut parked = Some(new_process_owner().unwrap());
        let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
        let before = producer.capture();
        let (_pool, snapshot) = snapshot_fixture();
        let selection = producer.select_citizen(&snapshot, false).unwrap();
        let selected_camera = producer.capture();
        assert_ne!(selected_camera, before);
        let mut view = Box::new(
            camera_live::host_primary_containing_tests::inspection_products(
                openmt2001::render_scene::Scene::routing_test_fixture(),
                [0.; 4],
                [0.; 4],
                [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            ),
        );
        view.camera_producer = Some(producer);
        view.citizen.select(
            snapshot,
            false,
            Return {
                controls: fresh,
                raw: before,
                selection,
                details: false,
            },
        );
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        super::super::input::escape_in_city(
            &mut view,
            super::super::city_keys::EscapePanel::Resident,
            paused,
        )
        .unwrap();
        assert!(
            view.citizen.active.is_some(),
            "Escape retains the resident under Options and pause"
        );
        assert_eq!(
            view.camera_producer.as_ref().unwrap().capture(),
            selected_camera
        );
        assert_eq!(view.game_options.open, !paused);
        if paused {
            assert!(requests.try_recv().is_err());
        } else {
            assert!(matches!(
                requests.try_recv().unwrap(),
                FreshRequest::Options { open: true, .. }
            ));
        }
    }
}

pub(crate) fn idle_camera_input() -> openmt2001::camera::primary::Mode12Input {
    super::super::camera_producer::script::input(
        super::super::CameraCallbackInput::default(),
        true,
        43,
        false,
        false,
    )
    .mode12
}
#[test]
fn indoor_resident_block_camera_accepts_physical_arrows_pan_and_orbit() {
    use super::super::process_frontend::{PhysicalSample, project_camera_sample};
    use camera_producer::{Controls, Initial, Producer, new_process_owner};
    use winit::{
        event::MouseButton,
        keyboard::{KeyCode, PhysicalKey},
    };
    let (camera, controls) = super::super::fresh_city_camera();
    let fresh = Controls {
        camera,
        controls,
        inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
        saved: false,
        building: false,
        building_angle: 0.,
        selected: None,
    };
    let initial = Initial::prepare(None, None, fresh).unwrap();
    let epoch = epoch();
    let (publisher, reader) = crate::save_menu::camera_source::channel(epoch);
    let mut parked = Some(new_process_owner().unwrap());
    let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
    let (_pool, mut snapshot) = snapshot_fixture();
    snapshot.indoor_category = Some(29);
    let assets = crate::selection::Assets::descriptor_test_assets(
        vec![openmt2001::board::Block {
            id: 29,
            name: "Indoor test block".into(),
            text_id: 0,
            kind: 0,
            center: [31., -42.],
            size: [76.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }],
        [0; 116],
    );
    producer.select_citizen(&snapshot, false).unwrap();
    producer
        .follow_citizen(&snapshot, false, &assets, 0., idle_camera_input())
        .unwrap();
    assert_eq!(producer.kind(), 12);
    let mut physical = camera_live::PhysicalInput::default();
    let read = |producer: &Producer| {
        openmt2001::camera::primary::Primary::decode(producer.capture().records()[0])
            .unwrap()
            .view()
    };
    let before = read(&producer);
    project_camera_sample(
        &mut physical,
        None,
        PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::ArrowRight),
            down: true,
            repeat: false,
        },
    )
    .unwrap();
    for (buttons, movement) in [
        ([false; 2], [0.; 2]),
        ([true; 2], [8., -6.]),
        ([false, true], [8., -6.]),
    ] {
        let previous = read(&producer);
        for (button, down) in [MouseButton::Left, MouseButton::Right]
            .into_iter()
            .zip(buttons)
        {
            project_camera_sample(&mut physical, None, PhysicalSample::Button { button, down })
                .unwrap();
        }
        project_camera_sample(&mut physical, None, PhysicalSample::Motion(movement)).unwrap();
        let (keys, buttons, drag) = physical.snapshot().unwrap();
        let input = super::super::camera_producer::script::input(
            super::super::CameraCallbackInput {
                keys,
                buttons,
                drag,
            },
            true,
            43,
            false,
            false,
        )
        .mode12;
        producer
            .follow_citizen(&snapshot, false, &assets, 0., input)
            .unwrap();
        let after = read(&producer);
        assert_ne!(
            after.center, previous.center,
            "resident panel must not freeze block translation"
        );
        if buttons == [false, true] {
            assert_ne!(after.yaw, previous.yaw);
            assert_ne!(after.desired[0][1], previous.desired[0][1]);
        }
        physical.consumed();
    }
    assert_ne!(read(&producer).center, before.center);
    assert_eq!(producer.kind(), 12);
    assert_eq!(reader.read(epoch).unwrap().capture(), producer.capture());
}

#[test]
fn resident_follow_scene_updates_supply_current_minimap_eye_and_yaw() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            use camera_producer::{Controls, Initial, Producer, new_process_owner};
            let epoch = epoch();
            let (camera, controls) = super::super::fresh_city_camera();
            let fresh = Controls {
                camera,
                controls,
                inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
                saved: false,
                building: false,
                building_angle: 0.,
                selected: None,
            };
            for first_person in [false, true] {
                let initial = Initial::prepare(None, None, fresh).unwrap();
                let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
                let mut parked = Some(new_process_owner().unwrap());
                let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
                let before = producer.capture();
                let (_pool, snapshot) = snapshot_fixture();
                let selection = producer.select_citizen(&snapshot, first_person).unwrap();
                let mut view = Box::new(
                    camera_live::host_primary_containing_tests::inspection_products(
                        openmt2001::render_scene::Scene::routing_test_fixture(),
                        [0.; 4],
                        [0.; 4],
                        [0.; 4],
                        crate::auction_audio::Assets::routing_test_fixture(),
                        crate::transport_audio::Assets::routing_test_fixture(),
                        crate::era_audio::Assets::routing_test_fixture(),
                        crate::gameplay_sound::Assets::default(),
                    ),
                );
                view.camera_producer = Some(producer);
                let block_pose = view.navigator_arrow_pose().unwrap();
                view.citizen.select(
                    snapshot,
                    first_person,
                    Return {
                        controls: fresh,
                        raw: before,
                        selection,
                        details: false,
                    },
                );
                let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
                let mut prior = block_pose;
                for (position, heading) in [([17., 0., 29.], 0.3), ([42., 0., 76.], 1.1)] {
                    let active = view.citizen.active.as_mut().unwrap();
                    active.snapshot.follow.position = position;
                    active.snapshot.follow.local_xz = [position[0], position[2]];
                    active.snapshot.follow.heading = heading;
                    view.update_citizen_camera(&assets, 0.5, idle_camera_input())
                        .unwrap();
                    let raw = view.camera_producer.as_ref().unwrap().capture();
                    let primary =
                        openmt2001::camera::primary::Primary::decode(raw.records()[0]).unwrap();
                    let live = primary.view();
                    let pose = view.navigator_arrow_pose().unwrap();
                    assert_eq!(pose, ([live.current[0][0], live.current[0][2]], live.yaw));
                    assert_ne!(pose, prior);
                    assert_ne!(pose, block_pose);
                    assert_eq!(
                        view.controls.angle, controls.angle,
                        "return controls are retained"
                    );
                    prior = pose;
                }
                view.close_citizen().unwrap();
                assert_eq!(view.navigator_arrow_pose().unwrap(), block_pose);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn primary_report_activity_resident_poll_keeps_fields_until_callback_and_honors_visibility() {
    use openmt2001::{primary_report_activity as activity, render_scene::Scene};
    let mut view = super::super::camera_live::host_primary_containing_tests::inspection_products(
        Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    );
    let (pool, snapshot) = snapshot_fixture();
    let report = snapshot.report.clone();
    let controls = camera_producer::Controls::read(&view);
    view.citizen.select(
        snapshot,
        false,
        Return {
            controls,
            raw: Capture::from_records([[0; 196]; 2]),
            selection: None,
            details: false,
        },
    );
    view.details_visible = true;
    view.camera_epoch = Some(epoch());
    view.citizen.last_query = Some(Instant::now());
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    view.poll_citizen().unwrap();
    let FreshRequest::WatchResidentReport(watch) = requests.try_recv().unwrap() else {
        panic!("resident poll must install an activity subscription");
    };
    let mut watch = Some(watch);
    let mut changed = report.clone();
    changed.cash = Some(812.5);
    // Feed the same one-shot pose reply used by the 100 ms polling path.
    // Its report fields must not bypass the shared activity callback.
    let active = &view.citizen.active.as_ref().unwrap().snapshot;
    let pose = Snapshot {
        query: active.query.clone(),
        source: active.source.clone(),
        binding: active.binding.clone(),
        report: changed.clone(),
        follow: active.follow,
        indoor_category: active.indoor_category,
    };
    let reply = request(&mut view.citizen, view.camera_epoch.unwrap(), None);
    reply
        .send(Ok(Some(pose)))
        .unwrap_or_else(|_| panic!("pose reply closed"));
    view.poll_citizen().unwrap();
    assert_eq!(
        view.citizen.active.as_ref().unwrap().snapshot.report,
        report
    );
    let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
    tasks.retain(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10);
    for step in [1999, 1] {
        openmt2001::timers::dispatch(&mut tasks, step, |_, address, _| {
            assert_eq!(address, 0x4baa10);
            activity::tick(&mut watch, false, |_| Ok(changed.clone()))
        })
        .unwrap();
        view.poll_citizen().unwrap();
        assert_eq!(
            view.citizen.active.as_ref().unwrap().snapshot.report,
            if step == 1999 {
                report.clone()
            } else {
                changed.clone()
            }
        );
    }
    for hidden_by_options in [false, true] {
        view.details_visible = hidden_by_options;
        view.game_options.open(hidden_by_options);
        view.poll_citizen().unwrap();
        activity::tick(&mut watch, false, |_| {
            panic!("hidden/collapsed panel sampled")
        })
        .unwrap();
    }
    view.game_options.open(false);
    view.details_visible = true;
    view.poll_citizen().unwrap();
    let mut graph = camera_live::ui_graph::refresh_fixture([0; 600]);
    let main = graph.panel_mut(camera_live::ui_graph::PanelId::A).unwrap();
    main.requested = 1;
    main.moving = 0;
    main.draw_enabled = 1;
    graph
        .group_mut(camera_live::navigation::Group::Primary)
        .enabled = 0;
    view.ui_graph = Some(graph);
    view.poll_citizen().unwrap();
    activity::tick(&mut watch, false, |_| {
        panic!("disabled primary group sampled")
    })
    .unwrap();
    view.ui_graph
        .as_mut()
        .unwrap()
        .group_mut(camera_live::navigation::Group::Primary)
        .enabled = 1;
    view.ui_graph
        .as_mut()
        .unwrap()
        .panel_mut(camera_live::ui_graph::PanelId::A)
        .unwrap()
        .block34c = 1;
    view.poll_citizen().unwrap();
    activity::tick(&mut watch, false, |_| panic!("locked main panel sampled")).unwrap();
    view.ui_graph
        .as_mut()
        .unwrap()
        .panel_mut(camera_live::ui_graph::PanelId::A)
        .unwrap()
        .block34c = 0;
    view.poll_citizen().unwrap();
    activity::tick(&mut watch, true, |_| {
        panic!("media gate must prevent sampling")
    })
    .unwrap();
    view.poll_citizen().unwrap();
    assert_eq!(
        view.citizen.active.as_ref().unwrap().snapshot.report,
        changed
    );
    view.citizen.cancel_pending();
    activity::tick(&mut watch, false, |_| panic!("retired report sampled")).unwrap();
    assert!(watch.is_none());
    drop(pool);
}

#[test]
fn resident_follow_snapshot_uses_category_world_center() {
    use camera_producer::{Controls, Initial, Producer, new_process_owner};
    let mut category = [0; 0x17c];
    for (at, value) in [(0x54, -431f32), (0x58, 792.), (0xe0, 317.), (0xe4, -223.)] {
        category[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    let (_pool, mut snapshot) = snapshot_fixture();
    snapshot.follow.category_xz = category_center(&category);
    assert_eq!(snapshot.follow.category_xz, [317., -223.]);
    let (camera, controls) = super::super::fresh_city_camera();
    let initial = Initial::prepare(
        None,
        None,
        Controls {
            camera,
            controls,
            inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
            saved: false,
            building: false,
            building_angle: 0.,
            selected: None,
        },
    )
    .unwrap();
    let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch());
    let mut parked = Some(new_process_owner().unwrap());
    let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
    producer.select_citizen(&snapshot, false).unwrap();
    let assets = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
    producer
        .follow_citizen(&snapshot, false, &assets, 1., idle_camera_input())
        .unwrap();
    let raw = producer.capture();
    let primary = openmt2001::camera::primary::Primary::decode(raw.records()[0]).unwrap();
    assert_eq!(primary.view().desired[1][0], 357.);
    assert_eq!(primary.view().desired[1][2], -223.);
}

fn input_view() -> Box<Inspection> {
    Box::new(
        camera_live::host_primary_containing_tests::inspection_products(
            openmt2001::render_scene::Scene::routing_test_fixture(),
            [0.; 4],
            [0.; 4],
            [0.; 4],
            crate::auction_audio::Assets::routing_test_fixture(),
            crate::transport_audio::Assets::routing_test_fixture(),
            crate::era_audio::Assets::routing_test_fixture(),
            crate::gameplay_sound::Assets::default(),
        ),
    )
}

#[test]
fn resident_information_button_reopens_report_through_intro_mouse_route() {
    use winit::event::MouseButton::{Left, Right};
    let scratch = openmt2001::fixtures::ScratchDirectory::new("RESIDENT_INFORMATION_INPUT");
    let menu = crate::menu::Menu::panel_admission_test_fixture(&scratch.0);
    let (_pool, state) = linked_panel();
    let mut view = input_view();
    view.citizen = state;
    view.camera_epoch = Some(epoch());
    let (sender, _requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    view.selected = None;
    view.details_visible = false;
    view.toolbar_bounds = [
        [10., 20., 30., 40.],
        [10., 50., 30., 70.],
        [10., 80., 30., 100.],
    ];
    view.pointer = Some([40, 60]);
    let policy = view.toolbar_policy(&menu, &[], false).unwrap();
    use crate::locator::toolbar_collapse::Action;
    assert!(policy.visible(Action::Info));
    assert!(!policy.visible(Action::Lease));
    assert!(!policy.visible(Action::Build));
    // The same helper called by Intro::inspection_mouse owns the full gesture.
    assert!(
        view.ordinary_toolbar_mouse(&menu, &[], Left, false)
            .unwrap()
            .2
            .is_none()
    );
    assert!(!view.details_visible);
    view.ordinary_toolbar_mouse(&menu, &[], Left, true);
    assert!(!view.details_visible);
    view.ordinary_toolbar_mouse(&menu, &[], Left, false);
    assert!(view.details_visible);
    assert!(view.citizen.active.is_some());
    assert!(view.selected.is_none());
    view.details_visible = false;
    view.ordinary_toolbar_mouse(&menu, &[], Left, true);
    view.pointer = Some([80, 120]);
    view.ordinary_toolbar_mouse(&menu, &[], Left, false);
    assert!(!view.details_visible);
    view.pointer = Some([40, 60]);
    view.track_panel_right_button(Right, true);
    view.ordinary_toolbar_mouse(&menu, &[], Left, true);
    view.ordinary_toolbar_mouse(&menu, &[], Left, false);
    assert!(!view.details_visible);
    view.track_panel_right_button(Right, false);
    view.strategic = true;
    assert!(
        view.ordinary_toolbar_mouse(&menu, &[], Left, true)
            .is_none()
    );
}

#[test]
fn resident_wheel_input_keeps_report_rows_in_city_and_collapsed_panel() {
    let (_pool, state) = linked_panel();
    let mut view = input_view();
    view.citizen = state;
    for expanded in [false, true] {
        view.details_visible = expanded;
        for point in [None, Some([140, 220]), Some([920, 600]), Some([40, 60])] {
            view.pointer = point;
            for delta in [-7, -1, 1, 5] {
                assert!(super::super::input::resident_report_wheel(&mut view, delta));
                assert_eq!(view.citizen.scroll, 0);
                assert_eq!(view.citizen.panel.as_ref().unwrap().scroll, 0);
                assert_eq!(
                    view.citizen.panel.as_ref().unwrap().report,
                    view.citizen.active.as_ref().unwrap().snapshot.report
                );
            }
        }
    }
    view.strategic = true;
    assert!(!super::super::input::resident_report_wheel(&mut view, -1));
    assert_eq!(view.citizen.scroll, 0);
    view.strategic = false;
    view.planning = Some(crate::build_view::State::widget_test_fixture(0, 12));
    assert!(!super::super::input::resident_report_wheel(&mut view, -1));
    assert_eq!(view.citizen.scroll, 0);
}

#[test]
fn resident_rendered_home_and_work_links_activate_only_the_final_physical_row() {
    use winit::event::MouseButton::Left;
    let (_pool, mut state) = linked_panel();
    let report = &mut state.active.as_mut().unwrap().snapshot.report;
    report.home.as_mut().unwrap().category_kind = 0;
    report.workplace = report.home.clone().map(|mut link| {
        link.category = 7;
        link.building = 94;
        link.business_kind = Some(0);
        link
    });
    report.cash = None;
    let report = report.clone();
    for wrapped in [false, true] {
        let targets = crate::locator::Assets::citizen_link_input_targets(&report, wrapped).unwrap();
        assert_eq!(targets.len(), 2);
        for target in &targets {
            assert_eq!(target.bounds[3] - target.bounds[1], {
                let row = crate::locator::report_text::Layout {
                    bounds: [0., 0., 40., 40.],
                }
                .heading(0);
                row[3] - row[1]
            });
        }
        state.panel = Some(Panel {
            report: report.clone(),
            scroll: 0,
            prepared: Default::default(),
            targets: targets.clone(),
        });
        for target in &targets {
            let [l, t, r, b] = target.bounds;
            assert_eq!(l, 30.);
            assert_eq!(r, if wrapped { 94. } else { 229. });
            for offset in [1., 2.] {
                let inert = Some([
                    l + 1.,
                    t - offset * crate::locator::report_text::ROW_PITCH + 1.,
                ]);
                assert_eq!(state.link_mouse(Left, inert, true), (false, None));
                assert_eq!(state.link_mouse(Left, inert, false), (false, None));
            }
            for x in [l + 0.25, r - 0.25] {
                let edge = Some([x, t + 1.]);
                assert_eq!(state.link_mouse(Left, edge, true), (true, None));
                assert_eq!(
                    state.link_mouse(Left, edge, false),
                    (true, Some(target.link.clone()))
                );
            }
            let value = Some([l + 1., b - 1.]);
            assert_eq!(state.link_mouse(Left, value, true), (true, None));
            assert_eq!(
                state.link_mouse(Left, value, false),
                (true, Some(target.link.clone()))
            );
            assert_eq!(state.link_mouse(Left, value, true), (true, None));
            assert_eq!(
                state.link_mouse(Left, Some([l + 1., b]), false),
                (true, None)
            );
        }
    }
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented resident data through actual Intro dispatch"]
fn resident_live_intro_wheel_and_information_button_preserve_inspection() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            use super::super::{Assets, Paths, city_click_pointer_tests};
            use winit::event::MouseButton;
            let scratch = openmt2001::fixtures::ScratchDirectory::new("RESIDENT_LIVE_INPUT");
            let path = openmt2001::fixtures::path;
            let assets = Assets::load(Paths {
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
            let mut intro = city_click_pointer_tests::input_host(assets, &scratch.0);
            let (_pool, state) = linked_panel();
            let mut view = input_view();
            view.citizen = state;
            view.camera_epoch = Some(epoch());
            let (sender, _requests) = mpsc::channel();
            view._fresh_session = Some(sender);
            view.selected = None;
            view.details_visible = false;
            view.toolbar_bounds = [
                [10., 20., 30., 40.],
                [10., 50., 30., 70.],
                [10., 80., 30., 100.],
            ];
            let (sound, _mixer) = crate::gameplay_sound::Player::routing_test_fixture();
            view.gameplay_sound_player = sound;
            intro.inspection = Some(*view);
            intro.menu = Some(crate::menu::Menu::routing_test_fixture(&scratch.0));
            for expanded in [false, true] {
                intro.inspection.as_mut().unwrap().details_visible = expanded;
                for point in [[140., 220.], [920., 600.], [40., 60.]] {
                    intro.inspection_cursor(point, [1280, 960]);
                    for delta in [-7, 5] {
                        intro.inspection_scroll(delta);
                        let view = intro.inspection.as_ref().unwrap();
                        assert_eq!(view.citizen.scroll, 0);
                        assert!(view.citizen.active.is_some());
                        assert_eq!(view.details_visible, expanded);
                    }
                }
            }
            intro.inspection.as_mut().unwrap().details_visible = false;
            intro.inspection_cursor([40., 60.], [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, true);
            assert!(!intro.inspection.as_ref().unwrap().details_visible);
            intro.inspection_mouse(MouseButton::Left, false);
            let view = intro.inspection.as_ref().unwrap();
            assert!(view.details_visible);
            assert!(view.citizen.active.is_some());
            assert!(view.selected.is_none());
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
fn resident_information_refreshes_on_release_even_when_already_expanded() {
    use winit::event::MouseButton::Left;
    let scratch = openmt2001::fixtures::ScratchDirectory::new("RESIDENT_INFO_REFRESH");
    let menu = crate::menu::Menu::panel_admission_test_fixture(&scratch.0);
    let (_pool, state) = linked_panel();
    let mut view = input_view();
    view.citizen = state;
    view.camera_epoch = Some(epoch());
    view.citizen.last_query = Some(Instant::now());
    view.selected = None;
    view.toolbar_bounds = [
        [10., 20., 30., 40.],
        [10., 50., 30., 70.],
        [10., 80., 30., 100.],
    ];
    view.pointer = Some([40, 60]);
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    for expanded in [false, true] {
        view.details_visible = expanded;
        view.citizen.scroll = 3;
        let active = view.citizen.active.as_ref().unwrap();
        let prior = active.prior.raw;
        let follow = (
            active.first_person,
            active.snapshot.follow.position,
            active.snapshot.follow.heading,
            active.snapshot.follow.local_xz,
            active.snapshot.follow.category_xz,
        );
        let mut changed = active.snapshot.report.clone();
        changed.cash = Some(if expanded { 731. } else { 529. });
        changed.activity = if expanded { 19 } else { 23 };
        view.ordinary_toolbar_mouse(&menu, &[], Left, true);
        assert!(requests.try_recv().is_err(), "press does not refresh");
        view.ordinary_toolbar_mouse(&menu, &[], Left, false);
        assert!(view.details_visible);
        let FreshRequest::ResidentReport { query, reply } = requests.try_recv().unwrap() else {
            panic!("Info must request its own immediate report sample");
        };
        assert_eq!(
            query.binding,
            view.citizen.active.as_ref().unwrap().snapshot.binding
        );
        reply.send(Ok(changed.clone())).unwrap();
        view.poll_citizen().unwrap();
        let active = view.citizen.active.as_ref().unwrap();
        assert_eq!(active.snapshot.report, changed);
        assert_eq!(active.prior.raw, prior);
        assert_eq!(
            (
                active.first_person,
                active.snapshot.follow.position,
                active.snapshot.follow.heading,
                active.snapshot.follow.local_xz,
                active.snapshot.follow.category_xz
            ),
            follow
        );
        assert_eq!(view.citizen.scroll, 0);
        assert!(view.citizen.panel.is_none());
        assert!(matches!(
            requests.try_recv(),
            Ok(FreshRequest::WatchResidentReport(_))
        ));
        assert!(
            requests.try_recv().is_err(),
            "refresh never restarts resident selection"
        );
    }
    assert!(view.save_dialog.message.is_none());
}

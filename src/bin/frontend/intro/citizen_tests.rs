use super::*;

// Mint real World epochs from synthetic geometry; no saved files or window.
fn epoch() -> openmt2001::level_startup::SourceEpoch {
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
        .follow_citizen(&active.snapshot, active.first_person, &assets, 1.)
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

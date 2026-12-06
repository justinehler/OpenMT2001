//! A followed resident (G) hands the selection to the next thing the player
//! picks, and a letter typed into a name box never reaches the G hotkey.
//! Invented blocks and residents; no original assets, no window.
use super::*;
use camera_producer::{Controls, Initial, Producer, new_process_owner};
use winit::keyboard::{KeyCode, PhysicalKey};

fn blocks() -> Vec<openmt2001::board::Block> {
    [(0, -100.), (7, 100.)]
        .into_iter()
        .map(|(id, x)| openmt2001::board::Block {
            id,
            name: format!("Trial Property {id}"),
            text_id: 0,
            kind: 0,
            center: [x, 0.],
            size: [80.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        })
        .collect()
}

/// A city view with a camera producer and a resident that G just selected and
/// follows, as `poll_citizen` leaves it.
fn followed_resident() -> (Box<Inspection>, mpsc::Receiver<FreshRequest>) {
    let epoch = citizen::tests::epoch();
    let (camera, controls) = fresh_city_camera();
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
    let (_pool, snapshot) = citizen::snapshot_fixture();
    let selection = producer.select_citizen(&snapshot, false).unwrap();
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
    view.camera_epoch = Some(epoch);
    view.citizen.select(
        snapshot,
        false,
        citizen::Return {
            controls: fresh,
            raw: before,
            selection,
            details: false,
        },
    );
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    (view, requests)
}

#[test]
fn minimap_block_pick_replaces_a_followed_resident() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (mut view, _requests) = followed_resident();
            let selection = crate::selection::Assets::descriptor_test_assets(blocks(), [0; 116]);
            assert!(view.citizen.active.is_some());
            assert!(resident_camera_follows(&view));
            // The service function a held minimap pick on block 7 runs (43d130).
            view.apply_navigator_input(7, Default::default(), vec![], &selection)
                .unwrap();
            assert!(
                view.citizen.active.is_none(),
                "the block pick must replace the resident selection and its panel"
            );
            assert!(
                view.citizen.following().is_none(),
                "no follow target is kept for the stale resident"
            );
            assert!(!resident_camera_follows(&view));
            assert_eq!(
                view.camera_producer.as_ref().unwrap().kind(),
                12,
                "the camera went to the block"
            );
            // The same pick again is a no-op on the selection, not a revival.
            view.apply_navigator_input(7, Default::default(), vec![], &selection)
                .unwrap();
            assert!(view.citizen.active.is_none());
        })
        .unwrap()
        .join()
        .unwrap();
}

fn resident_camera_follows(view: &Inspection) -> bool {
    view.citizen.following().is_some() && view.resident_camera_runs()
}

#[test]
fn the_info_icon_alone_keeps_the_followed_resident() {
    // The original keeps the resident panel for the Info icon (a report toggle).
    let (view, _requests) = followed_resident();
    assert!(view.citizen.active.is_some());
    assert!(view.resident_camera_runs());
}

fn key(code: KeyCode) -> process_frontend::PhysicalSample {
    process_frontend::PhysicalSample::Key {
        key: PhysicalKey::Code(code),
        down: true,
        repeat: false,
    }
}

/// The gate the live key route (apply_camera_shortcut) hands to the G hotkey.
fn g_pressed(view: &Inspection) -> Option<camera_keys::Action> {
    camera_keys::Input::default().sample(
        key(KeyCode::KeyG),
        camera_keys::Gates {
            active: true,
            resident_cycle: camera_live::flight::resident_cycle_view_gate(view),
            ..Default::default()
        },
    )
}

#[test]
fn letters_typed_into_the_save_name_box_do_not_follow_a_resident() {
    let (mut view, _requests) = followed_resident();
    assert_eq!(g_pressed(&view), Some(camera_keys::Action::NextResident));
    // Options > Save Game > Save As: the dialog and its name box are up.
    view.save_dialog.visible = true;
    assert!(view.save_visible());
    assert_eq!(g_pressed(&view), None, "G typed into the Save As name box");
    view.save_dialog.visible = false;
    assert_eq!(g_pressed(&view), Some(camera_keys::Action::NextResident));
    // The pause menu, the statistics page and Settings are mode 4 as well.
    view.stats_requested = true;
    assert_eq!(g_pressed(&view), None);
    view.stats_requested = false;
    view.game_options.open = true;
    assert_eq!(g_pressed(&view), None);
    view.game_options.open = false;
    // Planner/adjustment style panels keep G (they leave the mode alone).
    assert_eq!(g_pressed(&view), Some(camera_keys::Action::NextResident));
}

#[test]
fn a_click_in_the_city_replaces_a_followed_resident() {
    // Block clicks reach queue_camera_event_with_picks, which retires the
    // resident before the camera turn is queued.
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (mut view, requests) = followed_resident();
            let selection = crate::selection::Assets::descriptor_test_assets(blocks(), [0; 116]);
            let hit = crate::selection::Hit {
                category: 1,
                building: None,
            };
            view.queue_camera_event(
                camera_producer::Event::Block {
                    category: selection.blocks[hit.category].id as u32,
                    selected: hit,
                    origin: camera_producer::BlockOrigin::Selection,
                },
                None,
                None,
                false,
            )
            .unwrap();
            assert!(view.citizen.active.is_none());
            assert!(matches!(
                requests.try_recv().unwrap(),
                FreshRequest::CameraTurn { .. }
            ));
        })
        .unwrap()
        .join()
        .unwrap();
}

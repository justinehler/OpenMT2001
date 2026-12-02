use super::super::camera_producer::{Controls, Core};
use super::*;
use openmt2001::camera::BlockCameraInertia;

fn state() -> (Core, View, crate::selection::Assets) {
    let mut core = Core::new(super::super::camera_producer::new_process_owner().unwrap());
    let (mut camera, controls) = super::super::fresh_city_camera();
    camera.eye = [123., 178., 94.];
    camera.target = [7., 8., 9.];
    core.project(camera).unwrap();
    let view = View {
        active: Controls {
            camera,
            controls,
            inertia: BlockCameraInertia::new(camera.eye, camera.target),
            saved: true,
            building: false,
            building_angle: 0.,
            selected: None,
        },
        normal_return: None,
        strategic: false,
    };
    (
        core,
        view,
        crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]),
    )
}

#[test]
fn interim_mode_applies_once_and_live_compass_returns_to_saved_camera() {
    let (mut core, mut view, assets) = state();
    let before = core.capture();
    let mut pending = Pending::new(values::STRATEGIC, 17);
    let mut calls = 0;
    let camera = crate::navigation::strategic_camera(view.active.camera.vertical_fov);
    pending
        .apply_once(view.strategic, || {
            calls += 1;
            core.event(
                &mut view,
                Event::Compass { strategic: camera },
                Resolved::Local,
                &assets,
            )
        })
        .unwrap();
    assert!(view.strategic);
    assert_eq!(core.capture().records()[1], before.records()[0]);
    // Even a subsequent player change must not replay the saved mode.
    core.event(
        &mut view,
        Event::Compass { strategic: camera },
        Resolved::Local,
        &assets,
    )
    .unwrap();
    assert!(!view.strategic);
    assert_eq!(core.capture().records()[0], before.records()[0]);
    pending
        .apply_once(false, || {
            calls += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(calls, 1);
}

#[test]
fn interim_normal_and_already_strategic_preserve_saved_pose() {
    for (mode, strategic) in [(values::CITY, false), (values::STRATEGIC, true)] {
        Pending::new(mode, 17)
            .apply_once(strategic, || panic!("matching saved view must not move"))
            .unwrap();
    }
}

#[test]
fn interim_invalid_mode_and_absent_human_are_ignored() {
    for (mode, player) in [
        (999, 17),
        (u32::MAX, 17),
        (values::STRATEGIC, 0),
        (values::CITY, 0),
    ] {
        Pending::new(mode, player)
            .apply_once(mode == values::CITY, || panic!("ignored mode changed view"))
            .unwrap();
    }
}

#[test]
fn interim_failed_handoff_is_not_replayed() {
    let mut pending = Pending::new(values::STRATEGIC, 17);
    assert!(
        pending
            .apply_once(false, || Err("invented refusal".into()))
            .is_err()
    );
    pending
        .apply_once(false, || panic!("failed handoff replayed"))
        .unwrap();
}

fn save(timing: [u32; 6]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (tag, words) in [(0x200u32, vec![0u32; 5]), (0x400, timing.to_vec())] {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(((words.len() * 4) as u32).to_le_bytes());
        for word in words {
            bytes.extend(word.to_le_bytes());
        }
    }
    bytes.extend(u32::MAX.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes
}

#[test]
fn interim_native_auction_refused_before_camera_or_world_restore() {
    for (mode, logic) in [
        (values::AUCTION_INTERFACE, 0),
        (values::CITY, values::AUCTION_LOGIC),
    ] {
        let bytes = save([0, 0, 0, 0, mode, logic]);
        let parsed = openmt2001::save::SaveFile::parse(&bytes).unwrap();
        assert_eq!(
            validate_save(&parsed),
            Err(crate::load::Failure::UnsupportedAuction)
        );
    }
    let bytes = save([0, 0, 0, 0, values::STRATEGIC, 0]);
    validate_save(&openmt2001::save::SaveFile::parse(&bytes).unwrap()).unwrap();
}

#[test]
fn interim_engine_auction_keeps_existing_continuation_route() {
    let mut bytes = save([0, 0, 0, 0, values::AUCTION_INTERFACE, values::AUCTION_LOGIC]);
    openmt2001::save::extension::append(&mut bytes, &[]).unwrap();
    validate_save(&openmt2001::save::SaveFile::parse(&bytes).unwrap()).unwrap();
}

#[test]
fn interim_auction_preflight_covers_the_visible_camera_kind_refusal() {
    let mut owner = super::super::camera_producer::new_process_owner().unwrap();
    owner.initialize_auction().unwrap();
    let (_, view, _) = state();
    // This is the same attachment called by receive_loading. Auction cameras
    // cannot be attached as ordinary city controls; the early typed refusal
    // prevents this later failure from abandoning a loaded world.
    let result =
        super::super::camera_producer::Initial::prepare(Some(owner.capture()), None, view.active);
    let error = match result {
        Err(error) => error,
        Ok(_) => panic!("auction attached as city"),
    };
    assert!(
        error.contains("no supported legacy return/control projection"),
        "{error}"
    );
}

#[test]
fn interim_engine_metadata_does_not_replay_stale_native_timing() {
    let mut bytes = save([0, 0, 0, 0, values::CITY, 0]);
    openmt2001::save::extension::append(&mut bytes, &[]).unwrap();
    let parsed = openmt2001::save::SaveFile::parse(&bytes).unwrap();
    Pending::from_save(&parsed, 17)
        .unwrap()
        .apply_once(true, || panic!("engine metadata overridden"))
        .unwrap();
}

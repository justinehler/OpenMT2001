//! One refused camera commit costs that commit, not the game.
use super::*;
use crate::save_menu::{Target, camera_source};
use openmt2001::fixtures::ScratchDirectory;

fn native(cash: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0x2000u32, 16, 7, 12, cash, 3, u32::MAX, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}
fn kind(capture: Capture) -> u32 {
    u32::from_le_bytes(capture.records()[0][..4].try_into().unwrap())
}
fn view_in_strategic_view(
    publisher: camera_source::Publisher,
) -> (Inspection, camera_producer::Initial) {
    let mut view = camera_live::host_primary_containing_tests::inspection_products(
        openmt2001::render_scene::Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    );
    let initial =
        camera_producer::Initial::prepare(None, Some(0), camera_producer::Controls::read(&view))
            .unwrap();
    let mut parked = Some(camera_producer::new_process_owner().unwrap());
    let mut producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
    let entered = producer
        .navigate(
            initial.active,
            None,
            crate::navigation::strategic_camera(0.),
        )
        .unwrap();
    entered.active.put(&mut view);
    view.strategic = entered.strategic;
    view.camera_producer = Some(producer);
    (view, initial)
}

/// Raw kind 16 under Strategic View without the room open: the combination
/// the original never produces and the producer refuses.
fn inject_room_camera_without_room(view: &mut Inspection) {
    let producer = view.camera_producer.as_mut().unwrap();
    let mut rows = producer.capture().into_records();
    rows[0][..4].copy_from_slice(&16u32.to_le_bytes());
    producer.core.owner.restore(Capture::from_records(rows));
    assert!(!producer.core.room_open());
}
fn put_back_strategic_kind(view: &mut Inspection) {
    let producer = view.camera_producer.as_mut().unwrap();
    let mut rows = producer.capture().into_records();
    rows[0][..4].copy_from_slice(&4u32.to_le_bytes());
    producer.core.owner.restore(Capture::from_records(rows));
}

#[test]
fn a_refused_commit_keeps_the_previous_camera_and_the_game_goes_on() {
    let (publisher, reader) = camera_source::routing_test_fixture();
    let (mut view, _) = view_in_strategic_view(publisher);
    view.commit_camera();
    let before = reader.read_serial(0).unwrap();
    assert_eq!((before.interface_mode(), kind(before.capture())), (3, 4));

    // The UI moves the camera while the raw pair disagrees with the mode.
    inject_room_camera_without_room(&mut view);
    let mut moved = view.camera;
    moved.eye[0] += 25.;
    view.camera = moved;
    view.commit_camera();
    view.commit_camera();

    let producer = view.camera_producer.as_mut().unwrap();
    assert_eq!(producer.error(), None, "nothing is latched");
    assert!(
        view.save_dialog.message.is_none(),
        "the player is not told of a failed save: {:?}",
        view.save_dialog.message
    );
    // The same refusal, asked directly: a rejection, not a failure.
    assert!(matches!(
        producer.commit(moved, 3),
        Err(CommitError::Refused(error)) if error.contains("normalization refused")
    ));
    assert_eq!(producer.error(), None);
    // The published cut is still the previous camera.
    let after = reader.read_serial(0).unwrap();
    assert_eq!(
        after.capture().records()[0][..4],
        before.capture().records()[0][..4]
    );
    assert_ne!(
        kind(producer.capture()),
        4,
        "the injected raw kind is still there"
    );
    assert_eq!(after.interface_mode(), 3);
    assert_eq!(after.capture(), before.capture());

    // The next valid commit goes through and publishes the moved camera.
    put_back_strategic_kind(&mut view);
    view.commit_camera();
    let producer = view.camera_producer.as_ref().unwrap();
    assert_eq!(producer.error(), None);
    let published = reader.read_serial(0).unwrap();
    assert_ne!(published.capture(), before.capture());
    let eye =
        |capture: Capture| f32::from_le_bytes(capture.records()[0][0x4c..0x50].try_into().unwrap());
    assert_eq!(eye(published.capture()), moved.eye[0]);

    // Manual save and autosave read and publish the same source as before.
    let scratch = ScratchDirectory::new("COMMIT_REFUSAL_SAVES");
    let root = scratch.0.join("profile");
    let snapshot = reader.read_serial(0).unwrap();
    let manual = openmt2001::save_menu::write_target_from_snapshot(
        &root,
        &Target::NewName("After refusal".into()),
        &native(5),
        &reader,
        &snapshot,
    )
    .unwrap();
    assert!(manual.is_file());
    let prepared = openmt2001::save_menu::PreparedAutosave::prepare(&root).unwrap();
    let auto = prepared
        .publish_from_snapshot(native(6), &reader, &reader.read_serial(0).unwrap())
        .unwrap();
    assert!(auto.is_file());
    view.camera_producer.take().unwrap().retire().1.unwrap();
}

/// A dead source is not a refusal: it stays fatal and latched.
#[test]
fn a_broken_source_still_latches_the_producer() {
    let (publisher, _reader) = camera_source::routing_test_fixture();
    let (mut view, _) = view_in_strategic_view(publisher);
    view.commit_camera();
    let producer = view.camera_producer.as_mut().unwrap();
    producer.publisher.retire().unwrap();
    let camera = view.camera;
    let producer = view.camera_producer.as_mut().unwrap();
    assert!(matches!(
        producer.commit(camera, 3),
        Err(CommitError::Broken(_))
    ));
    assert!(producer.error().is_some());
    // Every later commit keeps failing as broken, not as refused.
    assert!(matches!(
        producer.commit(camera, 0),
        Err(CommitError::Broken(_))
    ));
    view.commit_camera();
    assert!(view.save_dialog.message.is_some(), "the player is told");
}

/// A pose that is not finite is refused before any raw word is written.
#[test]
fn a_nonfinite_pose_is_refused_without_touching_the_pair() {
    let (publisher, reader) = camera_source::routing_test_fixture();
    let (mut view, _) = view_in_strategic_view(publisher);
    view.commit_camera();
    let producer = view.camera_producer.as_mut().unwrap();
    let before = (producer.capture(), reader.read_serial(0).unwrap().capture());
    let mut bad = view.camera;
    bad.eye[1] = f32::NAN;
    let producer = view.camera_producer.as_mut().unwrap();
    assert!(matches!(
        producer.commit(bad, 3),
        Err(CommitError::Refused(_))
    ));
    assert_eq!(producer.error(), None);
    assert_eq!(
        (producer.capture(), reader.read_serial(0).unwrap().capture()),
        before
    );
}

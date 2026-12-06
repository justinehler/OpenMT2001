//! Actual session worker, private supplied inputs, CPU only: a click queued
//! behind scene requests is answered before them (request_order.rs).
use super::*;
use std::time::Duration;

use openmt2001::fixtures::ScratchDirectory;

#[test]
#[ignore = "requires private original assets/scripts and explicit disk scratch; actual CPU worker"]
fn options_is_acknowledged_before_queued_scene_requests() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let inputs = focus_worker_tests::inputs(scratch.0.join("profiles"));
    let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
    let catalog =
        crate::campaign_store::load_catalog(&image, inputs.maps.parent().unwrap()).unwrap();
    let setup = crate::singleplayer::Setup {
        preview: crate::singleplayer::Preview::Scenario(200003),
        difficulty: crate::singleplayer::Difficulty::Easy,
        character_index: 2,
        profile_name: "Request order".into(),
        catalog,
        profile_path: crate::campaign_store::profile_path(
            &inputs.profile_root,
            "Request order".as_bytes(),
        ),
    };
    let (camera, _) = fresh_city_camera();
    let (tx, rx) = mpsc::channel();
    let source = Arc::clone(&inputs);
    let worker = std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            source.session_worker_with_focus(WorkerStart::Fresh(setup), camera, tx, None, false)
        })
        .unwrap();
    let loaded = rx.recv_timeout(Duration::from_secs(60)).unwrap().unwrap();
    let sender = loaded.fresh_session.as_ref().unwrap().clone();
    for round in 0..3 {
        // Keep the worker busy with a snapshot, then queue more scene work and
        // finally the click, as the window does while a build is on screen.
        let mut snapshots = Vec::new();
        for _ in 0..6 {
            let (reply, answer) = mpsc::channel();
            sender
                .send(FreshRequest::Inspect { camera, reply })
                .unwrap();
            snapshots.push(answer);
        }
        let (reply, vehicles) = mpsc::channel();
        sender.send(FreshRequest::Vehicles { reply }).unwrap();
        let (reply, residents) = mpsc::channel();
        sender.send(FreshRequest::Residents { reply }).unwrap();
        let (reply, transport) = mpsc::channel();
        sender.send(FreshRequest::Transport { reply }).unwrap();
        let (reply, opened) = mpsc::channel();
        let sent = Instant::now();
        sender
            .send(FreshRequest::Options { open: true, reply })
            .unwrap();
        opened
            .recv_timeout(Duration::from_secs(60))
            .unwrap()
            .unwrap();
        let ack = sent.elapsed();
        let last = snapshots.pop().unwrap();
        let last_done = last.recv_timeout(Duration::from_secs(120));
        let finished = sent.elapsed();
        eprintln!(
            "ORDER round={round} options_ack={ack:?} last_queued_snapshot_done={finished:?} (ok={})",
            last_done.is_ok()
        );
        assert!(
            ack < finished,
            "Options answered {ack:?}, queued scene work finished {finished:?}"
        );
        for answer in snapshots {
            let _ = answer.recv_timeout(Duration::from_secs(60));
        }
        let _ = vehicles.recv_timeout(Duration::from_secs(60));
        let _ = residents.recv_timeout(Duration::from_secs(60));
        let _ = transport.recv_timeout(Duration::from_secs(60));
        let (reply, closed) = mpsc::channel();
        sender
            .send(FreshRequest::Options { open: false, reply })
            .unwrap();
        closed
            .recv_timeout(Duration::from_secs(60))
            .unwrap()
            .unwrap();
    }
    drop(sender);
    drop(loaded);
    let _ = worker.join();
}

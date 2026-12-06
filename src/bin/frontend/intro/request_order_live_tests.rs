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
        // Every reply is timed by its own thread: the order they complete in
        // is the order the worker served them.
        let started = Instant::now();
        let (done, completions) = mpsc::channel::<(&'static str, Duration)>();
        let mut waiters = Vec::new();
        let mut watch = |name: &'static str, answer: mpsc::Receiver<()>| {
            let done = done.clone();
            waiters.push(std::thread::spawn(move || {
                let _ = answer.recv_timeout(Duration::from_secs(120));
                let _ = done.send((name, started.elapsed()));
            }));
        };
        // The worker replies with different types; forward each into a unit receiver.
        macro_rules! forward {
            ($name:expr, $rx:expr) => {{
                let rx = $rx;
                let (unit, wait) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = rx.recv_timeout(Duration::from_secs(120));
                    let _ = unit.send(());
                });
                watch($name, wait);
            }};
        }
        for _ in 0..6 {
            let (reply, answer) = mpsc::channel();
            sender
                .send(FreshRequest::Inspect { camera, reply })
                .unwrap();
            forward!("inspect", answer);
        }
        let (reply, answer) = mpsc::channel();
        sender.send(FreshRequest::Vehicles { reply }).unwrap();
        forward!("vehicles", answer);
        let (reply, answer) = mpsc::channel();
        sender.send(FreshRequest::Residents { reply }).unwrap();
        forward!("residents", answer);
        let (reply, answer) = mpsc::channel();
        sender.send(FreshRequest::Transport { reply }).unwrap();
        forward!("transport", answer);
        let (reply, answer) = mpsc::channel();
        sender
            .send(FreshRequest::Options { open: true, reply })
            .unwrap();
        forward!("OPTIONS", answer);
        drop(done);
        let mut order = Vec::new();
        while let Ok(event) = completions.recv_timeout(Duration::from_secs(150)) {
            order.push(event);
        }
        for waiter in waiters {
            let _ = waiter.join();
        }
        eprintln!("ORDER round={round}: {order:?}");
        let options = order
            .iter()
            .position(|(name, _)| *name == "OPTIONS")
            .unwrap();
        let last_scene = order
            .iter()
            .rposition(|(name, _)| *name != "OPTIONS")
            .unwrap();
        assert!(
            options < last_scene,
            "Options was answered after all queued scene work: {order:?}"
        );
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

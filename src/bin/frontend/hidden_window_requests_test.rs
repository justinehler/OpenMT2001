/// A hidden window may get no redraw. The event loop's own turns must still
/// answer everything the simulation worker blocks on during an auction, and
/// entering and leaving the room must still cut and restore the camera.
#[test]
#[ignore = "requires X11/GPU, supplied original assets/SAVE_ONE, ffmpeg and OPENMT2001_TOOLBAR_RIGHT_TEST_ROOT"]
#[allow(deprecated)]
fn auction_requests_are_answered_without_a_redraw() {
    use openmt2001::audio_requests::{auction as voice, era, gameplay};
    use openmt2001::render_requests::auction as scene;
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("TOOLBAR_RIGHT_TEST_ROOT");
            let root = scratch.0.clone();
            let save = openmt2001::fixtures::path("SAVE_ONE");
            let exe = openmt2001::fixtures::path("EXE");
            let params = openmt2001::fixtures::path("PARAMETERS");
            let directory = openmt2001::fixtures::path("ARCHIVE_DIR");
            let profiles = root.join("profiles");
            let mut builder = EventLoop::builder();
            builder.with_x11().with_any_thread(true);
            let event_loop = builder.build().unwrap();
            let window = Arc::new(
                event_loop
                    .create_window(
                        Window::default_attributes()
                            .with_visible(false)
                            .with_inner_size(winit::dpi::PhysicalSize::new(1280, 960)),
                    )
                    .unwrap(),
            );
            let presenter = pollster::block_on(Presenter::new(window)).unwrap();
            let assets = Assets::load(Paths {
                offline_seed: Some(0),
                compatibility: crate::compatibility::Mode::Modern,
                installer: params.parent().unwrap().parent().unwrap().to_path_buf(),
                ffmpeg: PathBuf::from(
                    std::env::var("OPENMT2001_FFMPEG").unwrap_or_else(|_| "ffmpeg".into()),
                ),
                scene: directory.parent().unwrap().to_path_buf(),
                executable: exe.clone(),
                map: openmt2001::fixtures::path("MAP"),
                quality: Some("low".into()),
                language: exe
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("US/language/usa"),
                profile_root: profiles.join("profiles"),
                save_root: profiles.join("saves"),
            })
            .unwrap();
            let mut intro = Intro::new(
                &presenter,
                assets,
                None,
                &crate::render_settings::RenderSettings::original(),
            )
            .unwrap();
            intro.open_menu();
            install_snapshot(&mut intro, &presenter, &save, false);

            // A preview has no camera owner; attach the one a live city uses.
            let (camera, controls) = fresh_city_camera();
            let (loaded, session) = intro
                .assets
                .inputs
                .saved_preview(&save, camera, &mut SnapshotCache::default())
                .unwrap();
            let (publisher, _reader) =
                openmt2001::save_menu::camera_source::channel(session.world.topology.epoch());
            let initial = camera_producer::Initial::from_loaded(
                &loaded,
                camera_producer::Controls {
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
            let producer =
                camera_producer::Producer::attach(&mut intro.camera_parked, publisher, &initial)
                    .unwrap();
            let view = intro.inspection.as_mut().unwrap();
            initial.active.put(view);
            view.camera_producer = Some(producer);
            let city = (view.camera.eye, view.camera.target);
            let city_kind = view.camera_producer.as_ref().unwrap().kind();

            // Stand in for the simulation worker's ends of the request channels.
            let (scene_sender, scene_requests) = mpsc::channel();
            let (voice_sender, voice_requests) = mpsc::channel();
            let (sound_sender, sound_requests) = mpsc::channel();
            let (era_sender, era_requests) = mpsc::channel();
            let view = intro.inspection.as_mut().unwrap();
            view.auction_requests = Some(scene_requests);
            view.auction_audio_requests = Some(voice_requests);
            view.gameplay_sound_requests = Some(sound_requests);
            view.era_audio_requests = Some(era_requests);

            let (progress, steps) = mpsc::channel();
            let (resume, resumed) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                let scene_sender = Some(scene_sender);
                let voice_sender = Some(voice_sender);
                let sound_sender = Some(sound_sender);
                let (_actors, actor_events) = mpsc::channel();
                let prepare = scene::Operation::Prepare {
                    characters: vec![0, 1],
                    actor_events,
                };
                scene::request(&scene_sender, prepare).unwrap();
                progress.send("room prepared").unwrap();
                scene::request(&scene_sender, scene::Operation::Activate).unwrap();
                progress.send("room activated").unwrap();
                resumed.recv().unwrap();
                let _ = gameplay::request(&sound_sender, gameplay::Operation::AuctionAmbientCreate);
                progress.send("ambient sound answered").unwrap();
                let _ = voice::request(
                    &voice_sender,
                    voice::Operation::Create(voice::Kind::Announcement),
                );
                progress.send("announcement answered").unwrap();
                let _ = era::request(&Some(era_sender), era::Operation::BeforeSixCreate);
                progress.send("music request answered").unwrap();
                scene::request(&scene_sender, scene::Operation::Restore).unwrap();
                progress.send("room restored").unwrap();
            });
            // Event-loop turns only: never `draw` again.
            let deadline = Instant::now() + std::time::Duration::from_secs(60);
            let mut done = Vec::new();
            while !worker.is_finished() && Instant::now() < deadline {
                intro.service_worker_requests().unwrap();
                for step in steps.try_iter() {
                    if step == "room activated" {
                        let view = intro.inspection.as_ref().unwrap();
                        let room = crate::auction_scene::initial_camera();
                        let eye = view.camera.eye;
                        assert!(
                            (0..3).all(|i| (eye[i] - room.eye[i]).abs() < 0.001),
                            "camera not cut to the room: {eye:?}"
                        );
                        resume.send(()).unwrap();
                    }
                    done.push(step);
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            done.extend(steps.try_iter());
            assert_eq!(
                done.last(),
                Some(&"room restored"),
                "worker stalled after {done:?}"
            );
            worker.join().unwrap();
            let view = intro.inspection.as_ref().unwrap();
            assert!(view.auction.scene.is_none());
            assert_eq!(view.camera_producer.as_ref().unwrap().kind(), city_kind);
            for (actual, expected) in [view.camera.eye, view.camera.target]
                .into_iter()
                .zip([city.0, city.1])
            {
                assert!(
                    (0..3).all(|i| (actual[i] - expected[i]).abs() < 0.001),
                    "city camera not restored: {actual:?} != {expected:?}"
                );
            }
            drop(intro);
            let _ = fs::remove_dir_all(profiles);
        })
        .unwrap()
        .join()
        .unwrap();
}

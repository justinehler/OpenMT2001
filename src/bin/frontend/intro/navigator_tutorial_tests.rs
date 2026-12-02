//! Tutorial minimap regression through the window's cursor and button entry.
use super::*;
use std::time::Duration;
use winit::event::MouseButton;

fn status(intro: &mut Intro, sender: &mpsc::Sender<FreshRequest>) -> crate::live_host::Status {
    let (reply, answer) = mpsc::channel();
    sender
        .send(FreshRequest::Status {
            camera: intro.inspection.as_ref().unwrap().camera.eye,
            reply,
        })
        .unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        intro.service_camera_turns();
        if let Ok(status) = answer.try_recv() {
            assert!(status.failure.is_none(), "{:?}", status.failure);
            return status;
        }
        assert!(Instant::now() < until, "navigator worker status missing");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[ignore = "requires supplied 1.0 installed content and offscreen renderer"]
fn original_tutorial_one_minimap_window_press_v10() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("NAVIGATOR_WINDOW");
            let path = openmt2001::fixtures::path;
            let root = path("OLDER_CONTENT_V10_ROOT");
            let mut source = camera_producer_live_tests::inputs(scratch.0.join("worker-profiles"));
            let inputs = Arc::get_mut(&mut source).unwrap();
            inputs.executable = fs::read(path("EXE_10")).unwrap();
            inputs.game_data = test_game_data(&inputs.executable);
            inputs.installer = root.clone();
            inputs.maps = root.join("scripts/MAPS");
            inputs.language = root.join("US/language/usa");
            let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
            inputs.style = crate::block_sidewalk_labels::load_style(&image, &root).unwrap();
            inputs.character_names =
                crate::fresh_city::character_names(&image, &inputs.language).unwrap();
            let assets = Assets::load(Paths {
                compatibility: crate::compatibility::Mode::Modern,
                installer: root,
                ffmpeg: openmt2001::fixtures::ffmpeg(),
                scene: path("ARCHIVE_DIR").parent().unwrap().to_path_buf(),
                executable: path("EXE_10"),
                map: inputs.maps.join("intromap.lua"),
                quality: Some("low".into()),
                language: inputs.language.clone(),
                profile_root: scratch.0.join("profiles"),
                save_root: scratch.0.join("saves"),
            })
            .unwrap();
            let mut intro = city_click_pointer_tests::input_host(assets, &scratch.0);
            intro.camera_parked = Some(camera_producer::new_process_owner().unwrap());
            intro.open_menu();
            let mut launch = camera_producer_live_tests::setup(&source);
            launch.preview = crate::singleplayer::Preview::Scenario(100000);
            let (camera, controls) = fresh_city_camera();
            let fixture_inputs = source.clone();
            let (tx, rx) = mpsc::channel();
            let worker = std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn(move || {
                    source.session_worker_with_sources(
                        WorkerStart::Fresh(launch),
                        camera,
                        tx,
                        None,
                        false,
                        true,
                    );
                })
                .unwrap();
            let mut loaded = rx.recv_timeout(Duration::from_secs(120)).unwrap().unwrap();
            let sender = loaded.fresh_session.as_ref().unwrap().clone();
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
            let publisher = loaded.camera_publisher.take().unwrap();
            let mut view = Inspection::camera_refresh_test_fixture(
                &fixture_inputs,
                loaded.scene,
                &intro.assets.navigation,
            );
            view.camera_ui = None;
            view.block_information = loaded.block_information;
            view.comparison = loaded.comparison.map(crate::comparison::View::new);
            view.toolbar_bounds = intro
                .menu
                .as_ref()
                .unwrap()
                .locator_assets()
                .ordinary_toolbar_bounds();
            view.navigator_bounds = intro.assets.navigator.bounds;
            view.navigator_input = loaded.navigator_input;
            view.camera_epoch = loaded.camera_epoch;
            view.camera_producer = Some(
                camera_producer::Producer::attach(&mut intro.camera_parked, publisher, &initial)
                    .unwrap(),
            );
            initial.active.put(&mut view);
            view._fresh_session = loaded.fresh_session;
            view.auction_requests = loaded.auction_requests;
            view.auction_audio_requests = loaded.auction_audio_requests;
            view.transport_audio_requests = loaded.transport_audio_requests;
            view.era_audio_requests = loaded.era_audio_requests;
            view.gameplay_sound_requests = loaded.gameplay_sound_requests;
            intro.inspection = Some(view);
            let (reply, ready) = mpsc::channel();
            sender.send(FreshRequest::UiCameraReady { reply }).unwrap();
            ready
                .recv_timeout(Duration::from_secs(30))
                .unwrap()
                .unwrap();
            sender.send(FreshRequest::Run(true)).unwrap();
            for context in 2..=5 {
                let state = status(&mut intro, &sender);
                assert_eq!(state.prompt_state.request().unwrap().dismissal_id, context);
                let offset = state.tutorial_interaction.prompt_offset();
                let view = intro.inspection.as_mut().unwrap();
                view.prompts = state.prompt_state.clone();
                view.live_status = Some(state);
                let [left, top, right, bottom] = intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .prompt_assets()
                    .button_at(offset);
                intro.inspection_cursor(
                    [f64::from(left + right), f64::from(top + bottom)],
                    [1280, 960],
                );
                intro.inspection_mouse(MouseButton::Left, true);
                intro.inspection_mouse(MouseButton::Left, false);
                // The window forwards the modal reply during its draw poll.
                intro.poll_session_replies().unwrap();
            }
            let state = status(&mut intro, &sender);
            assert_eq!(state.prompt_state.request().unwrap().dismissal_id, 6);
            assert!(state.tutorial_enabled_controls.contains(&103));
            let view = intro.inspection.as_mut().unwrap();
            view.prompts = state.prompt_state.clone();
            view.live_status = Some(state);
            let old = view.selected;
            let bounds = intro.assets.navigator.bounds.map(|v| (v * 2.) as i32);
            let (point, category) = (bounds[1]..=bounds[3])
                .find_map(|y| {
                    (bounds[0]..=bounds[2]).find_map(|x| {
                        let hit = intro
                            .assets
                            .navigator
                            .pick_inspection(&intro.assets.selection.blocks, [x, y])?
                            .0;
                        (old.is_none_or(|old| old.category != hit)).then_some(([x, y], hit))
                    })
                })
                .unwrap();
            intro.inspection_cursor(point.map(f64::from), [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, true);
            let view = intro.inspection.as_ref().unwrap();
            assert!(
                view.navigator_pressed,
                "window press intercepted: over={}, interface={}, prompt_capture={}, graph={}, strategic={}, controls={:?}, enabled={:?}",
                view.over_navigator(),
                view.interface_input_enabled(),
                view.prompts.input_captured(),
                view.ui_graph.is_some(),
                view.strategic,
                view.live_status.as_ref().unwrap().tutorial_controls,
                view.live_status.as_ref().unwrap().tutorial_enabled_controls,
            );
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                intro.publish_navigator_pointer().unwrap();
                intro.service_camera_turns();
                let view = intro.inspection.as_ref().unwrap();
                if view.selected.is_some_and(|hit| hit.category == category) {
                    break;
                }
                assert!(Instant::now() < until, "held minimap press did not select");
                std::thread::sleep(Duration::from_millis(2));
            }
            intro.inspection_mouse(MouseButton::Left, false);
            let state = status(&mut intro, &sender);
            assert_eq!(state.prompt_state.request().unwrap().dismissal_id, 7);
            assert_eq!(
                intro.inspection.as_ref().unwrap().controls.center,
                intro.assets.selection.center(category)
            );
            drop(intro);
            drop(sender);
            worker.join().unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

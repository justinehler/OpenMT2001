use super::*;
use std::time::Duration;
use winit::{
    event::MouseButton, event_loop::EventLoop, platform::x11::EventLoopBuilderExtX11,
    window::Window,
};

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
        match answer.try_recv() {
            Ok(status) => {
                assert!(status.failure.is_none(), "{:?}", status.failure);
                return status;
            }
            Err(mpsc::TryRecvError::Empty) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(2));
            }
            result => panic!("navigator worker status: {result:?}"),
        }
    }
}
fn observe(intro: &mut Intro, status: crate::live_host::Status) {
    let view = intro.inspection.as_mut().unwrap();
    view.apply_status_camera_events(&status, &intro.assets.selection, &intro.assets.navigation)
        .unwrap();
    view.prompts = status.prompt_state.clone();
    view.live_status = Some(status);
}
fn wait_for_held_pass(intro: &mut Intro) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if intro
            .inspection
            .as_mut()
            .unwrap()
            .service_one_navigator_input(&intro.assets.selection)
            .unwrap()
        {
            return;
        }
        assert!(Instant::now() < until, "no native held pointer pass");
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn point_at(intro: &mut Intro, category: usize) {
    let bounds = intro.assets.navigator.bounds.map(|v| (v * 2.) as i32);
    let point = (bounds[1]..=bounds[3])
        .find_map(|y| {
            (bounds[0]..=bounds[2]).find_map(|x| {
                (intro
                    .assets
                    .navigator
                    .pick_inspection(&intro.assets.selection.blocks, [x, y])
                    .map(|hit| hit.0)
                    == Some(category))
                .then_some([x, y])
            })
        })
        .expect("supplied navigator contains this utility");
    intro.inspection_cursor(point.map(f64::from), [1280, 960]);
}

#[test]
#[ignore = "original v1.4 Tutorial10 script/assets, X11 display and offscreen GPU; builds a winit event loop"]
#[allow(deprecated)]
fn original_tutorial_ten_navigator_held_pointer_passes() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("FRONTEND");
            let source =
                super::super::camera_producer_live_tests::inputs(scratch.0.join("worker-profiles"));
            let mut builder = EventLoop::builder();
            builder.with_x11().with_any_thread(true);
            let event_loop = builder.build().unwrap();
            let window = std::sync::Arc::new(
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
                installer: source.installer.clone(),
                ffmpeg: PathBuf::from("ffmpeg"),
                scene: openmt2001::fixtures::path("ARCHIVE_DIR")
                    .parent()
                    .unwrap()
                    .to_path_buf(),
                executable: openmt2001::fixtures::path("EXE"),
                map: openmt2001::fixtures::path("MAP"),
                quality: Some("low".into()),
                language: source.language.clone(),
                profile_root: scratch.0.join("profiles"),
                save_root: scratch.0.join("saves"),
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
            let mut launch = super::super::camera_producer_live_tests::setup(&source);
            launch.preview = crate::singleplayer::Preview::Scenario(100010);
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
            let mut loaded = rx.recv_timeout(Duration::from_secs(90)).unwrap().unwrap();
            let sender = loaded.fresh_session.as_ref().unwrap().clone();
            // Use the shared CPU Inspection constructor for this input test.
            // The original city/worker, navigator hit geometry and raw camera
            // producer remain real; preparing city lighting is tested separately.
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
                loaded.scene.into_full(),
                &intro.assets.navigation,
            );
            // The shared CPU fixture deliberately installs no decoder. End
            // needs the real frontend music assets and executable instead.
            view.era_audio_player = crate::era_audio::Player::new(intro.assets.era_audio.clone());
            view.camera_ui = None;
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
            sender.send(FreshRequest::Run(false)).unwrap();
            let _ = status(&mut intro, &sender);
            // Bootstrap the preceding lesson stages. The two consecutive utility
            // prompts below use only the actual Intro cursor/button/UI-pass path.
            sender.send(FreshRequest::DismissPrompt(2, None)).unwrap();
            let mut state = status(&mut intro, &sender);
            let first = (0..52)
                .find(|&category_id| {
                    state
                        .tutorial_interaction
                        .callback(crate::tutorial_two_interaction::Pick::BlockEntry { category_id })
                        == Some(1)
                })
                .unwrap();
            sender
                .send(FreshRequest::TutorialPick(
                    crate::tutorial_two_interaction::Pick::BlockEntry { category_id: first },
                ))
                .unwrap();
            sender.send(FreshRequest::DismissPrompt(4, None)).unwrap();
            state = status(&mut intro, &sender);
            let information = state.tutorial_enabled_controls[0];
            assert_ne!(information, 103);
            sender
                .send(FreshRequest::TutorialControl(information))
                .unwrap();
            sender.send(FreshRequest::DismissPrompt(6, None)).unwrap();
            sender.send(FreshRequest::TutorialControl(103)).unwrap();
            sender.send(FreshRequest::DismissPrompt(8, None)).unwrap();
            state = status(&mut intro, &sender);
            observe(&mut intro, state);
            // Apply any previously requested ordinary camera turns before testing.
            let state = status(&mut intro, &sender);
            observe(&mut intro, state);
            intro.inspection.as_mut().unwrap().status_pending = None;
            assert_eq!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .prompts
                    .request()
                    .unwrap()
                    .dismissal_id,
                9
            );
            let utility = |intro: &Intro| {
                let state = intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .live_status
                    .as_ref()
                    .unwrap();
                let id = (0..52)
                    .find(|&category_id| {
                        state.tutorial_interaction.callback(
                            crate::tutorial_two_interaction::Pick::BlockEntry { category_id },
                        ) == Some(1)
                    })
                    .unwrap();
                intro
                    .assets
                    .selection
                    .blocks
                    .iter()
                    .position(|b| b.id as u32 == id)
                    .unwrap()
            };
            let water = utility(&intro);
            point_at(&mut intro, water);
            let old = intro.inspection.as_ref().unwrap().selected;
            let expanded = intro.inspection.as_ref().unwrap().details_visible;
            intro.inspection_mouse(MouseButton::Left, true);
            assert!(intro.inspection.as_ref().unwrap().navigator_pressed);
            assert_eq!(
                intro.inspection.as_ref().unwrap().selected,
                old,
                "press only arms"
            );
            // Each held pass rechecks the script's current property filter.
            // Keep the physical press, but move to the newly requested target.
            for prompt in [10, 11] {
                let category = utility(&intro);
                point_at(&mut intro, category);
                intro.publish_navigator_pointer().unwrap();
                wait_for_held_pass(&mut intro);
                let view = intro.inspection.as_ref().unwrap();
                assert_eq!(
                    view.selected,
                    Some(crate::selection::Hit {
                        category,
                        building: None
                    })
                );
                assert_eq!(
                    view.controls.center,
                    intro.assets.selection.center(category)
                );
                assert_eq!(view.details_visible, expanded);
                assert_eq!(view.prompts.request().unwrap().dismissal_id, prompt);
                assert!(
                    view.navigator_pressed,
                    "script reply must not release physical input"
                );
                if prompt == 10 {
                    let state = status(&mut intro, &sender);
                    assert_eq!(
                        state.prompt_state.request().unwrap().dismissal_id,
                        prompt,
                        "holding over the previous target cannot advance again"
                    );
                    // The ordinary city renderer asks the same retained worker
                    // for snapshots while a button remains physically held.
                    intro.refresh_fresh_city().unwrap();
                    assert!(intro.loading.is_some() && intro.refreshing_fresh);
                    intro.publish_navigator_pointer().unwrap();
                    assert!(
                        intro.inspection.as_ref().unwrap().navigator_pressed,
                        "a city snapshot must not release physical input"
                    );
                }
            }
            intro.loading = None;
            intro.refreshing_fresh = false;
            let selected = intro.inspection.as_ref().unwrap().selected;
            intro.inspection_mouse(MouseButton::Left, false);
            intro.dialog_ui_event1().unwrap();
            let state = status(&mut intro, &sender);
            observe(&mut intro, state);
            assert_eq!(intro.inspection.as_ref().unwrap().selected, selected);
            assert_eq!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .prompts
                    .request()
                    .unwrap()
                    .dismissal_id,
                11,
                "release dispatches no third event"
            );
            assert!(!intro.inspection.as_ref().unwrap().navigator_pressed);
            assert!(
                !intro.inspection.as_ref().unwrap().mouse_buttons[0],
                "captured release clears the physical button level"
            );
            // Continue past the two held events. A correct prompt count alone
            // must not hide a lesson stalled before its final dismissal/End.
            // Sample an idle UI pass after observing the final promoted head;
            // the first event arms a new notice before it accepts a key edge.
            intro.dialog_ui_event1().unwrap();
            intro.dialog_physical_sample(process_frontend::PhysicalSample::Key {
                key: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Enter),
                down: true,
                repeat: false,
            });
            intro.dialog_ui_event1().unwrap();
            intro.dialog_physical_sample(process_frontend::PhysicalSample::Key {
                key: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Enter),
                down: false,
                repeat: false,
            });
            // Keyboard sampling queues a dialog reply; the ordinary draw poll
            // forwards it to the Session before any End effect can be emitted.
            intro.poll_session_replies().unwrap();
            assert!(
                intro.inspection.as_ref().unwrap().prompt_reply.is_some(),
                "physical Return did not dispatch the final prompt dismissal"
            );
            let until = Instant::now() + Duration::from_secs(30);
            let mut pending = Vec::new();
            let mut end_steps = Vec::new();
            loop {
                let mut state = status(&mut intro, &sender);
                // The draw poll may also have queued a Status observation.
                // Its reply precedes the explicit observation above; retain
                // any terminal effects transferred to that earlier reply.
                if let Some(answer) = intro.inspection.as_mut().unwrap().status_pending.take() {
                    let mut earlier = answer.recv_timeout(Duration::from_secs(30)).unwrap();
                    assert!(earlier.failure.is_none(), "{:?}", earlier.failure);
                    earlier.end_presentation.append(&mut state.end_presentation);
                    state.end_presentation = earlier.end_presentation;
                }
                end_steps.extend(
                    state
                        .end_presentation
                        .iter()
                        .map(|effect| effect.step().clone()),
                );
                pending.append(&mut state.end_presentation);
                // Use the actual event-thread End presenter, including the
                // asynchronous frontend music decode and menu camera setup.
                // Keep incomplete effects for their next real presenter poll.
                pending = super::super::draw::session_replies::apply_end_effects(
                    intro.inspection.as_mut().unwrap(),
                    &mut intro.assets,
                    &mut intro.menu_camera,
                    &mut intro.started,
                    &mut intro.last_sample,
                    pending,
                )
                .unwrap();
                if state.tutorial_completed {
                    use crate::live_host::camera_bridge::EndPresentation::*;
                    assert_eq!(
                        end_steps,
                        [
                            StopFireworks,
                            HideScenes,
                            ResetTransport,
                            Mode0,
                            Mode4,
                            Frontend
                        ],
                        "completion must traverse every End presentation step in order"
                    );
                    assert!(pending.is_empty(), "End presentation remains pending");
                    assert!(
                        intro.menu_camera.is_some(),
                        "End must prepare the menu camera"
                    );
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "Tutorial 10 did not complete: End steps {end_steps:?}, pending {pending:?}, prompt {:?}",
                    state.prompt_state.request()
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            drop(intro);
            drop(sender);
            worker.join().unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

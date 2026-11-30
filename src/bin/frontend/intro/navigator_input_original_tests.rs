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
fn observe(intro: &mut Intro, mut status: crate::live_host::Status) {
    let view = intro.inspection.as_mut().unwrap();
    view.apply_status_camera_events(&status, &intro.assets.selection, &intro.assets.navigation)
        .unwrap();
    view.prompts
        .apply_requests(std::mem::take(&mut status.prompts), &status.prompt_closes);
    view.live_status = Some(status);
}
fn wait_for_prompt(intro: &mut Intro, sender: &mpsc::Sender<FreshRequest>, prompt: u32) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let state = status(intro, sender);
        observe(intro, state);
        let current = intro
            .inspection
            .as_ref()
            .unwrap()
            .prompts
            .request()
            .map(|r| r.dismissal_id);
        if current == Some(prompt) {
            return;
        }
        assert!(
            Instant::now() < until,
            "expected prompt{prompt}, got{current:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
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
            let (camera, _) = fresh_city_camera();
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
            // This input test retains the already assembled scene. A separate
            // existing daylight-refresh failure rejects some supplied normals.
            loaded.environment_time = None;
            loaded.logic_tick = None;
            let sender = loaded.fresh_session.as_ref().unwrap().clone();
            let (tx, rx) = mpsc::channel();
            tx.send(Ok(loaded)).unwrap();
            intro.menu.as_mut().unwrap().load.visible = true;
            intro.loading = Some(rx);
            intro.draw(&presenter).unwrap();
            assert!(intro.inspection.as_ref().unwrap().camera_producer.is_some());
            sender.send(FreshRequest::Run(false)).unwrap();
            let mut state = status(&mut intro, &sender);
            // Bootstrap the preceding lesson stages. The two consecutive utility
            // prompts below use only the actual Intro cursor/button/UI-pass path.
            sender.send(FreshRequest::DismissPrompt(2, None)).unwrap();
            state = status(&mut intro, &sender);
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
            intro.inspection_mouse(MouseButton::Left, true);
            assert!(intro.inspection.as_ref().unwrap().navigator_pressed);
            assert_eq!(
                intro.inspection.as_ref().unwrap().selected,
                old,
                "press only arms"
            );
            for (prompt, target) in [(10, water), (11, usize::MAX)] {
                let category = if target == usize::MAX {
                    utility(&intro)
                } else {
                    target
                };
                point_at(&mut intro, category);
                intro.dialog_ui_event1().unwrap(); // publish input; Host's 50Hz callback acts
                wait_for_prompt(&mut intro, &sender, prompt);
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
                assert!(!view.details_visible);
                assert_eq!(view.prompts.request().unwrap().dismissal_id, prompt);
                assert!(
                    view.navigator_pressed,
                    "script reply must not release physical input"
                );
            }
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
            drop(intro);
            drop(sender);
            worker.join().unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

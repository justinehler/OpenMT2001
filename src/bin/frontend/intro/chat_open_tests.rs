//! Supplied mesh and city, through the cursor and mouse handlers used by
//! WindowEvent, then the real snapshot publication path. No session worker.
use super::*;
use winit::{event::MouseButton, event_loop::EventLoop, window::Window};

#[test]
#[ignore = "requires X11, GPU and supplied original city/UI assets"]
#[cfg(target_os = "linux")]
#[allow(deprecated)]
fn comparison_token_opens_chat_and_snapshot_keeps_editor() {
    // Winit permits one event loop per process. Keep this fixture independent
    // of the other original-backed window tests in a full fidelity run.
    if !std::env::args_os().any(|arg| arg == "--exact") {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "intro::chat_open_tests::comparison_token_opens_chat_and_snapshot_keeps_editor",
                "--include-ignored",
                "--nocapture",
            ])
            .status()
            .unwrap();
        assert!(status.success(), "isolated chat fixture failed: {status}");
        return;
    }
    use winit::platform::x11::EventLoopBuilderExtX11;
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CHAT_OPEN");
            let path = openmt2001::fixtures::path;
            let mut builder = EventLoop::builder();
            builder.with_x11().with_any_thread(true);
            let event_loop = builder.build().unwrap();
            let window = Arc::new(
                event_loop
                    .create_window(
                        Window::default_attributes()
                            .with_visible(false)
                            .with_inner_size(winit::dpi::PhysicalSize::new(640, 480)),
                    )
                    .unwrap(),
            );
            let presenter = pollster::block_on(Presenter::new(window)).unwrap();
            let assets = Assets::load(Paths {
                offline_seed: Some(0),
                compatibility: crate::compatibility::Mode::Modern,
                installer: path("INSTALLER"),
                ffmpeg: openmt2001::fixtures::ffmpeg(),
                scene: path("SCENE"),
                executable: path("EXE"),
                map: path("INTRO_MAP"),
                quality: Some("low".into()),
                language: path("LANGUAGE"),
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
            let inputs = intro.assets.inputs.clone();
            let load = || {
                inputs
                    .saved_preview(
                        &path("SAVE_ONE"),
                        fresh_city_camera().0,
                        &mut SnapshotCache::default(),
                    )
                    .unwrap()
            };
            let publish = |intro: &mut Intro, refresh| {
                let (loaded, session) = load();
                assert!(loaded.fresh_session.is_none());
                let mut host = crate::live_host::Host::new(fresh_city_camera().0.eye);
                host.begin_presentation(&session).unwrap();
                let mut status = host.status(&session);
                // Controlled admitted roster: the regression concerns UI input,
                // not transport. Live two-peer delivery is checked separately.
                let mut snapshot = crate::ui::peer_text_test::snapshot();
                for (i, row) in snapshot.rows.iter_mut().enumerate() {
                    row.player.kind = if i < 2 {
                        openmt2001::network::RowKind::Human
                    } else if i < 4 {
                        openmt2001::network::RowKind::Ai
                    } else {
                        openmt2001::network::RowKind::Closed
                    };
                    row.player.token = i as i8;
                    row.peer = (i < 2).then_some(i as u8);
                }
                status.chat = Some(openmt2001::network::chat::View {
                    snapshot,
                    local_peer: 0,
                    lines: vec![],
                });
                status.player_panels = [true; 2];
                status.stats = None;
                status.prompts.clear();
                status.tutorial_session = false;
                status.tutorial_controls.all_disabled = false;
                let (tx, rx) = mpsc::channel();
                tx.send(Ok(loaded)).unwrap();
                intro.menu.as_mut().unwrap().load.visible = true;
                intro.loading = Some(rx);
                intro.refreshing_fresh = refresh;
                intro.draw(&presenter).unwrap();
                assert!(intro.refresh_retry.error.is_none(), "snapshot must publish");
                if !refresh {
                    let view = intro.inspection.as_mut().unwrap();
                    view.live_status = Some(status);
                    view.prompts = Default::default();
                    view.comparison = Some(crate::comparison::View::new(crate::comparison::Data {
                        objective: 0,
                        rows: (0..4).rev().map(|i| (i, [i as f32; 9])).collect(),
                    }));
                }
            };
            fn cancel(intro: &mut Intro) {
                let bounds = intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .comparison_assets()
                    .chat_layout()
                    .close;
                intro.inspection_cursor(
                    [
                        f64::from(bounds[0] + bounds[2]) * 0.5,
                        f64::from(bounds[1] + bounds[3]) * 0.5,
                    ],
                    [640, 480],
                );
                intro.inspection_mouse(MouseButton::Left, true);
                intro.inspection_mouse(MouseButton::Left, false);
                assert!(!intro.inspection.as_ref().unwrap().chat_panel.open);
            }
            publish(&mut intro, false);
            for city in [false, true] {
                intro.inspection.as_mut().unwrap().strategic = city;
                for slot in 0..4 {
                    let point = [18., 336. + slot as f64 * 24.];
                    intro.inspection_cursor(point, [640, 480]);
                    let view = intro.inspection.as_ref().unwrap();
                    let comparison = view.comparison.as_ref().unwrap();
                    let player = intro
                        .menu
                        .as_ref()
                        .unwrap()
                        .comparison_assets()
                        .player_at(comparison, view.pointer.unwrap());
                    assert_eq!(player, Some(3 - slot));
                    intro.inspection_mouse(MouseButton::Left, true);
                    assert!(!intro.inspection.as_ref().unwrap().chat_panel.open);
                    intro.inspection_mouse(MouseButton::Left, false);
                    assert!(
                        intro.inspection.as_ref().unwrap().chat_panel.open,
                        "token {slot} in city view {city} must open chat on release"
                    );
                    cancel(&mut intro);
                }
            }
            intro.inspection_cursor([18., 336.], [640, 480]);
            intro.inspection_mouse(MouseButton::Left, true);
            intro.inspection_mouse(MouseButton::Left, false);
            intro.inspection_text("retained draft");
            let recipients = intro.inspection.as_ref().unwrap().chat_panel.recipients;
            publish(&mut intro, true);
            let panel = &intro.inspection.as_ref().unwrap().chat_panel;
            assert!(panel.open, "a city snapshot must not close the editor");
            assert_eq!(panel.input, b"retained draft");
            assert_eq!(panel.recipients, recipients);
            cancel(&mut intro);
            publish(&mut intro, true);
            let panel = &intro.inspection.as_ref().unwrap().chat_panel;
            assert!(!panel.open);
            assert_eq!(panel.input, b"retained draft");
            // A replacement can also land between the window's two mouse edges.
            intro.inspection_cursor([18., 336.], [640, 480]);
            intro.inspection_mouse(MouseButton::Left, true);
            publish(&mut intro, true);
            assert!(!intro.inspection.as_ref().unwrap().chat_panel.open);
            intro.inspection_mouse(MouseButton::Left, false);
            let panel = &intro.inspection.as_ref().unwrap().chat_panel;
            assert!(panel.open, "a city snapshot must not cancel a held token");
            assert_eq!(panel.input, b"retained draft");
        })
        .unwrap()
        .join()
        .unwrap();
}

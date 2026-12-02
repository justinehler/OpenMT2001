//! Actual Intro dispatch over invented planner data. Supplied assets construct
//! the host only; no window is created and no game image is captured.
use super::*;
use winit::event::MouseButton;

fn pointer(intro: &mut Intro, point: [f64; 2]) {
    intro.inspection_cursor(point, [1280, 960]);
}
fn mouse(intro: &mut Intro, point: [f64; 2], down: bool) {
    pointer(intro, point);
    intro.inspection_mouse(MouseButton::Left, down);
}
fn planning(intro: &mut Intro) -> &mut crate::build_view::State {
    intro
        .inspection
        .as_mut()
        .unwrap()
        .planning
        .as_mut()
        .unwrap()
}
fn install(intro: &mut Intro, kind: u32, count: usize) {
    intro.inspection.as_mut().unwrap().planning =
        Some(crate::build_view::State::widget_test_fixture(kind, count));
    // Phase 5 normally comes from the draw-time held service.
    mouse(intro, [200., if kind == 0 { 100. } else { 122. }], true);
    assert!(planning(intro).service_held());
    intro.inspection_mouse(MouseButton::Left, false);
    planning(intro).take_tutorial_control();
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented planner input through actual Intro dispatch"]
fn planner_widgets_follow_live_inspection_wheel_press_and_release_routes() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("PLANNER_WIDGET_INPUT");
            let path = openmt2001::fixtures::path;
            let assets = Assets::load(Paths {
                compatibility: crate::compatibility::Mode::Modern,
                offline_seed: None,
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
            let mut intro = city_click_pointer_tests::input_host(assets, &scratch.0);
            let mut view = camera_live::host_primary_containing_tests::inspection_products(
                Scene::routing_test_fixture(),
                [0.; 4],
                [0.; 4],
                [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            );
            let (sound, _mixer) = crate::gameplay_sound::Player::routing_test_fixture();
            view.gameplay_sound_player = sound;
            intro.inspection = Some(view);
            intro.menu = Some(crate::menu::Menu::routing_test_fixture(&scratch.0));

            install(&mut intro, 0, 24);
            assert_eq!(planning(&mut intro).step, 1);
            pointer(&mut intro, [200., 200.]);
            intro.inspection_scroll(-6);
            assert_eq!(planning(&mut intro).widget_test_scroll(), 6);
            pointer(&mut intro, [900., 500.]);
            intro.inspection_scroll(-1);
            assert_eq!(planning(&mut intro).widget_test_scroll(), 6);
            pointer(&mut intro, [200., 200.]);
            intro.inspection_mouse(MouseButton::Right, true);
            intro.inspection_scroll(-1);
            assert_eq!(planning(&mut intro).widget_test_scroll(), 6);
            intro.inspection_mouse(MouseButton::Right, false);

            mouse(&mut intro, [200., 200.], true);
            assert!(planning(&mut intro).service_held());
            intro.inspection_mouse(MouseButton::Left, false);
            assert_eq!(planning(&mut intro).step, 2);
            mouse(&mut intro, [34., 132.], true);
            intro.inspection_mouse(MouseButton::Left, false);
            assert_eq!(planning(&mut intro).step, 1);
            assert_eq!(planning(&mut intro).widget_test_scroll(), 0);

            install(&mut intro, 1, 1);
            assert_eq!(planning(&mut intro).step, 2);
            mouse(&mut intro, [34., 132.], true);
            intro.inspection_mouse(MouseButton::Left, false);
            assert_eq!(planning(&mut intro).step, 2);

            intro.inspection.as_mut().unwrap().planning =
                Some(crate::build_view::State::widget_test_design());
            intro
                .inspection
                .as_mut()
                .unwrap()
                .gameplay_sound_player
                .apply(crate::gameplay_sound::Operation::Reset)
                .unwrap();
            for point in [
                [76., 300.],
                [218., 300.],
                [360., 300.],
                [76., 416.],
                [218., 416.],
                [360., 416.],
            ] {
                mouse(&mut intro, point, true);
                assert!(!planning(&mut intro).enabled_cursor_hover());
                assert!(!planning(&mut intro).widget_test_slider_captured());
                assert_eq!(
                    intro
                        .inspection
                        .as_ref()
                        .unwrap()
                        .gameplay_sound_player
                        .routing_test_click_count(),
                    0
                );
                intro.inspection_mouse(MouseButton::Left, false);
            }

            install(&mut intro, 0, 24);
            pointer(&mut intro, [200., 200.]);
            intro.inspection_scroll(-6);
            mouse(&mut intro, [360., 316.], true);
            assert_eq!(planning(&mut intro).widget_test_scroll(), 7);
            pointer(&mut intro, [900., 500.]);
            for _ in 0..openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS {
                planning(&mut intro).held_update();
            }
            assert_eq!(planning(&mut intro).widget_test_scroll(), 7);
            pointer(&mut intro, [360., 158.]);
            planning(&mut intro).held_update();
            assert_eq!(planning(&mut intro).widget_test_scroll(), 8);
            intro.inspection_mouse(MouseButton::Left, false);
            planning(&mut intro).held_update();
            assert_eq!(planning(&mut intro).widget_test_scroll(), 8);
        })
        .unwrap()
        .join()
        .unwrap();
}

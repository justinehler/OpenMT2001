//! Window wheel entry over invented lists. Supplied assets construct the host;
//! no native window is created, rendered or captured.
use super::*;
use winit::event::MouseButton;

fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("WHEEL_INPUT");
            let path = openmt2001::fixtures::path;
            let assets = Assets::load(Paths {
                offline_seed: None,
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
            let mut intro = city_click_pointer_tests::input_host(assets, &scratch.0);
            intro.inspection = Some(
                camera_live::host_primary_containing_tests::inspection_products(
                    Scene::routing_test_fixture(),
                    [0.; 4],
                    [0.; 4],
                    [0.; 4],
                    crate::auction_audio::Assets::routing_test_fixture(),
                    crate::transport_audio::Assets::routing_test_fixture(),
                    crate::era_audio::Assets::routing_test_fixture(),
                    crate::gameplay_sound::Assets::default(),
                ),
            );
            intro.menu = Some(crate::menu::Menu::routing_test_fixture(&scratch.0));
            test(&mut intro);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn planner(intro: &mut Intro) -> &mut crate::build_view::State {
    intro
        .inspection
        .as_mut()
        .unwrap()
        .planning
        .as_mut()
        .unwrap()
}

fn install_planner(intro: &mut Intro) {
    let view = intro.inspection.as_mut().unwrap();
    view.planning = Some(crate::build_view::State::widget_test_use_list());
    view.pointer = Some([200, 200]);
}

fn install_conversion(intro: &mut Intro) {
    let (assets, mut operations) = crate::business_view::candidate_input_fixture();
    let point = [40, (assets.layout.list_top as i32 + 5) * 2];
    operations.mode = 3;
    *intro.menu.as_mut().unwrap().business_caption_test_assets() = assets;
    let view = intro.inspection.as_mut().unwrap();
    view.planning = None;
    view.details_visible = true;
    view.operations = operations;
    view.pointer = Some(point);
}

#[derive(Clone, Copy, Debug)]
enum List {
    Planner,
    Conversion,
    Finance,
    City,
}
impl List {
    const ALL: [Self; 4] = [Self::Planner, Self::Conversion, Self::Finance, Self::City];

    fn install(self, intro: &mut Intro) -> [i32; 2] {
        let view = intro.inspection.as_mut().unwrap();
        view.planning = None;
        view.strategic = false;
        view.locator = None;
        match self {
            Self::Planner => install_planner(intro),
            Self::Conversion => install_conversion(intro),
            Self::Finance | Self::City => {
                let (assets, locator, list, _) =
                    crate::locator::Assets::wheel_test_fixture(matches!(self, Self::Finance));
                *intro.menu.as_mut().unwrap().locator_caption_test_assets() = assets;
                let view = intro.inspection.as_mut().unwrap();
                view.strategic = true;
                view.locator = Some(locator);
                view.pointer = Some(list);
            }
        }
        intro.inspection.as_ref().unwrap().pointer.unwrap()
    }

    fn scroll(self, intro: &Intro) -> usize {
        let view = intro.inspection.as_ref().unwrap();
        match self {
            Self::Planner => view.planning.as_ref().unwrap().widget_test_scroll(),
            Self::Conversion => view.operations.scroll,
            Self::Finance | Self::City => view.locator.as_ref().unwrap().wheel_test_scroll(),
        }
    }
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented lists through window wheel entry"]
fn window_wheel_direction_matches_native_list_order() {
    with_intro(|intro| {
        install_planner(intro);
        // app.rs maps downward wheel Y to +1 and upward Y to -1.
        intro.inspection_scroll(1);
        assert_eq!(planner(intro).widget_test_scroll(), 1);
        intro.inspection_scroll(-1);
        assert_eq!(planner(intro).widget_test_scroll(), 0);
        intro.inspection_scroll(-1);
        assert_eq!(planner(intro).widget_test_scroll(), 0);
        intro.inspection_scroll(i32::MAX);
        let end = planner(intro).widget_test_scroll();
        assert!(end > 1);
        intro.inspection_scroll(1);
        assert_eq!(planner(intro).widget_test_scroll(), end);
        intro.inspection_scroll(i32::MIN);
        assert_eq!(planner(intro).widget_test_scroll(), 0);

        install_conversion(intro);
        intro.inspection_scroll(1);
        assert_eq!(intro.inspection.as_ref().unwrap().operations.scroll, 1);
        intro.inspection_scroll(-1);
        assert_eq!(intro.inspection.as_ref().unwrap().operations.scroll, 0);
        intro.inspection_scroll(-1);
        assert_eq!(intro.inspection.as_ref().unwrap().operations.scroll, 0);
        intro.inspection_scroll(i32::MAX);
        let end = intro.inspection.as_ref().unwrap().operations.scroll;
        assert!(end > 1);
        intro.inspection_scroll(1);
        assert_eq!(intro.inspection.as_ref().unwrap().operations.scroll, end);
        intro.inspection_scroll(i32::MIN);
        assert_eq!(intro.inspection.as_ref().unwrap().operations.scroll, 0);
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented lists through window wheel entry"]
fn window_wheel_leaves_retained_lists_stationary_under_overlays() {
    with_intro(|intro| {
        for list in List::ALL {
            list.install(intro);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 1, "{list:?} is initially admitted");

            intro.inspection.as_mut().unwrap().open_options().unwrap();
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 1, "{list:?} underneath Options");
            intro.inspection.as_mut().unwrap().close_options().unwrap();
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 2, "{list:?} after Options closes");

            intro
                .inspection
                .as_mut()
                .unwrap()
                .settings_menu
                .open_in_game();
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 2, "{list:?} underneath Settings");
            intro.inspection.as_mut().unwrap().settings_menu.page = None;
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 3, "{list:?} after Settings closes");

            intro.inspection.as_mut().unwrap().chat_panel.open = true;
            intro.inspection_scroll(-1);
            assert_eq!(list.scroll(intro), 3, "{list:?} underneath chat");
            intro.inspection.as_mut().unwrap().chat_panel.close();
            intro.inspection_scroll(-1);
            assert_eq!(list.scroll(intro), 2, "{list:?} after chat closes");
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented lists through window wheel entry"]
fn window_wheel_waits_for_button_gestures_to_release() {
    with_intro(|intro| {
        for list in List::ALL {
            let row = list.install(intro);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 1);
            let track = match list {
                List::Planner => [360, 240],
                List::Conversion => [376, 400],
                List::Finance | List::City => {
                    crate::locator::Assets::wheel_test_fixture(matches!(list, List::Finance)).3
                }
            };
            // A row/track owns the mouse phase even if its handler clears
            // the camera button state before the next window wheel event.
            for point in [row, track] {
                intro.inspection_cursor(point.map(f64::from), [1280, 960]);
                intro.inspection_mouse(MouseButton::Left, true);
                assert!(intro.inspection.as_ref().unwrap().city_click.held);
                if matches!(list, List::Conversion) {
                    assert!(!intro.inspection.as_ref().unwrap().mouse_buttons[0]);
                }
                let before = list.scroll(intro);
                intro.inspection_scroll(1);
                assert_eq!(list.scroll(intro), before, "{list:?} held at {point:?}");
                intro.inspection_scroll(-1);
                assert_eq!(list.scroll(intro), before, "{list:?} held at {point:?}");
                intro.inspection_cursor([1200., 900.], [1280, 960]);
                intro.inspection_mouse(MouseButton::Left, false);
                intro.inspection_cursor(row.map(f64::from), [1280, 960]);
                // The captured track can change the offset during the move
                // before release. Measure wheel input after that gesture ends.
                let released = list.scroll(intro);
                assert!(released > 0, "{list:?} has room to wheel toward the top");
                intro.inspection_scroll(-1);
                assert_eq!(list.scroll(intro), released - 1, "{list:?} after release");
                intro.inspection_scroll(1);
                assert_eq!(
                    list.scroll(intro),
                    released,
                    "{list:?} reverses wheel direction"
                );
            }

            // Starting outside the list must not bypass global admission
            // when the pointer subsequently enters a scrollable child.
            // Reset the track's clamped end position so a downward step fits.
            let row = list.install(intro);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 1);
            intro.inspection_cursor([1200., 900.], [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, true);
            intro.inspection_cursor(row.map(f64::from), [1280, 960]);
            let before = list.scroll(intro);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), before, "{list:?} with a city hold");
            intro.inspection_cursor([1200., 900.], [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, false);
            intro.inspection_cursor(row.map(f64::from), [1280, 960]);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), before + 1);

            intro.inspection_mouse(MouseButton::Right, true);
            assert!(intro.inspection.as_ref().unwrap().toolbar_right_held);
            let before = list.scroll(intro);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), before, "{list:?} during right override");
            intro.inspection_mouse(MouseButton::Right, false);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), before + 1);
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented lists through window wheel entry"]
fn window_wheel_obeys_player_pause_and_suppression() {
    with_intro(|intro| {
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.player_panels = [true; 2];
        intro.inspection.as_mut().unwrap().live_status = Some(status);
        for list in List::ALL {
            list.install(intro);
            intro.inspection_scroll(1);
            assert_eq!(list.scroll(intro), 1);
            for (reason, suppressed) in [(1, false), (127, false), (0, true), (-1, true)] {
                let before = list.scroll(intro);
                // Same admission publication used by the live pause prefix.
                intro
                    .inspection
                    .as_mut()
                    .unwrap()
                    .apply_player_pause_reason(reason, suppressed);
                intro.inspection_scroll(1);
                intro.inspection_scroll(-1);
                assert_eq!(
                    list.scroll(intro),
                    before,
                    "{list:?}: {reason}, {suppressed}"
                );
                intro
                    .inspection
                    .as_mut()
                    .unwrap()
                    .apply_player_pause_reason(0, false);
                assert_eq!(list.scroll(intro), before, "resume does not replay wheels");
                intro.inspection_scroll(1);
                assert_eq!(list.scroll(intro), before + 1);
            }
            for reason in [-1, i8::MIN, 0] {
                let before = list.scroll(intro);
                intro
                    .inspection
                    .as_mut()
                    .unwrap()
                    .apply_player_pause_reason(reason, false);
                intro.inspection_scroll(1);
                assert_eq!(
                    list.scroll(intro),
                    before + 1,
                    "{list:?}: signed reason {reason}"
                );
            }
        }
    });
}

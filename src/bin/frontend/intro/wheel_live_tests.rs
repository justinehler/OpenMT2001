//! Window wheel entry over invented lists. Supplied assets construct the host;
//! no native window is created, rendered or captured.
use super::*;

fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("WHEEL_INPUT");
            let path = openmt2001::fixtures::path;
            let assets = Assets::load(Paths {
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

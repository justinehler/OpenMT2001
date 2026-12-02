//! Window wheel entry over invented lists. Supplied assets construct the host;
//! no native window is created, rendered or captured.
use super::*;
use winit::event::MouseButton;

fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("PANEL_FEEDBACK");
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

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented controls through Intro input"]
fn main_toggle_backing_follows_live_pointer_edges() {
    with_intro(|intro| {
        intro.inspection.as_mut().unwrap().detail_bounds = [40., 40., 70., 70.];
        for open in [true, false] {
            intro.inspection.as_mut().unwrap().details_visible = open;
            let normal = usize::from(open) * 3;
            intro.inspection_cursor([900., 500.], [1280, 960]);
            assert_eq!(
                intro.inspection.as_ref().unwrap().detail_scene_index(),
                normal
            );
            intro.inspection_cursor([110., 110.], [1280, 960]);
            assert_eq!(
                intro.inspection.as_ref().unwrap().detail_scene_index(),
                normal + 2
            );
            intro.inspection_mouse(MouseButton::Left, true);
            assert_eq!(
                intro.inspection.as_ref().unwrap().detail_scene_index(),
                normal + 1
            );
            intro.inspection_cursor([900., 500.], [1280, 960]);
            assert_eq!(
                intro.inspection.as_ref().unwrap().detail_scene_index(),
                normal
            );
            intro.inspection_cursor([110., 110.], [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, false);
            let view = intro.inspection.as_ref().unwrap();
            assert_eq!(view.details_visible, !open);
            assert_eq!(view.detail_scene_index(), usize::from(!open) * 3 + 2);
        }
    });
}

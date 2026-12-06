//! Window wheel entry over invented lists. Supplied assets construct the host;
//! no native window is created, rendered or captured.
use super::*;
use winit::event::MouseButton;

pub(super) fn with_intro(test: impl FnOnce(&mut Intro) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("PANEL_FEEDBACK");
            let path = openmt2001::fixtures::path;
            let mut assets = Assets::load(Paths {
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
            let menu = crate::menu::Menu::new(assets.menu.take().unwrap());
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
            intro.menu = Some(menu);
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

impl Intro {
    // The same UI delivery used by app.rs; no draw loop drives animation.
    fn feedback_pass(&mut self) {
        self.dialog_ui_event1().unwrap();
    }
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented controls through Intro input"]
fn main_collapse_steps_each_interface_pass_and_delays_body_activation() {
    with_intro(|intro| {
        intro.inspection.as_mut().unwrap().detail_bounds = [40., 40., 70., 70.];
        intro.inspection_cursor([110., 110.], [1280, 960]);
        for open in [false, true] {
            for down in [true, false] {
                intro.inspection_mouse(MouseButton::Left, down);
            }
            assert_eq!(intro.inspection.as_ref().unwrap().details_visible, open);
            if !open {
                assert!(!intro.inspection.as_ref().unwrap().main_body_active());
            }
            for step in 1..=9 {
                intro.feedback_pass();
                let view = intro.inspection.as_ref().unwrap();
                assert_eq!(
                    view.details_transition.frame(),
                    if open { step } else { 9 - step }
                );
                assert_eq!(view.main_body_active(), open && step == 9);
            }
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented rows through Intro input"]
fn comparison_collapse_preserves_frames_across_live_pointer_release() {
    with_intro(|intro| {
        let comparison = crate::comparison::View::new(crate::comparison::Data {
            objective: 0,
            rows: vec![(0, [37.; 9])],
        });
        let at = (600..960)
            .flat_map(|y| (0..400).map(move |x| [x, y]))
            .find(|&p| {
                intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .comparison_assets()
                    .button_at(&comparison.state, p)
                    == Some(0)
            })
            .unwrap();
        intro.inspection.as_mut().unwrap().comparison = Some(comparison);
        intro.inspection_cursor(at.map(f64::from), [1280, 960]);
        for open in [false, true] {
            for down in [true, false] {
                intro.inspection_mouse(MouseButton::Left, down);
            }
            assert_eq!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .comparison
                    .as_ref()
                    .unwrap()
                    .state
                    .open,
                open
            );
            for step in 1..=9 {
                intro.feedback_pass();
                let comparison = intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .comparison
                    .as_ref()
                    .unwrap();
                assert_eq!(comparison.model_frame(), if open { step } else { 9 - step });
            }
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented rows through Intro input"]
fn comparison_portrait_feedback_follows_network_move_press_and_release() {
    with_intro(|intro| {
        let comparison = crate::comparison::View::new(crate::comparison::Data {
            objective: 0,
            rows: vec![(0, [37.; 9])],
        });
        let at = (600..960)
            .flat_map(|y| (0..400).map(move |x| [x, y]))
            .find(|&p| {
                intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .comparison_assets()
                    .player_at(&comparison, p)
                    == Some(0)
            })
            .unwrap();
        intro.inspection.as_mut().unwrap().comparison = Some(comparison);
        let feedback = |intro: &Intro| {
            intro
                .inspection
                .as_ref()
                .unwrap()
                .comparison
                .as_ref()
                .unwrap()
                .portrait_feedback()
        };
        for networked in [false, true] {
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.network_enabled = networked;
            status.player_panels = [true; 2];
            intro.inspection.as_mut().unwrap().live_status = Some(status);
            intro.inspection_cursor(at.map(f64::from), [1280, 960]);
            assert_eq!(feedback(intro), networked.then_some((0, 2)));
            intro.inspection_mouse(MouseButton::Left, true);
            assert_eq!(feedback(intro), networked.then_some((0, 1)));
            intro.inspection_cursor([900., 500.], [1280, 960]);
            assert_eq!(feedback(intro), None);
            intro.inspection_cursor(at.map(f64::from), [1280, 960]);
            assert_eq!(feedback(intro), networked.then_some((0, 1)));
            intro.inspection_mouse(MouseButton::Left, false);
            assert_eq!(feedback(intro), networked.then_some((0, 2)));
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented snapshot through Intro input"]
fn vote_confirmation_hover_and_held_backings_follow_live_pointer() {
    with_intro(|intro| {
        let at = (0..960)
            .flat_map(|y| (0..1280).map(move |x| [x, y]))
            .find(|&p| {
                intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .market_share_assets()
                    .button_at(p.map(|v| v as f32 * 0.5))
            })
            .unwrap();
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.market_share = Some(crate::market_share_panel::Snapshot {
            objective: 11,
            rows: std::array::from_fn(|_| None),
            candidate: None,
            notice: 13,
        });
        intro.inspection.as_mut().unwrap().live_status = Some(status);
        let (sender, requests) = mpsc::channel();
        intro.inspection.as_mut().unwrap()._fresh_session = Some(sender);
        let image = |intro: &Intro| {
            intro
                .inspection
                .as_ref()
                .unwrap()
                .market_share_panel
                .button_image()
        };
        intro.inspection_cursor([900., 500.], [1280, 960]);
        let normal = image(intro);
        intro.inspection_cursor(at.map(f64::from), [1280, 960]);
        let hover = image(intro);
        assert_ne!(normal, hover);
        intro.inspection_mouse(MouseButton::Left, true);
        let held = image(intro);
        assert_ne!(held, normal);
        assert_ne!(held, hover);
        assert!(requests.try_recv().is_err(), "press does not dismiss");
        intro.inspection_cursor([900., 500.], [1280, 960]);
        assert_eq!(image(intro), normal);
        intro.inspection_cursor(at.map(f64::from), [1280, 960]);
        assert_eq!(image(intro), held);
        intro.inspection_mouse(MouseButton::Left, false);
        assert_eq!(image(intro), hover);
        assert!(matches!(
            requests.try_recv(),
            Ok(FreshRequest::DismissMarketShare)
        ));
        intro.inspection_mouse(MouseButton::Left, false);
        assert!(requests.try_recv().is_err(), "release activates once");
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented snapshot through Intro input"]
fn vote_confirmation_ignores_left_clicks_while_right_is_held() {
    with_intro(|intro| {
        let at = (0..960)
            .flat_map(|y| (0..1280).map(move |x| [x, y]))
            .find(|&p| {
                intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .market_share_assets()
                    .button_at(p.map(|v| v as f32 * 0.5))
            })
            .unwrap();
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.market_share = Some(crate::market_share_panel::Snapshot {
            objective: 11,
            rows: std::array::from_fn(|_| None),
            candidate: None,
            notice: 13,
        });
        intro.inspection.as_mut().unwrap().live_status = Some(status);
        let (sender, requests) = mpsc::channel();
        intro.inspection.as_mut().unwrap()._fresh_session = Some(sender);
        let image = |intro: &Intro| {
            intro
                .inspection
                .as_ref()
                .unwrap()
                .market_share_panel
                .button_image()
        };
        intro.inspection_cursor([900., 500.], [1280, 960]);
        let normal = image(intro);
        intro.inspection_cursor(at.map(f64::from), [1280, 960]);
        // A whole left click made while the right button is held does nothing,
        // and the control shows no hover or held backing meanwhile.
        intro.inspection_mouse(MouseButton::Right, true);
        assert_eq!(image(intro), normal);
        for down in [true, false] {
            intro.inspection_mouse(MouseButton::Left, down);
            assert_eq!(image(intro), normal);
        }
        intro.inspection_mouse(MouseButton::Right, false);
        assert!(requests.try_recv().is_err(), "held-right click is ignored");
        // The same click with the right button free dismisses once.
        for down in [true, false] {
            intro.inspection_mouse(MouseButton::Left, down);
        }
        assert!(matches!(
            requests.try_recv(),
            Ok(FreshRequest::DismissMarketShare)
        ));
        assert!(requests.try_recv().is_err());
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented controls through Intro input"]
fn paused_opening_waits_for_resume_and_preserves_right_override_edges() {
    with_intro(|intro| {
        intro.inspection.as_mut().unwrap().detail_bounds = [40., 40., 70., 70.];
        intro.inspection_cursor([110., 110.], [1280, 960]);
        for down in [true, false] {
            intro.inspection_mouse(MouseButton::Left, down);
        }
        for _ in 0..9 {
            intro.feedback_pass();
        }
        for down in [true, false] {
            intro.inspection_mouse(MouseButton::Left, down);
        }
        intro.feedback_pass();
        assert_eq!(
            intro
                .inspection
                .as_ref()
                .unwrap()
                .details_transition
                .frame(),
            1
        );
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.player_panels = [true; 2];
        status.interface_input_enabled = false;
        intro.inspection.as_mut().unwrap().live_status = Some(status);
        for _ in 0..3 {
            intro.feedback_pass();
        }
        for down in [true, false] {
            intro.inspection_mouse(MouseButton::Left, down);
        }
        let view = intro.inspection.as_ref().unwrap();
        assert_eq!(view.details_transition.frame(), 1);
        assert!(view.details_visible);
        assert!(!view.main_body_active());
        intro.inspection_mouse(MouseButton::Right, true);
        assert!(intro.inspection.as_ref().unwrap().toolbar_right_held);
        intro.inspection_mouse(MouseButton::Right, false);
        assert!(!intro.inspection.as_ref().unwrap().toolbar_right_held);
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .interface_input_enabled = true;
        for _ in 0..8 {
            intro.feedback_pass();
        }
        assert!(intro.inspection.as_ref().unwrap().main_body_active());
    });
}

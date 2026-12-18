//! Real Intro cursor/button routes over invented controls and an empty city.
//! Supplied assets only construct the host; no native window, drawing or game capture.
use super::*;
use crate::frame_target::FramePresenter;
use winit::event::MouseButton;

struct Offscreen<'a> {
    renderer: &'a Renderer,
    blit: crate::present::Blit,
}
impl FramePresenter for Offscreen<'_> {
    fn scene_view_format(&self) -> wgpu::TextureFormat {
        openmt2001::render::COLOR_FORMAT
    }
    fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        let sampler = self.renderer.device.create_sampler(&Default::default());
        self.blit.binding(&self.renderer.device, view, &sampler)
    }
}

pub(super) fn input_host(assets: Assets, root: &std::path::Path) -> Intro {
    let renderer = pollster::block_on(Renderer::new(
        wgpu::InstanceDescriptor::new_without_display_handle(),
    ))
    .unwrap();
    let offscreen = Offscreen {
        blit: crate::present::Blit::new(&renderer.device, openmt2001::render::COLOR_FORMAT),
        renderer: &renderer,
    };
    let frame_target = FrameTarget::new(&offscreen, &renderer, [64, 48]);
    let settings = crate::render_settings::RenderSettings::original();
    let engine_store = crate::render_settings::storage::Store::Profile(root.to_path_buf());
    let engine_settings_ui =
        crate::engine_settings_ui::EngineSettingsUi::new(engine_store.load(), settings.clone());
    let fps_overlay = crate::fps_overlay::FpsOverlay::new(settings.show_fps_overlay);
    let sidewalk_camera = fresh_city_camera().0;
    let software_cursor = None;
    let prepared = PreparedScene::default();
    let mr_monopoly = PreparedScene::default();
    let sidewalk_labels = PreparedScene::default();
    Intro {
        autosave_notice: Default::default(),
        save_failure_notice: Default::default(),
        connection_notice: Default::default(),
        quicksave_notice: Default::default(),
        quicksave_banner: Default::default(),
        software_cursor,
        camera_worker: None,
        camera_worker_failure: None,
        end_failure: None,
        notice_armed: None,
        focus: focus::Route::default(),
        process_frontend: None,
        assets,
        renderer,
        prepared,
        mr_monopoly,
        mr_monopoly_draws: 0,
        sidewalk_labels,
        sidewalk_shading: crate::block_sidewalk_labels::FadeState::default(),
        sidewalk_camera,
        strategic_scene: crate::strategic_scene::View::default(),
        frame_target,
        render_scale: settings.render_scale,
        frame_layout: settings.frame_layout,
        ui_filter: settings.ui_filter,
        post_aa: settings.post_aa,
        fog_enabled: settings.fog,
        turbo_speed_enabled: settings.turbo_speed,
        smooth_animations: settings.smooth_animations,
        world_size: [1280., 960.],
        content_notice: Default::default(),
        engine_settings_ui,
        engine_button: Default::default(),
        engine_store,
        texture_override_directory: None,
        audio_mixer: crate::audio_bus::AudioMixer::default(),
        pending_window_mode: None,
        pending_window_size: None,
        pending_fps_cap: None,
        pending_audio_mixer: None,
        pending_presenter_update: None,
        pending_controller_config: None,
        controller_active: false,
        controller_hints_mode: crate::render_settings::ControllerHintsMode::FirstUse,
        controller_hints_tracker: Default::default(),
        controller_hints_overlay: Default::default(),
        fps_overlay,
        screenshot_toast: Default::default(),
        screenshot_toast_overlay: Default::default(),
        spectator_overlay: Default::default(),
        started: Instant::now(),
        city_ui_clock: Default::default(),
        city_ui_updated: Instant::now(),
        last_sample: None,
        ended: false,
        opening: Default::default(),
        backdrop_audio: Default::default(),
        credit_rows: Vec::new(),
        opening_overlays: Default::default(),
        restart_intro_music: false,
        attract_menu: None,
        attract_input: Default::default(),
        menu_clock: Default::default(),
        menu_updated: Instant::now(),
        menu_focused: true,
        menu: None,
        menu_camera: None,
        loading: None,
        loading_from_setup: false,
        pending_connected: None,
        loading_connected: false,
        loading_skirmish: false,
        pending_quicksave_load: None,
        loading_quicksave: false,
        refreshing_fresh: false,
        refresh_retry: refresh::Retry::default(),
        actor_reframes: Default::default(),
        inspection: None,
        camera_physical: camera_live::PhysicalInput::default(),
        pause_keys: pause_keys::Input::default(),
        screenshot: screenshot::Input::default(),
        camera_keys: camera_keys::Input::default(),
        camera_parked: None,
        audio_levels: crate::settings_menu::Levels::default(),
        graphics_levels: crate::settings_menu::GraphicsLevels::default(),
        gameplay_levels: crate::settings_menu::GameplayLevels::default(),
        settings_profile: None,
        saved_settings: crate::profile_settings::Snapshot::default(),
        settings_save_error: None,
        dialog_keys: dialog_keys::Input::default(),
        city_keys: city_keys::Input::default(),
    }
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; all pointer data is invented"]
fn city_pointer_capture_sounds_once_until_release_and_admits_first_held_entry() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CITY_CLICK_POINTER");
            let path = openmt2001::fixtures::path;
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
            let mut intro = input_host(assets, &scratch.0);
            let mut view = camera_live::host_primary_containing_tests::inspection_products(
                Scene::routing_test_fixture(),
                [0.; 4],
                [0.; 4],
                [40., 40., 120., 120.],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            );
            let (sound, mut mixer) = crate::gameplay_sound::Player::routing_test_fixture();
            view.gameplay_sound_player = sound;
            intro.inspection = Some(view);
            intro.menu = Some(crate::menu::Menu::routing_test_fixture(&scratch.0));
            // Drain the invented PCM after each admitted cue. The backend deliberately
            // deduplicates overlapping voices, so active sink count is not request count.
            let heard = |mixer: &mut rodio::mixer::MixerSource| {
                mixer
                    .by_ref()
                    .take(8192)
                    .fold(false, |audible, sample| audible | (sample != 0.))
            };
            let point = [150., 150.];
            let off = [1000., 800.];
            intro.inspection_cursor(point, [1280, 960]);
            assert!(!heard(&mut mixer), "hover is silent");
            intro.inspection_mouse(MouseButton::Left, true);
            assert!(heard(&mut mixer), "press admits the synthetic main toggle");
            for _ in 0..3 {
                intro.dialog_ui_event1().unwrap();
            }
            intro.inspection_cursor(off, [1280, 960]);
            intro.inspection_cursor(point, [1280, 960]);
            assert!(!heard(&mut mixer), "captured reentry remains silent");
            intro.inspection_cursor(off, [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, false);
            intro.inspection_mouse(MouseButton::Left, true);
            assert!(!heard(&mut mixer), "press outside has no target");
            intro.inspection_cursor(point, [1280, 960]);
            assert!(
                heard(&mut mixer),
                "first held entry admits and captures a button"
            );
            intro.inspection_cursor(off, [1280, 960]);
            intro.inspection_cursor(point, [1280, 960]);
            assert!(!heard(&mut mixer));
            intro.inspection_cursor(off, [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, false);
            intro.inspection_cursor(point, [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, true);
            assert!(heard(&mut mixer), "a new physical press can sound again");
            intro.inspection_cursor(off, [1280, 960]);
            intro.inspection_mouse(MouseButton::Left, false);
            // 43c8e0: both pending and visible secondary captions retire on
            // right press, including a press/release between presentation ticks.
            for ticks in [12, 26] {
                intro.inspection_cursor(point, [1280, 960]);
                let view = intro.inspection.as_mut().unwrap();
                let child = view
                    .panel_tooltip(intro.menu.as_ref().unwrap(), &[])
                    .unwrap();
                view.camera_focus
                    .show_child(child.0, child.1, false)
                    .unwrap();
                for _ in 0..ticks {
                    view.camera_focus.advance();
                }
                intro.inspection_mouse(MouseButton::Right, true);
                intro.inspection_cursor(point, [1280, 960]);
                let view = intro.inspection.as_ref().unwrap();
                assert!(
                    view.panel_tooltip(intro.menu.as_ref().unwrap(), &[])
                        .is_none()
                );
                assert!(view.camera_focus.caption().is_none());
                assert!(view.tooltip_state.is_none());
                intro.inspection_mouse(MouseButton::Right, false);
                let view = intro.inspection.as_mut().unwrap();
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                for _ in 0..25 {
                    view.camera_focus.advance();
                }
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                assert!(view.tooltip_state.is_none());
                view.camera_focus.advance();
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                assert_eq!(view.tooltip_state.unwrap().0, child.1);
                view.camera_focus.clear_child();
            }
            intro
                .menu
                .as_mut()
                .unwrap()
                .locator_caption_test_assets()
                .property_lease_available[0] = true;
            let view = intro.inspection.as_mut().unwrap();
            view.detail_bounds = [400., 400., 420., 420.];
            view.details_visible = true;
            view.selected = Some(crate::selection::Hit {
                category: 0,
                building: None,
            });
            view.block_information = Some(panel_tooltip_tests::caption_report());
            view.toolbar_bounds = [
                [10., 100., 30., 120.],
                [10., 130., 30., 150.],
                [10., 160., 30., 180.],
            ];
            intro.assets.selection.blocks = panel_tooltip_tests::caption_blocks();
            intro.inspection_cursor([40., 280.], [1280, 960]);
            for down in [true, false] {
                intro.inspection_mouse(MouseButton::Left, down);
            }
            let view = intro.inspection.as_mut().unwrap();
            assert!(!view.utility_report.property_offer_open());
            camera_live::focus::present(view, &intro.assets, intro.menu.as_ref(), &intro.renderer)
                .unwrap();
            for _ in 0..26 {
                view.camera_focus.advance();
            }
            camera_live::focus::present(view, &intro.assets, intro.menu.as_ref(), &intro.renderer)
                .unwrap();
            assert_eq!(
                view.tooltip_state.unwrap().0,
                crate::locator::toolbar_collapse::Action::Lease.tooltip()
            );
            let locator = intro.menu.as_mut().unwrap().locator_caption_test_assets();
            locator.city_layout.buttons[0] = [100., 100., 120., 120.];
            locator.city_layout.buttons[1] = [130., 100., 150., 120.];
            locator.property_lease_available.fill(true);
            for (category, id) in [(1, 1806), (4, 1809), (5, 1813)] {
                intro.assets.selection.blocks[0].id = category;
                let view = intro.inspection.as_mut().unwrap();
                let report = view.block_information.as_mut().unwrap();
                report.categories[category] = None;
                report.railroads = Some(crate::utility_report::Railroads {
                    totals: [0.; 4],
                    freight: 0.,
                });
                view.camera_focus.clear_child();
                intro.inspection_cursor([280., 220.], [1280, 960]);
                for down in [true, false] {
                    intro.inspection_mouse(MouseButton::Left, down);
                }
                let view = intro.inspection.as_mut().unwrap();
                assert_eq!(
                    view.panel_tooltip(
                        intro.menu.as_ref().unwrap(),
                        &intro.assets.selection.blocks
                    )
                    .unwrap()
                    .1,
                    id
                );
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                for _ in 0..26 {
                    view.camera_focus.advance();
                }
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                assert_eq!(view.tooltip_state.unwrap().0, id);
            }
            let (business, operations) = crate::business_view::caption_input_fixture();
            *intro.menu.as_mut().unwrap().business_caption_test_assets() = business;
            intro.inspection.as_mut().unwrap().operations = operations;
            for (point, id) in [
                ([40., 80.], 31),
                ([40., 130.], 60),
                ([40., 180.], 90),
                ([40., 230.], 86),
                ([40., 280.], 89),
                ([40., 330.], 61),
                ([180., 420.], 1162),
                ([240., 420.], 1164),
            ] {
                let view = intro.inspection.as_mut().unwrap();
                view.operations.mode = 0;
                view.camera_focus.clear_child();
                intro.inspection_cursor(point, [1280, 960]);
                let view = intro.inspection.as_mut().unwrap();
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                for _ in 0..26 {
                    view.camera_focus.advance();
                }
                camera_live::focus::present(
                    view,
                    &intro.assets,
                    intro.menu.as_ref(),
                    &intro.renderer,
                )
                .unwrap();
                assert_eq!(view.tooltip_state.unwrap().0, id);
                for down in [true, false] {
                    intro.inspection_mouse(MouseButton::Left, down);
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; all save and pointer data is invented"]
fn save_confirmation_right_button_suppresses_left_reply() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("SAVE_RIGHT_POINTER");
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
            }).unwrap();
            let mut intro = input_host(assets, &scratch.0);
            let mut view = camera_live::host_primary_containing_tests::inspection_products(
                Scene::routing_test_fixture(), [0.; 4], [0.; 4], [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            );
            view.game_options.open(true);
            intro.inspection = Some(view);
            intro.menu = Some(crate::menu::Menu::routing_test_fixture(&scratch.0));
            let bounds = intro.menu.as_ref().unwrap()
                .frontend_prompt_assets().frontend_dialog_buttons(2);
            assert_eq!(bounds.len(), 2);
            for delete in [false, true] {
                for b in bounds.iter().take(2).copied() {
                    for interrupt in [false, true] {
                        intro.inspection.as_mut().unwrap().save_dialog =
                            crate::save_dialog::scroll_test_support::confirmation(delete);
                        // Intro's pointer space is twice the dialog's logical space.
                        intro.inspection.as_mut().unwrap().pointer =
                            Some([(b[0] + b[2]) as i32, (b[1] + b[3]) as i32]);
                        if interrupt { intro.inspection_mouse(MouseButton::Left, true); }
                        intro.inspection_mouse(MouseButton::Right, true);
                        if !interrupt { intro.inspection_mouse(MouseButton::Left, true); }
                        intro.inspection_mouse(MouseButton::Left, false);
                        assert!(intro.inspection.as_ref().unwrap().save_dialog.generic_prompt().is_some(),
                            "Right must suppress both reply buttons and cancel an earlier left capture");
                        intro.inspection_mouse(MouseButton::Right, false);
                        intro.inspection_mouse(MouseButton::Left, false);
                        assert!(intro.inspection.as_ref().unwrap().save_dialog.generic_prompt().is_some(),
                            "releasing Right must not revive the old left capture");
                        intro.inspection_mouse(MouseButton::Left, true);
                        intro.inspection_mouse(MouseButton::Left, false);
                        assert!(intro.inspection.as_ref().unwrap().save_dialog.generic_prompt().is_none(),
                            "a fresh ordinary click must still activate the reply");
                    }
                }
            }
        }).unwrap().join().unwrap();
}

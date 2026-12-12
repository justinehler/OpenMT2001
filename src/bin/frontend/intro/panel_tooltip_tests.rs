//! Real city/report/layout and caption presenter; no window event loop.
use super::*;

#[test]
#[ignore = "supplied v1.4 city, panel/font assets and GPU"]
fn live_city_panel_tooltips_wait_for_26_interface_updates() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let path = openmt2001::fixtures::path;
            let scratch = openmt2001::fixtures::ScratchDirectory::new("PANEL_TOOLTIPS");
            let root = scratch.0.clone();
            let mut assets = Assets::load(Paths {
                offline_seed: Some(0),
                compatibility: crate::compatibility::Mode::StrictV14,
                installer: path("INSTALLER"),
                ffmpeg: openmt2001::fixtures::ffmpeg(),
                scene: path("SCENE"),
                executable: path("EXE"),
                map: path("INTRO_MAP"),
                quality: Some("low".into()),
                language: path("LANGUAGE"),
                profile_root: root.join("profiles"),
                save_root: root.join("saves"),
            })
            .unwrap();
            let menu = crate::menu::Menu::new(assets.menu.take().unwrap());
            let (loaded, session) = assets
                .inputs
                .fresh_preview(
                    camera_producer_live_tests::setup(&assets.inputs),
                    fresh_city_camera().0,
                    &mut SnapshotCache::default(),
                )
                .unwrap();
            let mut view = Inspection::camera_refresh_test_fixture(
                &assets.inputs,
                loaded.scene.into_full(),
                &assets.navigation,
            );
            view.block_information = loaded.block_information;
            view.comparison = loaded.comparison.map(crate::comparison::View::new);
            let category = assets
                .selection
                .blocks
                .iter()
                .position(|block| {
                    view.block_information.as_ref().unwrap().categories[block.id].is_some()
                })
                .unwrap();
            view.selected = Some(crate::selection::Hit {
                category,
                building: None,
            });
            view.utility_report.select(Some(category));
            let mut graph = camera_live::ui_graph::refresh_fixture([0; 600]);
            graph
                .panel_mut(camera_live::ui_graph::PanelId::A)
                .unwrap()
                .requested = 1;
            view.ui_graph = Some(graph);
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            let packed = openmt2001::packed_language::PackedLanguage::load(
                &assets.inputs.language.join("tycoon"),
            )
            .unwrap();
            let index = openmt2001::archive::ArchiveIndex::parse(
                &assets.inputs.directory,
                assets.inputs.archive.len() as u64,
            )
            .unwrap();
            let entry = index
                .find("gamedata2/brand_new_panels/stats_panel.tm")
                .unwrap();
            let mesh = openmt2001::mesh::CachedMesh::parse(
                &assets.inputs.archive
                    [entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .unwrap();
            let comparison_toggle = openmt2001::ui_mesh::regions(&mesh, 9).unwrap()[57].bounds;
            for (case, (bounds, id)) in [
                (menu.locator_assets().city_layout.buttons[0], 1157),
                (menu.locator_assets().city_layout.buttons[4], 1161),
                (view.detail_bounds, 2),
                (comparison_toggle, 2),
            ]
            .into_iter()
            .enumerate()
            {
                if case == 3 {
                    // The retained comparison view uses the legacy HUD gates.
                    view.ui_graph = None;
                }
                let [l, t, r, b] = bounds;
                view.pointer = Some([(l + r) as i32, (t + b) as i32]);
                assert_eq!(
                    view.panel_tooltip(&menu, &assets.selection.blocks)
                        .unwrap()
                        .1,
                    id
                );
                assert!(!packed.row(id).unwrap().is_empty());
                camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer).unwrap();
                assert!(view.tooltip.is_none());
                for _ in 0..25 {
                    camera_live::upper_f::central_focus_tail(&mut view);
                    camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer)
                        .unwrap();
                    assert!(view.tooltip.is_none());
                }
                camera_live::upper_f::central_focus_tail(&mut view);
                camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer).unwrap();
                assert_eq!(
                    view.tooltip_state,
                    Some((id, view.pointer.unwrap().map(|v| v / 2)))
                );
                assert!(view.tooltip.is_some());
            }
            let mut host = crate::live_host::Host::new(view.camera.eye);
            host.begin_presentation(&session).unwrap();
            view.live_status = Some(host.status(&session));
            view.ui_graph = None;
            // 48dca0 followed by 48dd40: Tutorial 1 keeps control76 enabled
            // for both packing and reopening, despite the bulk-disable state.
            for tutorial in [false, true] {
                let status = view.live_status.as_mut().unwrap();
                status.tutorial_session = tutorial;
                status.tutorial_controls.all_disabled = tutorial;
                status.tutorial_enabled_controls = if tutorial { vec![76] } else { vec![] };
                if tutorial {
                    use openmt2001::lua4::Value;
                    view.prompts.submit(
                        openmt2001::prompt_queue::script_request(
                            &[Value::Number(31.), Value::Number(32.), Value::Number(13.)],
                            true,
                            false,
                        )
                        .unwrap(),
                    );
                    assert!(view.prompts.request().is_some());
                    assert!(!view.prompts.blocks_controls());
                    // 4c2ba0: neither the message nor the disabled controls
                    // stop world captions away from a window.
                    let covered = |p: [i32; 2]| {
                        menu.prompt_assets()
                            .input_occupied(p.map(|v| v as f32 * 0.5), [0.; 2])
                    };
                    let grid = || (0..48).flat_map(|y| (0..64).map(move |x| [x * 32, y * 32]));
                    view.pointer = grid().find(|p| covered(*p));
                    assert!(view.pointer.is_some());
                    assert!(
                        view.world_caption_pointer(&assets.time_panel, Some(&menu))
                            .is_none()
                    );
                    assert!(grid().any(|p| {
                        view.pointer = Some(p);
                        !covered(p)
                            && view
                                .world_caption_pointer(&assets.time_panel, Some(&menu))
                                .is_some()
                    }));
                }
                for open in [true, false] {
                    view.comparison.as_mut().unwrap().state.open = open;
                    let frame = if open { 9 } else { 0 };
                    let [l, t, r, b] =
                        openmt2001::ui_mesh::regions(&mesh, frame).unwrap()[57].bounds;
                    view.pointer = Some([(l + r) as i32, (t + b) as i32]);
                    let id = if open { 2 } else { 1 };
                    assert!(view.control_cursor_hover(&menu, &assets.selection.blocks));
                    assert_eq!(
                        view.panel_tooltip(&menu, &assets.selection.blocks),
                        Some((camera_live::focus::ChildKey::ComparisonToggle, id))
                    );
                    camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer)
                        .unwrap();
                    for _ in 0..26 {
                        camera_live::upper_f::central_focus_tail(&mut view);
                    }
                    camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer)
                        .unwrap();
                    assert_eq!(view.tooltip_state.unwrap().0, id);
                    assert!(view.tooltip.is_some());
                }
                if tutorial {
                    view.live_status
                        .as_mut()
                        .unwrap()
                        .tutorial_enabled_controls
                        .clear();
                    assert!(!view.control_cursor_hover(&menu, &assets.selection.blocks));
                    assert!(
                        view.panel_tooltip(&menu, &assets.selection.blocks)
                            .is_none()
                    );
                    view.prompts = Default::default();
                }
            }
            // The main panel's collapsed toggle already advertises its reopen
            // caption in ordinary play; it is independent of comparison state.
            view.live_status.as_mut().unwrap().tutorial_session = false;
            view.live_status
                .as_mut()
                .unwrap()
                .tutorial_controls
                .all_disabled = false;
            view.details_visible = false;
            let [l, t, r, b] = view.detail_bounds;
            view.pointer = Some([(l + r) as i32, (t + b) as i32]);
            assert!(view.control_cursor_hover(&menu, &assets.selection.blocks));
            assert_eq!(
                view.panel_tooltip(&menu, &assets.selection.blocks),
                Some((camera_live::focus::ChildKey::MainToggle, 1))
            );
            let compass = view.navigation_bounds;
            let graph = [compass[0] + 38., compass[1], compass[2] + 38., compass[3]];
            for (bounds, id) in [
                (menu.card_assets().entry, 1489),
                (compass, 1142),
                (graph, 1681),
            ] {
                let [l, t, r, b] = bounds;
                view.pointer = Some([(l + r) as i32, (t + b) as i32]);
                assert_eq!(
                    view.hud_tooltip(&assets.time_panel, Some(&menu)).unwrap().1,
                    id
                );
                assert!(!packed.row(id).unwrap().is_empty());
                camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer).unwrap();
                assert!(view.tooltip.is_none());
                for _ in 0..25 {
                    view.camera_focus.advance();
                    camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer)
                        .unwrap();
                    assert!(view.tooltip.is_none());
                }
                view.camera_focus.advance();
                camera_live::focus::present(&mut view, &assets, Some(&menu), &renderer).unwrap();
                assert_eq!(
                    view.tooltip_state,
                    Some((id, view.pointer.unwrap().map(|v| v / 2)))
                );
            }
            drop(session);
        })
        .unwrap()
        .join()
        .unwrap();
}

// Synthetic CPU coverage of the caption producers shared by both presenters.
fn caption_view() -> Inspection {
    camera_live::host_primary_containing_tests::inspection_products(
        Scene::routing_test_fixture(),
        [0.; 4],
        [0.; 4],
        [40., 40., 80., 80.],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    )
}

#[test]
fn right_hold_excludes_main_child_and_reentry_requires_new_dwell() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CAPTION_CPU");
            let menu = crate::menu::Menu::routing_test_fixture(&scratch.0);
            let mut view = caption_view();
            view.pointer = Some([120, 120]);
            let child = view.panel_tooltip(&menu, &[]).unwrap();
            for ticks in [12, 26] {
                view.camera_focus
                    .show_child(child.0, child.1, false)
                    .unwrap();
                for _ in 0..ticks {
                    view.camera_focus.advance();
                }
                assert_eq!(view.camera_focus.caption().is_some(), ticks == 26);
                view.toolbar_right_held = true;
                assert_eq!(view.panel_tooltip(&menu, &[]), None);
                view.camera_focus.clear_child();
                assert_eq!(view.camera_focus.caption(), None);
                view.toolbar_right_held = false;
                let next = view.panel_tooltip(&menu, &[]).unwrap();
                view.camera_focus.show_child(next.0, next.1, false).unwrap();
                for _ in 0..25 {
                    view.camera_focus.advance();
                }
                assert_eq!(view.camera_focus.caption(), None);
                view.camera_focus.advance();
                assert_eq!(view.camera_focus.caption(), Some(child.1));
                view.camera_focus.clear_child();
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

pub(super) fn caption_report() -> crate::block_information::Report {
    crate::block_information::Report {
        initialized: true,
        land_rent: vec![vec![]; 52],
        utilities: crate::utility_report::Report {
            groups: std::array::from_fn(|_| vec![]),
            total: [0.; 4],
            projections: [[0.; 4]; 4],
        },
        utility_categories: [1, 2, 3, 4],
        railroad_categories: [5, 6, 7, 8],
        railroads: None,
        owners: [0; 52],
        leases: [0; 52],
        categories: (0..52).map(|_| Some(vec![])).collect(),
        names: vec![b"Alpha Street".to_vec(); 52],
        title_colors: [0; 52],
        businesses: None,
        lease_available: [false; 52],
        build_available: [false; 52],
    }
}
pub(super) fn caption_blocks() -> Vec<openmt2001::board::Block> {
    vec![openmt2001::board::Block {
        id: 0,
        name: "Alpha Street".into(),
        text_id: 0,
        kind: 1,
        center: [0.; 2],
        size: [80.; 2],
        pavement_color: 0,
        flags: 0,
        street_sides: 0,
    }]
}
#[test]
fn unavailable_lease_has_caption_without_activation_or_tutorial_admission() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            use crate::locator::toolbar_collapse::Action;
            let scratch = openmt2001::fixtures::ScratchDirectory::new("LEASE_CAPTION_CPU");
            let mut menu = crate::menu::Menu::routing_test_fixture(&scratch.0);
            menu.locator_caption_test_assets().property_lease_available[0] = true;
            let blocks = caption_blocks();
            let mut view = caption_view();
            view.selected = Some(crate::selection::Hit {
                category: 0,
                building: None,
            });
            view.block_information = Some(caption_report());
            view.toolbar_bounds = [
                [10., 100., 30., 120.],
                [10., 130., 30., 150.],
                [10., 160., 30., 180.],
            ];
            view.pointer = Some([40, 280]);
            assert_eq!(view.toolbar_tooltip(&menu, &blocks), Some(Action::Lease));
            assert_eq!(view.toolbar_target(&menu, &blocks), None);
            let policy = view.toolbar_policy(&menu, &blocks, true).unwrap();
            for down in [true, false] {
                assert_eq!(
                    view.toolbar_input
                        .mouse(policy, view.toolbar_bounds, Some([20., 140.]), down)
                        .1,
                    None
                );
            }
            view.toolbar_right_held = true;
            assert_eq!(view.toolbar_tooltip(&menu, &blocks), None);
            view.toolbar_right_held = false;
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.tutorial_session = true;
            status.player_panels[0] = true;
            view.live_status = Some(status);
            assert_eq!(view.toolbar_tooltip(&menu, &blocks), None);
            view.live_status
                .as_mut()
                .unwrap()
                .tutorial_enabled_controls
                .push(Action::Lease.tutorial());
            assert_eq!(view.toolbar_tooltip(&menu, &blocks), Some(Action::Lease));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn special_report_tab_uses_class_caption_and_respects_hidden_tabs() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("SPECIAL_CAPTION_CPU");
            let mut menu = crate::menu::Menu::routing_test_fixture(&scratch.0);
            let layout = menu.locator_caption_test_assets();
            layout.city_layout.buttons[0] = [100., 100., 120., 120.];
            layout.city_layout.buttons[1] = [130., 100., 150., 120.];
            layout.property_lease_available.fill(true);
            let mut report = caption_report();
            report.railroads = Some(crate::utility_report::Railroads {
                totals: [0.; 4],
                freight: 0.,
            });
            for category in 1..=8 {
                report.categories[category] = None;
            }
            let mut view = caption_view();
            view.block_information = Some(report);
            let mut blocks = caption_blocks();
            for (category, id) in [
                (0, 1158),
                (1, 1806),
                (2, 1807),
                (3, 1808),
                (4, 1809),
                (5, 1813),
                (8, 1813),
            ] {
                blocks[0].id = category;
                view.selected = Some(crate::selection::Hit {
                    category: 0,
                    building: None,
                });
                view.pointer = Some([280, 220]);
                assert_eq!(
                    view.panel_tooltip(&menu, &blocks),
                    Some((camera_live::focus::ChildKey::MainTab(1), id))
                );
                view.pointer = Some([220, 220]);
                assert_eq!(view.panel_tooltip(&menu, &blocks).unwrap().1, 1157);
            }
            blocks[0].id = 1;
            menu.locator_caption_test_assets().property_lease_available[1] = false;
            view.pointer = Some([280, 220]);
            assert_eq!(view.panel_tooltip(&menu, &blocks), None);
            menu.locator_caption_test_assets().property_lease_available[1] = true;
            view.utility_report.open_property_offer(1);
            assert_eq!(view.panel_tooltip(&menu, &blocks), None);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn business_modes_and_information_choices_have_admitted_caption_targets() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("BUSINESS_CAPTION_CPU");
            let mut menu = crate::menu::Menu::routing_test_fixture(&scratch.0);
            let (assets, operations) = crate::business_view::caption_input_fixture();
            *menu.business_caption_test_assets() = assets;
            let mut view = caption_view();
            view.operations = operations;
            for (target, point, id) in [
                (0, [40, 80], 31),
                (1, [40, 130], 60),
                (2, [40, 180], 90),
                (3, [40, 230], 86),
                (4, [40, 280], 89),
                (5, [40, 330], 61),
                (100, [180, 420], 1162),
                (101, [240, 420], 1164),
            ] {
                view.operations.mode = 0;
                view.pointer = Some(point);
                let child = view.panel_tooltip(&menu, &[]).unwrap();
                assert_eq!(
                    child,
                    (camera_live::focus::ChildKey::BusinessControl(target), id)
                );
                view.camera_focus.show_child(child.0, id, false).unwrap();
                for _ in 0..25 {
                    view.camera_focus.advance();
                }
                assert!(view.camera_focus.caption().is_none());
                view.camera_focus.advance();
                assert_eq!(view.camera_focus.caption(), Some(id));
                // The same management edge dispatcher used by Intro reaches these controls.
                for down in [true, false] {
                    assert!(input::management::mouse(
                        &mut view,
                        menu.business_assets(),
                        winit::event::MouseButton::Left,
                        down
                    ));
                }
                view.camera_focus.clear_child();
            }
            view.operations.mode = 0;
            view.pointer = Some([40, 130]);
            view.operations
                .inspection
                .as_mut()
                .unwrap()
                .permissions
                .modes[1] = false;
            assert_eq!(view.panel_tooltip(&menu, &[]), None);
            assert!(
                !view
                    .operations
                    .enabled_cursor_hover(menu.business_assets(), Some([20., 65.]))
            );
            view.operations
                .inspection
                .as_mut()
                .unwrap()
                .permissions
                .modes[1] = true;
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.player_panels[0] = true;
            status.tutorial_session = true;
            view.live_status = Some(status);
            assert_eq!(view.panel_tooltip(&menu, &[]), None);
            view.live_status
                .as_mut()
                .unwrap()
                .tutorial_enabled_controls
                .push(10);
            assert_eq!(view.panel_tooltip(&menu, &[]).unwrap().1, 60);
            view.toolbar_right_held = true;
            assert_eq!(view.panel_tooltip(&menu, &[]), None);
        })
        .unwrap()
        .join()
        .unwrap();
}

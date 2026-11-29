//! Real city/report/layout and caption presenter; no window event loop.
use super::*;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "supplied v1.4 city, panel/font assets and GPU"]
fn live_city_panel_tooltips_wait_for_26_interface_updates() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let path = openmt2001::fixtures::path;
            let root = openmt2001::fixtures::scratch("PANEL_TOOLTIPS")
                .join(format!("city-panel-tooltips-{}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            let _scratch = Scratch(root.clone());
            let mut assets = Assets::load(Paths {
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
                loaded.scene,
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
            for (case, (bounds, id, text)) in [
                (
                    menu.locator_assets().city_layout.buttons[0],
                    1157,
                    "Block Information",
                ),
                (
                    menu.locator_assets().city_layout.buttons[4],
                    1161,
                    "Buy-Out Price / Selling Price",
                ),
                (view.detail_bounds, 2, "Close Panel"),
                (comparison_toggle, 2, "Close Panel"),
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
                let expected: Vec<_> = text.bytes().map(|b| b - 32).collect();
                assert_eq!(packed.row(id).unwrap(), expected);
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
            let compass = view.navigation_bounds;
            let graph = [compass[0] + 38., compass[1], compass[2] + 38., compass[3]];
            for (bounds, id, text) in [
                (menu.card_assets().entry, 1489, "Card"),
                (compass, 1142, "City View"),
                (graph, 1681, "Graph Information"),
            ] {
                let [l, t, r, b] = bounds;
                view.pointer = Some([(l + r) as i32, (t + b) as i32]);
                assert_eq!(
                    view.hud_tooltip(&assets.time_panel, Some(&menu)).unwrap().1,
                    id
                );
                assert_eq!(
                    packed.row(id).unwrap(),
                    text.bytes().map(|b| b - 32).collect::<Vec<_>>()
                );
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

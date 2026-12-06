use super::*;

pub(super) fn synthetic_assets() -> Assets {
    let mut assets = Assets {
        base: Vec::new(),
        property_base: Vec::new(),
        welcome_body_bounds: std::array::from_fn(|_| 0.),
        welcome_version: "1.4".into(),
        property_title_bounds: std::array::from_fn(|_| 0.),
        property_title_action_bounds: std::array::from_fn(|_| 0.),
        property_title_text_bounds: std::array::from_fn(|_| 0.),
        navigator_title_bounds: std::array::from_fn(|_| 0.),
        property_title_icon: Surface::solid(),
        citizen_title_icon: Surface::solid(),
        property_title_fonts: Vec::new(),
        property_title_tab: Vec::new(),
        icon: Surface::solid(),
        player_icon: Surface::solid(),
        city_icon: Surface::solid(),
        poll_icon: Surface::solid(),
        city_tabs: std::array::from_fn(|_| Surface::solid()),
        locator_tabs: std::array::from_fn(|_| Surface::solid()),
        owned_eligible: std::array::from_fn(|_| false),
        utility_tabs: std::array::from_fn(|_| Surface::solid()),
        property_tabs: std::array::from_fn(|_| Surface::solid()),
        property_side_icons: std::array::from_fn(|_| Surface::solid()),
        property_side_bounds: std::array::from_fn(|_| std::array::from_fn(|_| 0.)),
        toolbar_transition_frames: Default::default(),
        toolbar_closed_base: Vec::new(),
        toolbar_disabled: Surface::solid(),
        offer_buttons: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        display: [640, 480],
        offer_arrows: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        period_arrows: std::array::from_fn(|_| {
            std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid()))
        }),
        period_bounds: std::array::from_fn(|_| std::array::from_fn(|_| 0.)),
        amount_bounds: std::array::from_fn(|_| 0.),
        amount_arrow_bounds: std::array::from_fn(|_| std::array::from_fn(|_| 0.)),
        offer_button_bounds: std::array::from_fn(|_| 0.),
        rights_button_bounds: std::array::from_fn(|_| 0.),
        rights_fonts: Vec::new(),
        rights_tab: Vec::new(),
        offer_button_fonts: Vec::new(),
        offer_button_tab: Vec::new(),
        currency_suffix: false,
        property_lease_available: std::array::from_fn(|_| false),
        player_buttons: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        city_layout: ui::MppModes {
            buttons: [[0.; 4]; 6],
            icons: [[0.; 4]; 4],
            header: [0.; 4],
        },
        city_header: std::array::from_fn(|_| 0.),
        city_tab_sizes: [[0; 2]; 3],
        city_button_sizes: [[0; 2]; 3],
        city_modes: ui::MppModes {
            buttons: [[0.; 4]; 6],
            icons: [[0.; 4]; 4],
            header: [0.; 4],
        },
        city_tab_size: [0; 2],
        city_button_size: [0; 2],
        city_slider_widths: [16, 19, 25],
        people_selector: std::array::from_fn(|_| 0.),
        tab_backings: std::array::from_fn(|_| Surface::solid()),
        strip_tabs: std::array::from_fn(|_| Surface::solid()),
        main_window: std::array::from_fn(|_| 0.),
        prestige_star: Surface::solid(),
        people_dot: Surface::solid(),
        rights_icon: Surface::solid(),
        poll_marker: Surface::solid(),
        people_palette: std::array::from_fn(|_| 0),
        text_palette: std::array::from_fn(|_| 0),
        people_arrows: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        ownership_icons: std::array::from_fn(|_| Surface::solid()),
        ownership_fonts: Vec::new(),
        ownership_tab: Vec::new(),
        ownership_label_widths: std::array::from_fn(|_| 0.),
        short_labels: std::array::from_fn(|_| Vec::new()),
        ownership_report_labels: std::array::from_fn(|_| Vec::new()),
        civic_icons: std::array::from_fn(|_| None),
        ownership_styles: std::array::from_fn(|_| (0, None)),
        star_size: std::array::from_fn(|_| 0),
        star_bias: 0.,
        category_centers: std::array::from_fn(|_| std::array::from_fn(|_| 0.)),
        icon_backgrounds: std::array::from_fn(|_| Surface::solid()),
        city_icon_backgrounds: std::array::from_fn(|_| Surface::solid()),
        fonts: Vec::new(),
        tab: Vec::new(),
        strings: Vec::new(),
        order: std::array::from_fn(|_| 0),
        citizen_business_labels: [0; 45],
        owner_palette: std::array::from_fn(|_| 0),
        commodity_order: std::array::from_fn(|_| 0),
        memberships: std::array::from_fn(|_| 0),
        block_labels: std::array::from_fn(|_| Vec::new()),
        title_labels: std::array::from_fn(|_| Vec::new()),
        board_currency: Vec::new(),
        bounds: std::array::from_fn(|_| 0.),
        report_bounds: [[0.; 4]; 2],
        list: std::array::from_fn(|_| 0.),
        scrollbar: std::array::from_fn(|_| 0.),
        scrollbar_textures: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
    };
    assets.city_layout.buttons =
        std::array::from_fn(|i| [40. + i as f32 * 30., 30., 65. + i as f32 * 30., 45.]);
    assets.city_modes.buttons = assets.city_layout.buttons;
    assets.bounds = [30., 20., 195., 300.];
    assets.people_selector = [35., 60., 190., 75.];
    assets.people_arrows = std::array::from_fn(|_| {
        std::array::from_fn(|_| {
            let mut s = Surface::solid();
            s.width = 8;
            s.height = 8;
            s
        })
    });
    assets
}

#[test]
fn strategic_cache_uses_parent_rectangle_including_closed_strip_and_strict_x_edges() {
    let mut assets = synthetic_assets();
    assets.report_bounds = [[5., 5., 200., 300.], [5., 50., 30., 150.]];
    let mut state = super::refresh_ui_tests::fresh();
    assert!(assets.report_contains(&state, Some([40, 200])));
    assert!(!assets.report_contains(&state, Some([200, 200])));
    assert!(!assets.report_contains(&state, Some([10, 200])));
    assert!(!assets.report_contains(&state, Some([60, 200])));
    assert!(assets.report_contains(&state, Some([40, 100])));
    assert!(assets.report_contains(&state, Some([40, 300])));
    assert!(!assets.report_contains(&state, None));
    state.open = true;
    assert!(assets.report_contains(&state, Some([200, 200])));
    assert!(!assets.report_contains(&state, Some([400, 200])));
    state.open = false;
    assert!(!assets.report_contains(&state, Some([200, 200])));
}

fn center(b: [f32; 4]) -> [i32; 2] {
    [(b[0] + b[2]) as i32, (b[1] + b[3]) as i32]
}

fn click(state: &mut Locator, assets: &Assets, scene: Option<&Scene>, point: [i32; 2]) {
    for pressed in [true, false] {
        if let Some(scene) = scene {
            state.mouse(assets, scene, Some(point), pressed);
        } else {
            state.mouse_input(assets, Some(point), pressed);
        }
    }
}

// Exercises the production hit test, press/release matching and page actions.
fn entries(state: &mut Locator, assets: &Assets, scene: Option<&Scene>) {
    let people = center(assets.city_modes.buttons[0]);
    let prestige = center(assets.city_modes.buttons[1]);
    let next = center(assets.people_arrow_bounds(true));
    let previous = center(assets.people_arrow_bounds(false));
    assert_eq!(state.people_mode, 0);
    click(state, assets, scene, next);
    assert_eq!(state.people_mode, 1);
    click(state, assets, scene, prestige);
    assert!(state.prestige_mode);
    click(state, assets, scene, people);
    assert_eq!(state.people_mode, 0, "People > Housing > Prestige > People");
    click(state, assets, scene, next);
    click(state, assets, scene, people);
    assert_eq!(state.people_mode, 0, "active People button");
    click(state, assets, scene, next);
    click(state, assets, scene, [32, 178]);
    assert!(state.player_info);
    click(state, assets, scene, [32, 130]);
    assert!(state.city_info);
    assert_eq!(state.people_mode, 0, "return from Player Information");
    click(state, assets, scene, next);
    click(state, assets, scene, [32, 130]);
    assert!(state.open, "the active side tab leaves the body visible");
    click(state, assets, scene, [32, 130]);
    assert!(state.open);
    assert_eq!(
        state.people_mode, 1,
        "showing retained People is not page selection"
    );
    click(state, assets, scene, previous);
    assert_eq!(state.people_mode, 0);
    click(state, assets, scene, previous);
    assert_eq!(state.people_mode, 3, "arrows wrap within a visit");
    click(state, assets, scene, next);
    assert_eq!(state.people_mode, 0);
}

#[test]
fn people_entry_pointer_routes_reset_only_on_page_selection() {
    let assets = synthetic_assets();
    let mut state = refresh_ui_tests::fresh();
    state.attach_people(crate::city_people::Report {
        initialized: true,
        markers: vec![],
        rows: vec![],
    });
    state.attach_prestige(Some(crate::city_prestige::Prestige {
        rows: vec![],
        values: [0.; 52],
        overlay_categories: vec![],
    }));
    state.player.players = vec![0];
    entries(&mut state, &assets, None);
    // A refreshed renderer shell is not a new visit; a cold shell is Shopping.
    state.people_mode = 2;
    let mut refreshed = refresh_ui_tests::fresh();
    refreshed.attach_people(state.city_people.clone().unwrap());
    refreshed.retain_ui_choices(&state, 17, 17).unwrap();
    assert_eq!(refreshed.people_mode, 2);
    assert_eq!(assets.people_state().unwrap().people_mode, 0);
}

#[test]
#[ignore = "requires original executable, archive, language, BuildFile and save"]
fn people_entry_original_assets_pointer_routes_and_report_reset() {
    use openmt2001::render_scene::{OriginalAssets, Request, Source, assemble};
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let exe = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let installer = openmt2001::fixtures::path("INSTALLER");
    let language = openmt2001::packed_language::PackedLanguage::load(
        &openmt2001::fixtures::path("LANGUAGE").join("tycoon"),
    )
    .unwrap();
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let assets = Assets::load(&index, &archive, &installer, &language.rows(), &exe).unwrap();
    let build = read("BUILD_FILE");
    let save = read("OPENMT2001_SAVE_ONE");
    let scene = assemble(Request {
        build_file: &build,
        source: Source::Save(&save),
        original: Some(OriginalAssets {
            executable: &exe,
            directory: &directory,
            archive: &archive,
        }),
        suncols: None,
        phase: None,
        camera: None,
        width: 1280,
        height: 960,
        animated: false,
    })
    .unwrap();
    let file = openmt2001::save::SaveFile::parse(&save).unwrap();
    let image = PeImage::parse(&exe).unwrap();
    let mut state = assets.state(&scene).unwrap().unwrap();
    state.attach_people(crate::city_people::Report::from_save(&file, &image).unwrap());
    state.attach_prestige(Some(
        crate::city_prestige::Prestige::from_save(
            &file,
            &openmt2001::board::Board::from_v14(&image).unwrap(),
        )
        .unwrap(),
    ));
    let report = |state: &Locator| {
        let mut fonts = assets.fonts.clone();
        let mut solid = Surface::solid();
        assets.people_report(state, &mut fonts, &mut solid).unwrap();
        (
            fonts.into_iter().map(|s| s.vertices).collect::<Vec<_>>(),
            solid.vertices,
        )
    };
    let shopping = report(&state);
    click(
        &mut state,
        &assets,
        Some(&scene),
        center(assets.people_arrow_bounds(true)),
    );
    assert_ne!(
        report(&state),
        shopping,
        "Housing changes caption and colour key"
    );
    click(
        &mut state,
        &assets,
        Some(&scene),
        center(assets.city_layout.buttons[0]),
    );
    entries(&mut state, &assets, Some(&scene));
    assert_eq!(report(&state), shopping, "caption and key reset together");
    let markers = &state.city_people.as_ref().unwrap().markers;
    assert!(!markers.is_empty());
    assert!(markers.iter().any(|m| m.colors[0] != m.colors[1]));
    assert!(
        markers
            .iter()
            .all(|m| m.colors[state.people_mode] == m.colors[0])
    );
}

#[test]
fn strategic_report_cache_uses_pointer_row_after_refresh_not_clicked_flags() {
    let assets = synthetic_assets();
    let mut state = super::refresh_ui_tests::fresh();
    state.open = true;
    state.city_info = true;
    state.prestige_mode = true;
    state.prestige = Some(crate::city_prestige::Prestige {
        rows: vec![
            crate::city_prestige::Row::Grade(5),
            crate::city_prestige::Row::Block(7),
        ],
        values: [0.; 52],
        overlay_categories: vec![7],
    });
    state.city_selection[0] = Some(9);
    let top = assets.city_report_layout().list.bounds[1] + 3.;
    let row = Some([20, ((top + report_text::ROW_PITCH + 1.) * 2.) as i32]);
    assert_eq!(state.report_cache_category(&assets, row), Some(7));
    state.city_selection[0] = None;
    assert_eq!(state.report_cache_category(&assets, row), Some(7));
    assert_eq!(
        state.report_cache_category(&assets, Some([20, (top * 2.) as i32])),
        None
    );
    *state.city_scroll_mut() = 1;
    assert_eq!(
        state.report_cache_category(&assets, Some([20, (top * 2.) as i32])),
        Some(7)
    );
}

#[test]
fn city_tab_icon_painter_replaces_loaded_geometry_at_each_resolution() {
    let mut assets = synthetic_assets();
    for display in [[1280, 960], [3840, 2160]] {
        let size = ui::city_tab_dimensions([[25, 25], [31, 31], [39, 39]], display);
        assets.city_modes = ui::mpp_modes([30., 29.6, 190., 300.], size).unwrap();
        for index in 0..4 {
            assets.city_tabs[index].vertices.clear();
            assets.city_tabs[index].alpha.clear();
            assets.city_tabs[index].quad(
                [[30., 30.], [30., 55.], [55., 55.], [55., 30.]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            let icon = assets.city_tab_icon(index);
            assert_eq!(icon.vertices.len(), 6, "only the resized quad is painted");
            assert_eq!(icon.alpha.len(), 6);
            let [l, t, r, b] = assets.city_modes.icons[index];
            assert!(
                icon.vertices
                    .iter()
                    .all(|v| v[0] >= l && v[0] <= r && v[1] >= t && v[1] <= b)
            );
            assert_eq!(
                assets.city_tabs[index].vertices.len(),
                6,
                "source remains reusable"
            );
        }
    }
}

#[test]
fn welcome_body_keeps_native_origin_pitch_and_wrapping() {
    let mut assets = synthetic_assets();
    assets.welcome_body_bounds = [10., 35., 66., 300.];
    assets.property_title_text_bounds = [10., 10., 66., 30.];
    assets.tab = ui::synthetic_text_font(6, 9);
    assets.property_title_tab = assets.tab.clone();
    assets.fonts = vec![Surface::solid(); 2];
    assets.property_title_fonts = assets.fonts.clone();
    assets.strings = vec![Vec::new(); 1421];
    let encode = |text: &[u8]| text.iter().map(|b| b - 32).collect::<Vec<_>>();
    assets.strings[1417] = encode(b"Title");
    assets.strings[1418] = encode(b"Game");
    assets.strings[1419] = encode(b"%f");
    assets.strings[1420] = encode(b"Select any block now");
    let surfaces = assets.welcome_surfaces().unwrap();
    // Empty base, icon, then the two body pages; no title pages.
    assert_eq!(surfaces.len(), 3);
    let body = &surfaces[1];
    let mut tops = body
        .vertices
        .as_chunks::<6>()
        .0
        .iter()
        .map(|glyph| glyph.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min))
        .collect::<Vec<_>>();
    tops.sort_by(f32::total_cmp);
    tops.dedup();
    // Game, version, blank row, and the same two instruction rows.
    assert_eq!(tops, [37.5, 48.5, 59.5, 70.5, 81.5]);
    assert_eq!(body.vertices.len(), (4 + 3 + 1 + 10 + 9) * 6);
    assert_eq!(body.vertices[0][0], 11.5, "keep horizontal inset");
}

#[test]
fn welcome_header_draws_the_icon_and_no_title_text() {
    let mut assets = synthetic_assets();
    assets.welcome_body_bounds = [10., 35., 66., 300.];
    assets.property_title_text_bounds = [10., 10., 66., 30.];
    assets.tab = ui::synthetic_text_font(6, 9);
    assets.property_title_tab = assets.tab.clone();
    assets.fonts = vec![Surface::solid(); 2];
    assets.property_title_fonts = assets.fonts.clone();
    assets.strings = vec![Vec::new(); 1421];
    let encode = |text: &[u8]| text.iter().map(|b| b - 32).collect::<Vec<_>>();
    assets.strings[1417] = encode(b"Heading");
    assets.strings[1418] = encode(b"Game");
    assets.strings[1419] = encode(b"%f");
    assets.strings[1420] = encode(b"Pick one");
    let with_title_text = assets.welcome_surfaces().unwrap();
    // The title string is ignored: an empty one gives the same draw list.
    assets.strings[1417].clear();
    let without_title_text = assets.welcome_surfaces().unwrap();
    assert_eq!(with_title_text.len(), without_title_text.len());
    for (a, b) in with_title_text.iter().zip(&without_title_text) {
        assert_eq!(a.vertices, b.vertices);
    }
    // Nothing is drawn inside the title text bounds except the icon.
    let [l, t, r, b] = assets.property_title_text_bounds;
    for surface in &with_title_text[1..] {
        for v in &surface.vertices {
            assert!(
                !(v[0] >= l && v[0] <= r && v[1] >= t && v[1] <= b),
                "text vertex {v:?} inside the title area"
            );
        }
    }
}

#[test]
fn welcome_caption_names_the_version_of_the_players_executable() {
    let line_for = |version: &str| {
        let mut assets = synthetic_assets();
        assets.strings = vec![Vec::new(); 1421];
        assets.strings[1419] = b"Release %f, ok".iter().map(|b| b - 32).collect();
        assets.welcome_version = version.into();
        let line = assets.welcome_version_line().unwrap();
        String::from_utf8(line.iter().map(|b| b + 32).collect()).unwrap()
    };
    assert_eq!(line_for("1.0"), "Release 1.0, ok");
    assert_eq!(line_for("1.2"), "Release 1.2, ok");
    assert_eq!(line_for("1.3"), "Release 1.3, ok");
    assert_eq!(line_for("1.4"), "Release 1.4, ok");
    assert_eq!(line_for("2.10"), "Release 2.10, ok");
}

#[test]
fn resident_color_mode_survives_city_overlay_switches_and_scene_refresh() {
    let assets = synthetic_assets();
    let scene = Scene::routing_test_fixture();
    let (_, mut state, _) = refresh_ui_tests::property_link_fixture(true);
    state.prestige_mode = false;
    state.player.players = vec![0];
    state.saved_panels = true;
    state.polls = Some(std::array::from_fn(|_| openmt2001::consumer_poll::Poll {
        counts: [0; 32],
        residents: 0,
    }));
    state.rights = Some(crate::city_rights::Rights {
        categories: [crate::city_rights::Category {
            mode: 0,
            owner: 0,
            remaining: 0,
        }; 52],
        owner_number: 1,
    });
    let next = center(assets.people_arrow_bounds(true));
    click(&mut state, &assets, Some(&scene), next);
    assert_eq!(state.people_mode, 1);
    assert!(!state.white_people(state.navigation_report_mode()));
    for mode in 1..=3 {
        click(
            &mut state,
            &assets,
            Some(&scene),
            center(assets.city_modes.buttons[mode]),
        );
        assert!(state.white_people(state.navigation_report_mode()));
        for tab in [[32, 178], [32, 226], [32, 274]] {
            click(&mut state, &assets, Some(&scene), tab);
            assert!(!state.city_info);
            assert!(state.white_people(state.navigation_report_mode()));
            let mut replacement = refresh_ui_tests::fresh();
            replacement
                .retain_refresh_ui_from(&state, [17; 2], &[], &[])
                .unwrap();
            assert!(replacement.white_people(replacement.navigation_report_mode()));
            click(&mut state, &assets, Some(&scene), [32, 130]);
            assert!(state.city_info);
        }
        click(
            &mut state,
            &assets,
            Some(&scene),
            center(assets.city_modes.buttons[0]),
        );
        assert!(!state.white_people(state.navigation_report_mode()));
    }
}

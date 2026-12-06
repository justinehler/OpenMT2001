use super::*;
use openmt2001::render_scene::{
    InitializedApartmentInspection, InspectionBuilding, SavedBusinessInspection,
};

fn font() -> Vec<u8> {
    let mut tab = vec![0; 4 + 96 * 44];
    tab[..4].copy_from_slice(&96u32.to_le_bytes());
    for glyph in 0..96 {
        let at = 4 + glyph * 44;
        tab[at + 32..at + 36].copy_from_slice(&6i32.to_le_bytes());
        tab[at + 36..at + 40].copy_from_slice(&9i32.to_le_bytes());
    }
    tab
}
fn encoded(s: &str) -> Vec<u8> {
    s.bytes().map(|b| b - 32).collect()
}
fn extent(pages: &[Surface]) -> [f32; 4] {
    pages
        .iter()
        .flat_map(|p| &p.vertices)
        .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, v| {
            [
                b[0].min(v[0]),
                b[1].min(v[1]),
                b[2].max(v[0]),
                b[3].max(v[1]),
            ]
        })
}
fn rgb(color: u32) -> [f32; 3] {
    [
        ((color >> 16) & 255) as f32 / 255.,
        ((color >> 8) & 255) as f32 / 255.,
        (color & 255) as f32 / 255.,
    ]
}

#[test]
fn lease_pill_uses_active_bank_art_and_integer_logical_dimensions() {
    let mut assets = people_entry_tests::synthetic_assets();
    assets.offer_buttons = [[88, 25], [109, 31], [150, 39]].map(|size| {
        std::array::from_fn(|_| {
            let mut surface = Surface::solid();
            [surface.width, surface.height] = size;
            surface
        })
    });
    assets.offer_button_fonts = vec![Surface::solid()];
    assets.offer_button_tab = font();
    // 4c0e70 selects the image bank; 4c71c0 selects the divisor.
    for (display, bank, size) in [
        ([640, 480], 0, [88., 25.]),
        ([800, 600], 1, [87., 24.]),
        ([1024, 768], 2, [93., 24.]),
        ([1280, 960], 0, [88., 25.]),
        ([1600, 1200], 1, [87., 24.]),
    ] {
        assert!(assets.update_city_header(display));
        assert!(!assets.update_city_header(display));
        let [l, t, r, b] = assets.offer_button_bounds;
        assert_eq!([r - l, b - t], size);
        assert_eq!(t, 117.);
        let expected_left = match size[0] as u32 {
            88 => 68.,
            87 => 69.,
            93 => 66.,
            _ => unreachable!(),
        };
        assert_eq!(l, expected_left);
        let mut output = Vec::new();
        assets.control_surface(
            &mut output,
            &assets.offer_buttons[ui::resolution_bank(display).0],
            &crate::utility_report::View::default(),
            35,
            assets.offer_button_bounds,
            false,
        );
        assert_eq!(output[0].width, assets.offer_buttons[bank][0].width);
        assert_eq!(extent(&output), assets.offer_button_bounds);
        let mut caption = assets.offer_button_fonts.clone();
        report_text::paint_title(
            &mut caption,
            &assets.offer_button_tab,
            assets.offer_button_bounds,
            &encoded("VEND CLAIM"),
            report_text::Align::Middle,
            0xffffffff,
        )
        .unwrap();
        let [cl, ct, cr, cb] = extent(&caption);
        assert!(((cl + cr) - (l + r)).abs() <= 2.);
        assert!(ct >= t && cb <= b);
        assert!(caption[0].vertices.iter().all(|v| v[3..6] == [1.; 3]));
        // The rights page builds the same image control at main.top + 20.
        let [rl, rt, rr, rb] = assets.rights_button_bounds;
        assert_eq!([rl, rr - rl, rb - rt], [l, size[0], size[1]]);
        assert_eq!(rt, assets.bounds[1] + 20.);
    }
}

#[test]
fn offer_pill_preserves_integer_size_at_a_fractional_origin() {
    // Authored coordinates exercise the f32 rounding that an integral-origin
    // fixture cannot expose. The expected vertices retain exact endpoints.
    assert_eq!(
        report_text::offer_button_bounds([21.6, 17.7, 199.5, 289.4], 117., [93, 24]),
        [63.6, 117., 156.6, 141.],
    );
}

#[test]
fn city_list_reserves_the_original_resolution_scrollbar_width() {
    let mut assets = people_entry_tests::synthetic_assets();
    for (display, width) in [
        ([640, 480], 16.),
        ([800, 600], 15.),
        ([1024, 768], 15.),
        ([1280, 960], 16.),
        ([1600, 1200], 15.),
    ] {
        assets.update_city_header(display);
        let layout = assets.city_report_layout();
        assert_eq!(layout.list.bounds[0], assets.bounds[0]);
        assert_eq!(layout.list.bounds[2], assets.bounds[2] - width);
        assert_eq!(layout.scrollbar[2] - layout.scrollbar[0], width);
        assert_eq!(layout.list.bounds[1], assets.bounds[1] + 40.);
        assert_eq!(layout.list.bounds[3], assets.bounds[3] - 5.);
    }
}

#[test]
fn locator_and_poll_captions_are_centred_and_white() {
    for (label, bounds, middle) in [
        ("SEEKER!", [32., 7., 187., 21.], true),
        ("MAGISTRATE VOTE", [32., 7., 187., 21.], true),
        ("Choose a field to vote.", [32., 32., 187., 48.], false),
        ("BRACKWELL QUARRY", [32., 23., 187., 35.], false),
    ] {
        let mut pages = vec![Surface::solid()];
        if middle {
            pages =
                navigator_report::paint_title(&pages, &font(), &encoded(label), bounds, 0xffffffff)
                    .unwrap();
        } else {
            paint_poll_caption(&mut pages, &font(), &encoded(label), bounds, 0xffffffff).unwrap();
        }
        let [l, _, r, _] = extent(&pages);
        assert!(
            ((l + r) - (bounds[0] + bounds[2])).abs() <= 2.,
            "{label}: {l}..{r}"
        );
        assert!(pages[0].vertices.iter().all(|v| v[3..6] == [1.; 3]));
    }
}

#[test]
fn locate_rows_use_large_font_green_headers_and_white_items() {
    assert_eq!(
        report_text::FONT_TABLE,
        "Standard/fonts/tahoma10bldnoantip.tab"
    );
    let layout = report_text::Layout {
        bounds: [30., 72., 170., 220.],
    };
    let mut palette = [0xffffffff; 18];
    palette[17] = 0xff28813a;
    palette[16] = 0xffeeffff;
    for label in ["Lodging Houses", "Morning Trades", "HERON WALK"] {
        let mut pages = vec![Surface::solid()];
        let mut solid = Surface::solid();
        paint_locate_row(
            &mut pages,
            &font(),
            &mut solid,
            &layout,
            0,
            &encoded(label),
            true,
            false,
            &palette,
        )
        .unwrap();
        assert_eq!(extent(std::slice::from_ref(&solid)), layout.heading(0));
        assert!(solid.vertices.iter().all(|v| v[3..6] == rgb(palette[17])));
        assert_eq!(extent(&pages)[3] - extent(&pages)[1], 9.);
    }
    let mut pages = vec![Surface::solid()];
    let mut solid = Surface::solid();
    paint_locate_row(
        &mut pages,
        &font(),
        &mut solid,
        &layout,
        1,
        &encoded("Kiosk"),
        false,
        false,
        &palette,
    )
    .unwrap();
    assert!(solid.vertices.is_empty());
    assert!(pages[0].vertices.iter().all(|v| v[3..6] == [1.; 3]));
    assert_eq!(extent(&pages)[3] - extent(&pages)[1], 9.);
}

#[test]
fn locate_row_centres_survive_integer_pointer_coordinates() {
    let layout = navigator_report::Layout {
        list: report_text::Layout {
            bounds: [30., 72.6, 170., 220.],
        },
        scrollbar: [174., 74., 190., 225.],
    };
    // The saved-flow test's former header.y + 24 lands above the second
    // font3 row after rounding the window coordinate, on a disabled header.
    let header_y = (layout.list.bounds[1] * 2. + 4.) as i32;
    let old_point = [33., (header_y + 24) as f32 / 2.];
    assert_eq!(layout.row_at(old_point), Some(0));
    for row in 0..layout.list.visible_rows() {
        let [l, t, r, b] = layout.list.line(row, false);
        let pointer = [(l + r) as i32, (t + b) as i32];
        assert_eq!(layout.row_at(pointer.map(|v| v as f32 / 2.)), Some(row));
    }
}

#[test]
fn locate_scrollbar_paints_the_entire_blue_track() {
    let pages = vec![Surface::solid()];
    let arrows = std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid()));
    let list = navigator_report::List {
        pages: &pages,
        tab: &font(),
        strings: &[],
        palette: &[0; 18],
        arrows: &arrows,
    };
    let layout = navigator_report::Layout {
        list: report_text::Layout {
            bounds: [30., 72., 170., 220.],
        },
        scrollbar: [174., 74., 190., 225.],
    };
    let out = list.paint_scrollbar(Surface::solid(), &layout, 100, 0, None, None);
    let (track, color) =
        ui::slider_background(ui::slider_track(layout.scrollbar, true), true, true);
    assert_eq!(color, 0xcc183088);
    assert_eq!(
        extent(&[Surface {
            vertices: out[0].vertices[..6].to_vec(),
            ..Surface::solid()
        }]),
        track
    );
    assert!(out[0].vertices[..6].iter().all(|v| v[3..6] == rgb(color)));
}

fn building(kind: u32, slot: usize, apartment: bool) -> InspectionBuilding {
    let mut record = [0; 0x220];
    record[4..8].copy_from_slice(&kind.to_le_bytes());
    record[0x210..0x214].copy_from_slice(&(slot as u32 + 1000).to_le_bytes());
    InspectionBuilding {
        category: slot % 52,
        category_position: 0,
        saved_slot: Some(slot),
        runtime_slot: Some(slot),
        lot: [0; 4],
        height: 1,
        kind: 0,
        quality: 0,
        saved_business: None,
        initialized_business: (!apartment).then_some(SavedBusinessInspection {
            slot,
            record,
            owner_character: Some(0),
            business_type: kind,
            name_text_id: 0,
            account: openmt2001::economy::BusinessAccount {
                cost_balance: 0.,
                balance: 0.,
            },
        }),
        initialized_apartment: apartment.then_some(InitializedApartmentInspection {
            slot,
            name_text_id: 0,
            record,
            owner_character: None,
        }),
        saved_owner_character: (!apartment).then_some(0),
        camera_entrance: None,
        bounds: [[0.; 3]; 8],
        center: [0.; 3],
        radius: 1.,
        translation: [0.; 3],
    }
}

#[test]
fn all_matching_buildings_flash_for_the_original_32_tick_period() {
    let mut rows = [[0; 0x74]; 45];
    rows[4][0x70..0x74].copy_from_slice(&(1u32 << 7).to_le_bytes());
    rows[5][0x70..0x74].copy_from_slice(&((1u32 << 7) | (1 << 31)).to_le_bytes());
    let catalog = BusinessCatalog::from_rows(rows);
    // More than one original renderer batch (100), across all blocks/owners.
    let buildings: Vec<_> = (0usize..203)
        .map(|i| {
            building(
                if i.is_multiple_of(3) {
                    4
                } else if i % 3 == 1 {
                    5
                } else {
                    6
                },
                i,
                false,
            )
        })
        .collect();
    for tick in 0..96 {
        let mut state = refresh_ui_tests::fresh();
        state.dirty = false;
        state.observe_flash_tick(tick);
        for (i, building) in buildings.iter().enumerate() {
            let base = [0xffdd1010, 0xff1044dd, 0xff808080][i % 3];
            let expected = |matches| {
                if matches && tick % 32 >= 17 {
                    0xffffffff
                } else {
                    base
                }
            };
            assert_eq!(
                locate_footprint_color(
                    building,
                    Some(&catalog),
                    base,
                    true,
                    Some(7),
                    None,
                    state.flash_tick
                ),
                expected(i % 3 != 2),
                "commodity tick {tick} building {i}"
            );
            assert_eq!(
                locate_footprint_color(
                    building,
                    Some(&catalog),
                    base,
                    false,
                    Some(4),
                    None,
                    state.flash_tick
                ),
                expected(i.is_multiple_of(3)),
                "type tick {tick} building {i}"
            );
        }
    }
    let apartment = building(42, 1, true);
    assert_eq!(
        locate_footprint_color(&apartment, None, 0xff808080, false, Some(42), None, 17),
        0xffffffff
    );
    assert_eq!(
        locate_footprint_color(&buildings[0], None, 0xffdd1010, false, None, Some(1000), 17),
        0xffffffff
    );
    assert_eq!(
        locate_footprint_color(&buildings[1], None, 0xff1044dd, false, None, Some(1000), 17),
        0xff1044dd
    );
    assert_eq!(
        commodity_color(0xff123456, 1 << 31, Some(31), 17),
        0xffffffff
    );
    assert_eq!(
        commodity_color(0xff123456, u32::MAX, Some(32), 17),
        0xff123456
    );
}

#[test]
fn city_owned_housing_stays_grey_unless_it_matches() {
    let mut b = building(42, 1, true);
    let base = owner_color(&[0xffee0000; 10], b.saved_owner_character).unwrap();
    assert_eq!(base, 0xff808080);
    for tick in 0..64 {
        assert_eq!(
            locate_footprint_color(&b, None, base, false, Some(4), None, tick),
            base
        );
    }
    b.initialized_apartment = None;
    assert_eq!(
        locate_footprint_color(&b, None, base, false, None, None, 17),
        0xffffffff
    );
}

#[test]
fn only_flash_phase_changes_invalidate_the_retained_panel() {
    let mut state = refresh_ui_tests::fresh();
    for tick in 0..96 {
        state.dirty = false;
        state.observe_flash_tick(tick);
        assert_eq!(
            state.dirty,
            tick > 0 && (tick % 32 == 17 || tick.is_multiple_of(32))
        );
    }
}

#[test]
#[cfg(feature = "capture")]
#[ignore = "requires original save/assets and GPU"]
fn capture_locator_and_poll_fidelity() {
    use openmt2001::render_scene::{OriginalAssets, Request, Source, assemble};
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let archive = read("ARCHIVE_BIN");
    let directory = read("ARCHIVE_DIR");
    let installer = openmt2001::fixtures::path("INSTALLER");
    let strings = openmt2001::packed_language::PackedLanguage::load(
        &openmt2001::fixtures::path("LANGUAGE").join("tycoon"),
    )
    .unwrap();
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let assets = Assets::load(&index, &archive, &installer, &strings.rows(), &executable).unwrap();
    let build = read("BUILD_FILE");
    let save = read("OPENMT2001_SAVE_ONE");
    let camera = crate::navigation::Navigation::load(&index, &archive, &executable)
        .unwrap()
        .camera;
    let scene = assemble(Request {
        build_file: &build,
        source: Source::Save(&save),
        original: Some(OriginalAssets {
            executable: &executable,
            directory: &directory,
            archive: &archive,
        }),
        suncols: None,
        phase: None,
        camera: Some(camera),
        width: 1280,
        height: 960,
        animated: false,
    })
    .unwrap();
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
    let mut state = assets.state(&scene).unwrap().unwrap();
    state.open = true;
    state.refresh_scene(&scene);
    let capture = |state: &Locator, name: &str| {
        let panel = assets.prepare(&renderer, state, &scene).unwrap();
        let path = openmt2001::fixtures::scratch("LOCATOR_474").join(format!("{name}.png"));
        crate::capture_test::capture(&renderer, Some(&panel), &scene, path.to_str().unwrap());
    };
    capture(&state, "owned");
    state.my_business = false;
    state.selected = Some(42);
    capture(&state, "businesses");
    // Exercise the production building loop, including apartments and every
    // matching retail building, rather than only the selection predicate.
    for tick in [0, 17, 31, 32] {
        state.observe_flash_tick(tick);
        let surface = assets.footprints(&state, &scene).unwrap();
        assert_eq!(surface.vertices.len(), scene.inspection_buildings.len() * 6);
        for (building, vertices) in scene
            .inspection_buildings
            .iter()
            .zip(surface.vertices.as_chunks::<6>().0)
        {
            let base = owner_color(&assets.owner_palette, building.saved_owner_character).unwrap();
            let color = locate_footprint_color(
                building,
                state.catalog.as_ref(),
                base,
                false,
                Some(42),
                None,
                tick,
            );
            assert!(vertices.iter().all(|v| v[3..6] == rgb(color)));
        }
    }
    state.commodity = true;
    std::mem::swap(&mut state.rows, &mut state.other_rows);
    state.selected = scene
        .inspection_buildings
        .iter()
        .filter_map(|b| b.business())
        .filter_map(|b| state.catalog.as_ref()?.row(b.business_type as usize))
        .map(|row| u32::from_le_bytes(row[0x70..0x74].try_into().unwrap()))
        .find(|&mask| mask != 0)
        .map(|mask| mask.trailing_zeros());
    if let Some(row) = state
        .rows
        .iter()
        .position(|r| Some(r.kind) == state.selected)
    {
        state.scroll = row.saturating_sub(3);
    }
    state.observe_flash_tick(0);
    capture(&state, "commodities-owner");
    state.observe_flash_tick(17);
    capture(&state, "commodities-white");
    state.poll_info = true;
    state.poll_category = None;
    capture(&state, "poll-prompt");
    let save = openmt2001::save::SaveFile::parse(&save).unwrap();
    state.polls = Some(openmt2001::consumer_poll::Poll::from_save(&save).unwrap());
    state.poll_category = Some(41);
    capture(&state, "poll-block");
}

#[test]
fn owned_rows_follow_block_chain_after_pool_slot_reuse_and_reload() {
    let mut state = refresh_ui_tests::fresh();
    state.player.current = Some(0);
    state.owned_eligible[0] = true;
    let mut catalog = [[0; 0x74]; 45];
    catalog[4][8..12].copy_from_slice(&104u32.to_le_bytes());
    catalog[5][8..12].copy_from_slice(&105u32.to_le_bytes());
    state.catalog = Some(BusinessCatalog::from_rows(catalog));
    let mut rebuilt = building(4, 0, false);
    let mut survivor = building(5, 1, false);
    for b in [&mut rebuilt, &mut survivor] {
        b.category = 0;
        b.initialized_business.as_mut().unwrap().record[0xa] = 1;
    }
    rebuilt.category_position = 1;
    survivor.category_position = 0;
    let live = [rebuilt.clone(), survivor.clone()];
    state.refresh_owned_buildings(&live);
    let actual = |state: &Locator, buildings: &[InspectionBuilding]| {
        state
            .owned_rows
            .iter()
            .filter_map(|r| {
                r.building
                    .map(|i| (r.label, buildings[i].saved_slot.unwrap()))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(actual(&state, &live), [(105, 1), (104, 0)]);
    // SaveFile::buildings publishes the saved category ID list in chain order.
    // Replacing scene indices after load must keep labels and targets together.
    let mut saved = [survivor, rebuilt];
    for (position, b) in saved.iter_mut().enumerate() {
        b.runtime_slot = None;
        b.category_position = position;
        b.saved_business = b.initialized_business.take();
    }
    state.refresh_owned_buildings(&saved);
    assert_eq!(actual(&state, &saved), [(105, 1), (104, 0)]);
    assert_eq!(state.owned_rows[1].building, Some(0));
    assert_eq!(state.owned_rows[2].building, Some(1));
}

#[test]
fn portrait_names_use_source_assignment_order_for_actual_button_actions() {
    let mut state = refresh_ui_tests::fresh();
    let mut records = vec![[0; 440]; 4];
    for (record, name) in records
        .iter_mut()
        .zip([b"Alice".as_slice(), b"Gone", b"Carol", b"Dave"])
    {
        record[0xc] = 1;
        record[0x154..0x154 + name.len()].copy_from_slice(name);
    }
    records[1][0xc] = 0;
    state.player = crate::player_info::State::new(&records).unwrap();
    state.player.current = Some(2);
    assert_eq!(state.player_display_order(), [2, 0, 3]);
    for (position, player, name) in [
        (0, 2, b"Alice".as_slice()),
        (1, 0, b"Carol"),
        (2, 3, b"Dave"),
    ] {
        assert_eq!(
            state.player_hint(Action::PlayerSelect { player, position }),
            Some((position, name))
        );
    }
    // The name setter accepts any nonzero flag, whereas portrait eligibility is 1.
    state.player.records[1][0xc] = 2;
    assert_eq!(
        state.player_hint(Action::PlayerSelect {
            player: 0,
            position: 1
        }),
        Some((1, b"Gone".as_slice()))
    );
    assert_eq!(state.player_hint(Action::Player), None);
    state.player.records[1][0xc] = 0;
    assert_eq!(
        state.player_hint(Action::PlayerSelect {
            player: 0,
            position: 3
        }),
        None
    );
}

#[test]
fn poll_caption_and_resident_summary_follow_shared_frame_and_active_image() {
    let mut assets = people_entry_tests::synthetic_assets();
    assets.bounds = [43.25, 29.75, 218.25, 351.75];
    assets.tab = font();
    assets.text_palette = [0xffaabbcc; 18];
    assets.text_palette[report_text::VALUE_PALETTE] = 0xffddeeff;
    assets.strings = vec![Vec::new(); 1466];
    assets.strings[1465] = encoded("Choose a parcel.");
    assets.strings[25] = encoded("Residents");
    assets.strings[1138] = encoded("There are no residents to interview in this parcel.");
    assets.block_labels[0] = encoded("QUARTZ HILL");
    assets.offer_buttons = [[91, 19], [117, 28], [151, 37]].map(|size| {
        std::array::from_fn(|_| {
            let mut surface = Surface::solid();
            [surface.width, surface.height] = size;
            surface
        })
    });
    for display in [
        [640, 480],
        [800, 600],
        [1024, 768],
        [1280, 960],
        [1600, 1200],
    ] {
        assets.update_city_header(display);
        let (bank, divisor) = ui::resolution_bank(display);
        let height = assets.offer_buttons[bank][0].height * 480 / divisor[1];
        let page = report_text::PollPage::new(assets.bounds, height);
        for selected in [false, true] {
            let mut state = refresh_ui_tests::fresh();
            if selected {
                state.poll_category = Some(0);
                state.polls = Some(std::array::from_fn(|_| Default::default()));
            }
            let mut actual = vec![Surface::solid()];
            assets
                .poll_report(&state, None, &mut actual, &mut Surface::solid())
                .unwrap();
            let mut expected = vec![Surface::solid()];
            report_text::paint_title(
                &mut expected,
                &assets.tab,
                page.caption,
                if selected {
                    &assets.block_labels[0]
                } else {
                    &assets.strings[1465]
                },
                report_text::Align::Middle,
                assets.text_palette[0],
            )
            .unwrap();
            if selected {
                report_text::paint_information_pair(
                    &mut expected,
                    &assets.tab,
                    &page.summary,
                    0,
                    [&assets.strings[25], &encoded("0")],
                    &assets.text_palette,
                )
                .unwrap();
                report_text::paint_message(
                    &mut expected,
                    &assets.tab,
                    &page.body,
                    &assets.strings[1138],
                    assets.text_palette[0],
                )
                .unwrap();
            }
            assert_eq!(
                actual[0].vertices, expected[0].vertices,
                "{display:?} selected={selected}"
            );
        }
    }
}

#[test]
fn poll_ranked_rows_use_body_geometry_and_keep_full_size_counts() {
    let mut assets = people_entry_tests::synthetic_assets();
    assets.bounds = [41., 37., 251., 317.];
    assets.tab = font();
    assets.text_palette = [0xffffffff; 18];
    assets.text_palette[16] = 0xff123456;
    assets.text_palette[17] = 0xff654321;
    assets.strings = vec![Vec::new(); 1466];
    assets.strings[25] = encoded("Population");
    assets.strings[26] = encoded("Requests");
    assets.strings[1] = encoded("Quartz");
    assets.strings[2] = encoded("Linen");
    assets.block_labels[0] = encoded("NORTH PIER");
    let mut commodities = [[0; 0x1c]; 32];
    for (id, label) in [1u32, 2].into_iter().enumerate() {
        commodities[id][8..12].copy_from_slice(&label.to_le_bytes());
    }
    let mut state = refresh_ui_tests::fresh();
    state.poll_category = Some(0);
    state.polls = Some(std::array::from_fn(|_| Default::default()));
    let poll = &mut state.polls.as_mut().unwrap()[0];
    poll.residents = 87;
    poll.counts[..2].copy_from_slice(&[21, 53]);
    let page = assets.poll_layout();
    let mut actual = vec![Surface::solid()];
    let mut solid = Surface::solid();
    assets
        .poll_report(&state, Some(&commodities), &mut actual, &mut solid)
        .unwrap();
    // The final glyphs are the two ranked label/value pairs, after caption,
    // summary and heading. Compare against the shared full-size list painter.
    let mut expected = vec![Surface::solid()];
    for (row, label, count) in [(1, 2, "53"), (2, 1, "21")] {
        report_text::paint_information_pair(
            &mut expected,
            &assets.tab,
            &page.body,
            row,
            [&assets.strings[label], &encoded(count)],
            &assets.text_palette,
        )
        .unwrap();
    }
    let tail = actual[0].vertices.len() - expected[0].vertices.len();
    assert_eq!(actual[0].vertices[tail..], expected[0].vertices);
    assert!(
        !solid.vertices.is_empty(),
        "the result heading retains its band"
    );
    let before = actual[0].vertices.len();
    state.polls.as_mut().unwrap()[0].counts.fill(0);
    let mut empty = vec![Surface::solid()];
    let mut solid = Surface::solid();
    assets
        .poll_report(&state, Some(&commodities), &mut empty, &mut solid)
        .unwrap();
    assert!(solid.vertices.is_empty());
    assert_eq!(
        before - empty[0].vertices.len(),
        expected[0].vertices.len() + assets.strings[26].len() * 6
    );
}

fn footprint_colors(surface: &Surface) -> Vec<(u32, u8)> {
    surface
        .vertices
        .as_chunks::<6>()
        .0
        .iter()
        .zip(surface.alpha.as_chunks::<6>().0)
        .map(|(vertices, alpha)| {
            let [r, g, b] = [3, 4, 5].map(|i| (vertices[0][i] * 255.).round() as u32);
            (r << 16 | g << 8 | b, alpha[0])
        })
        .collect()
}

#[test]
fn commission_poll_flashes_the_home_group_and_every_page_whites_unlinked_buildings() {
    let mut assets = Assets::routing_test_fixture();
    assets.owner_palette = [0xff102030; 10];
    let mut scene = Scene::routing_test_fixture();
    let mut unlinked = building(5, 3, false);
    unlinked.initialized_business = None;
    scene.inspection_buildings = vec![
        // A city-owned home, a player's retail building, a home that is a
        // retail-style record, and scenery with no linked business.
        building(
            openmt2001::gameplay_values::panels::POLL_HIGHLIGHT_GROUP,
            0,
            true,
        ),
        building(5, 1, false),
        building(
            openmt2001::gameplay_values::panels::POLL_HIGHLIGHT_GROUP,
            2,
            false,
        ),
        unlinked,
    ];
    for tick in 0..96 {
        let on = tick % 32 >= 17;
        let mut poll = refresh_ui_tests::fresh();
        poll.open = true;
        poll.poll_info = true;
        poll.observe_flash_tick(tick);
        let seen = footprint_colors(&assets.footprints(&poll, &scene).unwrap());
        let [home, retail, homelike, scenery] = [0, 1, 2, 3].map(|i| seen[i]);
        assert_eq!(
            home,
            if on { (0xffffff, 255) } else { (0x808080, 255) },
            "tick {tick}"
        );
        assert_eq!(retail, (0x102030, 255), "tick {tick}");
        assert_eq!(homelike, if on { (0xffffff, 255) } else { (0x102030, 255) });
        assert_eq!(scenery, (0xffffff, 255));
        // Other pages never flash the group; City Information (and Player
        // Info) still show owner colours with white only for unlinked scenery.
        for (city, player) in [(true, false), (false, true)] {
            let mut page = refresh_ui_tests::fresh();
            page.open = true;
            page.city_info = city;
            page.player_info = player;
            page.observe_flash_tick(tick);
            let seen = footprint_colors(&assets.footprints(&page, &scene).unwrap());
            assert_eq!(seen[0], (0x808080, 255));
            assert_eq!(seen[1], (0x102030, 255));
            assert_eq!(seen[2], (0x102030, 255));
            assert_eq!(seen[3], (0xffffff, 255));
        }
    }
}

// 0x40fa00 / 0x4120f0 draw the polled block's image from the City window
// draw. Drive the clicks and the per-frame selection sync the live window
// uses (intro/locator_input, intro/draw/inspection), then the marker builder
// that prepare_graph calls.
#[test]
fn poll_marker_stays_on_the_polled_block_and_pulses_with_the_command_tick() {
    use crate::intro::locator_input::Route;
    let mut assets = Assets::routing_test_fixture();
    assets.poll_marker.width = 20;
    assets.poll_marker.height = 12;
    assets.category_centers[7] = [0.5, 0.5];
    // Identity camera: the centre projects to (480, 240) on the 640x480 canvas.
    let camera: [f32; 16] = glam::Mat4::IDENTITY.to_cols_array();
    let canvas = [640., 480.];
    let scene = Scene::routing_test_fixture();
    let mut locator = refresh_ui_tests::fresh();
    // Zero citizens everywhere: the original takes the poll anyway (0x48b030).
    locator.attach_polls(Some(std::array::from_fn(|_| Default::default())));
    locator.observe_flash_tick(0);
    assert_eq!(locator.poll_marker_category(), None);
    let mut selected = None;
    for down in [true, false] {
        Route {
            locator: &mut locator,
            assets: &assets,
            point: Some([32, 274]),
            enabled: true,
            right_held: false,
        }
        .button_with_selection(&scene, down, &mut selected);
    }
    assert!(locator.poll_active());
    // Poll page open but no block clicked yet: no marker.
    locator.sync_poll_selection(None);
    assert_eq!(locator.poll_marker_category(), None);
    // The click selects block 7; the per-frame sync publishes it.
    locator.sync_poll_selection(Some(7));
    // The pointer then leaves the map and the panel.
    locator.pointer(&assets, None);
    locator.sync_poll_selection(Some(7));
    assert_eq!(locator.poll_marker_category(), Some(7));
    for tick in 0..60u32 {
        locator.dirty = false;
        locator.observe_flash_tick(tick);
        let marker = assets
            .poll_marker(7, &camera, canvas, locator.flash_tick)
            .expect("polled block marker");
        let alpha = (tick * 10 % 256) as u8;
        assert_eq!(marker.alpha, vec![alpha; 6], "tick {tick}");
        assert!(marker.vertices.iter().all(|v| v[3..6] == [1.; 3]));
        let bounds = extent(&[marker]);
        assert_eq!(bounds, [470., 234., 490., 246.]);
        // The pulse changes every tick, so every tick repaints (the flash
        // phase alone would only flip twice per 32 ticks).
        if tick > 0 {
            assert!(locator.dirty, "tick {tick}");
        }
    }
    // Leaving the page, closing the panel or losing the polls hides it.
    locator.poll_info = false;
    assert_eq!(locator.poll_marker_category(), None);
    locator.dirty = false;
    locator.observe_flash_tick(61);
    assert!(!locator.dirty);
    locator.poll_info = true;
    locator.open = false;
    assert_eq!(locator.poll_marker_category(), None);
    locator.open = true;
    locator.attach_polls(None);
    assert_eq!(locator.poll_marker_category(), None);
    // A block behind the camera has no marker.
    assert!(
        assets
            .poll_marker(
                7,
                &glam::Mat4::from_translation(glam::Vec3::Z * -2.).to_cols_array(),
                canvas,
                0
            )
            .is_none()
    );
}

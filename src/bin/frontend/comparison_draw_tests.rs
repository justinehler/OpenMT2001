//! Synthetic draw-output coverage; no original game files or GPU required.
use super::*;
use crate::ui::Surface;

fn synthetic_assets() -> Assets {
    // Independent rectangles and winding exercise the real mesh loader,
    // including layout-only faces and four authored strips around each bar.
    let mut positions = Vec::<[f32; 3]>::new();
    let mut indices = Vec::<u16>::new();
    let mut headers = Vec::new();
    let mut regions = Vec::new();
    for part in 0usize..68 {
        let first = positions.len();
        let is_ring = (12..54).contains(&part) && (part - 12).is_multiple_of(7);
        let slot = part.saturating_sub(12) / 7;
        let top = 330. + slot as f32 * 24.;
        let rects = if is_ring {
            vec![
                [40., top, 180., top + 1.25],
                [40., top + 6.75, 180., top + 8.],
                [40., top + 1.25, 41.25, top + 6.75],
                [178.75, top + 1.25, 180., top + 6.75],
            ]
        } else {
            vec![match part {
                4 => [30., 302., 190., 328.],
                5 => [30., 328., 190., 472.],
                54 => [5., 302., 29., 472.],
                55 => [42., 306., 178., 324.],
                12..54 => match (part - 12) % 7 {
                    1 => [40., top - 12., 180., top],
                    2 => [40., top + 8., 180., top + 10.],
                    3 => [180., top - 12., 182., top + 10.],
                    4 => [38., top - 12., 40., top + 10.],
                    5 => [41.25, top + 1.25, 178.75, top + 6.75],
                    _ => [38., top - 12., 182., top + 10.],
                },
                _ => [part as f32, 304., part as f32 + 4., 326.],
            }]
        };
        let visible = part < 12 && part != 4 && part != 5 || is_ring || part == 55;
        let start = indices.len();
        for [l, t, r, b] in rects {
            let vertex = (positions.len() - first) as u16;
            positions.extend([[l, -t, 0.], [l, -b, 0.], [r, -b, 0.], [r, -t, 0.]]);
            let triangles = if visible {
                [0, 1, 2, 0, 2, 3]
            } else {
                [0, 2, 1, 0, 3, 2]
            };
            indices.extend(triangles.map(|i| vertex + i));
        }
        let mut header = [0u8; 20];
        header[4..6].copy_from_slice(&u16::from(part == 55).to_le_bytes());
        header[6..8].copy_from_slice(&((indices.len() - start) as u16).to_le_bytes());
        header[12..16].copy_from_slice(&(first as u32).to_le_bytes());
        header[16..20].copy_from_slice(&((positions.len() - 1) as u32).to_le_bytes());
        headers.extend(header);
        let mut region = [0u8; 35];
        let name = format!("REGION{part}");
        region[..name.len()].copy_from_slice(name.as_bytes());
        region[33] = part as u8;
        regions.extend(region);
    }
    let names = b"grey.tt\0navy.tt\0";
    let mut mesh = vec![0u8; 164];
    for (offset, value) in [
        (0, positions.len() as u16),
        (2, 68),
        (4, 10),
        (6, names.len() as u16),
    ] {
        mesh[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    mesh[8..12].copy_from_slice(&68u32.to_le_bytes());
    for _ in 0..10 {
        for point in &positions {
            for value in point {
                mesh.extend(value.to_le_bytes());
            }
        }
    }
    mesh.extend(vec![0u8; positions.len() * 20]); // UVs and normals.
    mesh.extend(regions);
    mesh.extend(headers);
    mesh.extend((indices.len() as u32).to_le_bytes());
    for index in indices {
        mesh.extend(index.to_le_bytes());
    }
    mesh.extend(names);
    let mut archive = Vec::new();
    let mut entries = Vec::new();
    let texture = |rgba: [u8; 4]| {
        let mut bytes = vec![0u8; 60];
        for (at, word) in [
            (0, 1u32),
            (8, 1),
            (12, 1),
            (16, 1f32.to_bits()),
            (20, 1f32.to_bits()),
        ] {
            bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        bytes.extend(rgba);
        bytes
    };
    for (path, bytes) in [
        ("gamedata2/brand_new_panels/stats_panel.tm", mesh),
        ("grey.tt", texture([136, 136, 136, 255])),
        ("navy.tt", texture([0, 23, 111, 255])),
    ] {
        entries.push(openmt2001::archive::ArchiveEntry {
            path: path.into(),
            offset: archive.len() as u64,
            length: bytes.len() as u64,
            metadata: [0; 13],
        });
        archive.extend(bytes);
    }
    let index = openmt2001::archive::ArchiveIndex {
        header_words: [0; 8],
        version: 3,
        header_flags: 0,
        entries,
    };
    let mut base = Vec::new();
    let mut bounds = Vec::new();
    for frame in [0, 9] {
        let (mut surfaces, regions) = panel_frame(&index, &archive, frame).unwrap();
        add_background(&mut surfaces, &regions, frame, 0xbb000a28).unwrap();
        base.push(surfaces);
        bounds.push(regions);
    }
    let mut tab = 95u32.to_le_bytes().to_vec();
    for _ in 0..95 {
        let mut record = [0u8; 44];
        record[32..36].copy_from_slice(&4i32.to_le_bytes());
        record[36..40].copy_from_slice(&6i32.to_le_bytes());
        tab.extend(record);
    }
    let transition_frames = (1..9)
        .map(|frame| {
            let (mut surfaces, regions) = panel_frame(&index, &archive, frame).unwrap();
            add_background(&mut surfaces, &regions, frame, 0xbb000a28).unwrap();
            (surfaces, regions)
        })
        .collect();
    Assets {
        base: base.try_into().ok().unwrap(),
        regions: bounds.try_into().ok().unwrap(),
        transition_frames,
        generic: vec![Surface::solid(); 300],
        fonts: vec![Surface::solid(); 2],
        tab,
        strings: {
            let mut strings = vec![vec![]; 2245];
            strings[0] = (0..224).collect();
            strings
        },
        chat_art: crate::chat_panel::Art {
            base: vec![],
            body: 0xff000a4b,
            layout: crate::chat_panel::Layout {
                title: [4., 302., 250., 323.],
                backing: [4., 302., 250., 388.],
                to: [8., 330., 26., 346.],
                input: [8., 354., 238., 380.],
                all: [180., 327., 208., 349.],
                close: [210., 327., 248., 349.],
                icons: std::array::from_fn(|i| {
                    [27. + i as f32 * 25., 329., 50. + i as f32 * 25., 347.]
                }),
            },
        },
        colors: [0xff009900; 10],
        icons: [0; 10],
        chat_portraits: [[0, 1, 2]; 10],
        suncolors: {
            let mut tga = vec![0u8; 18 + 384 * 177 * 4];
            tga[2] = 2;
            tga[12..14].copy_from_slice(&384u16.to_le_bytes());
            tga[14..16].copy_from_slice(&177u16.to_le_bytes());
            tga[16..18].copy_from_slice(&[32, 8]);
            let markers = 18 + (177 - 97) * 384 * 4;
            tga[markers + 100 * 4] = 64;
            tga[markers + 300 * 4] = 192;
            openmt2001::lighting::SunColors::parse(&tga).unwrap()
        },
    }
}

fn settled_presentation(rows: &[(usize, f32)]) -> Presentation {
    let mut presentation = Presentation::new(rows);
    let values: Vec<_> = rows.iter().map(|row| row.1).collect();
    let ranked = order(&values);
    let greatest = ranked.first().map_or(0., |&row| values[row]);
    for (slot, &row) in ranked.iter().enumerate() {
        presentation.bars[slot] = if greatest > 0. {
            values[row].max(0.) / greatest
        } else {
            0.
        };
    }
    presentation
}

#[test]
fn live_rows_draw_retained_amounts_and_bar_fractions() {
    let assets = synthetic_assets();
    let mut player = [0u8; 440];
    player[0x154] = b'A';
    let data = |value| Data {
        objective: 0,
        rows: vec![(0, [value; 9])],
    };
    let mut runtime = Runtime::new(data(100.));
    runtime.refresh(data(50.));
    runtime.interface_tick();
    let presentation = &runtime.snapshot.presentation;
    assert_eq!(presentation.amounts[0].displayed, 98.);
    let draw = |rows: &[(usize, f32)], presentation: &Presentation| {
        assets
            .surfaces(
                &State::new(0),
                &[player],
                rows,
                &[true; 6],
                presentation,
                None,
                None,
                true,
            )
            .unwrap()
    };
    let actual = draw(&[(0, 50.)], presentation);
    let mut expected = Presentation::new(&[(0, 98.)]);
    expected.bars[0] = 0.125;
    let expected = draw(&[(0, 98.)], &expected);
    for (actual, expected) in actual.iter().zip(&expected) {
        assert_eq!(actual.vertices, expected.vertices);
        assert_eq!(actual.alpha, expected.alpha);
    }
    let solid = &actual[25];
    assert_eq!(solid.vertices[2][0], 41.25 + 137.5 / 8.);
}

#[test]
fn issue_297_draw_retains_opaque_lit_title_and_six_authored_bar_outlines() {
    let assets = synthetic_assets();
    for mode in [0, 3, 5] {
        // The three money columns.
        for count in [1, 3, 6] {
            let mut state = State::new(0);
            state.mode = mode;
            let mut players = vec![[0u8; 440]; count];
            for player in &mut players {
                player[0x154] = b'A';
            }
            let rows: Vec<_> = (0..count).map(|i| (i, 100. - i as f32 * 75.)).collect();
            let mut surfaces = assets
                .surfaces(
                    &state,
                    &players,
                    &rows,
                    &[true; 6],
                    &settled_presentation(&rows),
                    None,
                    None,
                    true,
                )
                .unwrap();
            // #297: the selector is an opaque textured mesh modulated by
            // CPU lighting, while runtime fills retain their own colours.
            let light = synthetic_light();
            let tint = selector_colour(&light).unwrap();
            assert_eq!(tint, 0xffd2b4ce);
            assets.shade_selector(&mut surfaces, state.open, tint);
            // Backings, ten panel borders, six rings, title, side, widgets,
            // then dynamic rows: every empty slot keeps its own mesh ring.
            assert_eq!(surfaces[0].alpha, [187; 12]);
            assert_eq!(surfaces[0].vertices[0][3..6], [0., 10. / 255., 40. / 255.]);
            for slot in 0..6 {
                let ring = &surfaces[11 + slot];
                assert_eq!(ring.pixels, [136, 136, 136, 255]);
                assert_eq!(ring.alpha, [255; 24]);
                let top = 330. + slot as f32 * 24.;
                for (quad, expected) in ring.vertices.as_chunks::<6>().0.iter().zip([
                    [40., top, 180., top + 1.25],
                    [40., top + 6.75, 180., top + 8.],
                    [40., top + 1.25, 41.25, top + 6.75],
                    [178.75, top + 1.25, 180., top + 6.75],
                ]) {
                    assert_eq!([quad[0][0], quad[0][1], quad[2][0], quad[2][1]], expected);
                }
            }
            let title = &surfaces[17];
            assert_eq!(title.alpha, [255; 6]);
            // #693 preserves cached navy texels; #297 modulates only vertex RGB.
            assert_eq!(title.pixels, [0, 23, 111, 255]);
            assert!(
                title
                    .vertices
                    .iter()
                    .all(|v| v[3..6] == [210. / 255., 180. / 255., 206. / 255.])
            );
            let composite: Vec<_> = title.pixels[..3]
                .iter()
                .zip(&title.vertices[0][3..6])
                .map(|(&channel, &light)| (f32::from(channel) * light).round() as u8)
                .collect();
            assert_eq!(composite, [0, 16, 90]);
            assert_eq!(
                [
                    title.vertices[0][0],
                    title.vertices[0][1],
                    title.vertices[2][0],
                    title.vertices[2][1]
                ],
                [42., 306., 178., 324.]
            );
            // Five widgets and one portrait per player precede row fills.
            let solid = &surfaces[24 + count];
            assert_eq!(solid.vertices.len(), (count + 6 * 4) * 6);
            // #297: packed alpha addition includes the palette's ff byte.
            assert_eq!(solid.alpha[0], 252);
            assert_eq!(solid.vertices[0][0..2], [41.25, 331.25]);
            assert_eq!(solid.vertices[2][0..2], [178.75, 336.75]);
        }
    }
    let mut closed = State::new(0);
    closed.open = false;
    let surfaces = assets
        .surfaces(
            &closed,
            &[],
            &[],
            &[true; 6],
            &Presentation::default(),
            None,
            None,
            true,
        )
        .unwrap();
    assert!(surfaces.last().unwrap().vertices.is_empty());
    assert_eq!(surfaces[0].alpha, [255; 6]); // No translucent body when closed.
}

#[test]
fn chat_lines_use_sender_colour_and_stack_up_from_city_bottom() {
    use openmt2001::network::{chat, lobby};
    let mut assets = synthetic_assets();
    assets.colors[3] = 0xff0d00f1;
    let snapshot = lobby::Snapshot::host(
        lobby::Settings {
            name: b"Session".to_vec(),
            level: 300001,
            parameter_bits: 10000f32.to_bits(),
            difficulty: 0,
            map: b"Map".to_vec(),
            map_checksum: 0,
            release: openmt2001::executable::release::Release::V1_4,
        },
        b"Host".to_vec(),
        0,
    )
    .unwrap();
    let chat = chat::View {
        local_peer: 0,
        snapshot,
        lines: vec![
            chat::Line {
                row: 0,
                token: 0,
                text: b"Host: first".to_vec(),
            },
            chat::Line {
                row: 1,
                token: 3,
                text: b"Blue: second".to_vec(),
            },
        ],
    };
    assets.strings[0][0x80 - 32] = b'i' - 32;
    assets.strings[0][0x92 - 32] = b'W' - 32;
    let mut panel = crate::chat_panel::Panel::default();
    panel.select_player(0, &chat);
    panel.text("€’", |text| assets.chat_text_width(text));
    assert_eq!(panel.input, [0x80, 0x92]);
    assert_eq!(
        assets.chat_glyphs(&panel.input).unwrap(),
        [b'i' - 32, b'W' - 32]
    );
    assert_eq!(assets.chat_text_width(&panel.input).unwrap(), 6);
    let mut accented = chat.clone();
    accented.lines[0].text = vec![0x80, 0x92];
    let mapped = assets.chat_surfaces(&accented, &panel, 0).unwrap();
    panel.input = b"iW".to_vec();
    accented.lines[0].text = b"iW".to_vec();
    let expected = assets.chat_surfaces(&accented, &panel, 0).unwrap();
    assert_eq!(
        mapped.iter().map(|s| &s.vertices).collect::<Vec<_>>(),
        expected.iter().map(|s| &s.vertices).collect::<Vec<_>>()
    );
    let out = assets
        .chat_surfaces(&chat, &crate::chat_panel::Panel::default(), 0)
        .unwrap();
    let vertices: Vec<_> = out.iter().flat_map(|s| &s.vertices).collect();
    let blue: Vec<_> = vertices
        .iter()
        .copied()
        .filter(|v| {
            (v[3] - 13. / 255.).abs() < 0.001 && v[4] == 0. && (v[5] - 241. / 255.).abs() < 0.001
        })
        .collect();
    let green: Vec<_> = vertices
        .iter()
        .copied()
        .filter(|v| v[3] == 0. && (v[4] - 153. / 255.).abs() < 0.001 && v[5] == 0.)
        .collect();
    assert!(!blue.is_empty() && !green.is_empty());
    // Glyph quads sit on half-pixel centres, 10 pixels apart.
    assert!(
        blue.iter()
            .all(|v| v[0] >= 199.5 && v[1] >= 459.5 && v[1] <= 465.5)
    );
    assert!(
        green
            .iter()
            .all(|v| v[0] >= 199.5 && v[1] >= 449.5 && v[1] <= 455.5)
    );
}

#[test]
fn comparison_hover_respects_individual_tutorial_controls_in_both_frames() {
    let assets = synthetic_assets();
    let mut view = View::new(Data {
        objective: 0,
        rows: vec![],
    });
    for open in [false, true] {
        view.state.open = open;
        let [l, t, r, b] = assets.regions[usize::from(open)][57];
        let point = [(l + r) as i32, (t + b) as i32];
        assert!(view.enabled_cursor_hover(&assets, Some(point), None));
        assert!(view.enabled_cursor_hover(&assets, Some(point), Some(&[76])));
        assert!(!view.enabled_cursor_hover(&assets, Some(point), Some(&[])));
        assert!(!view.enabled_cursor_hover(&assets, Some(point), Some(&[77, 78])));
        assert_eq!(
            view.toggle_tooltip_at(&assets, point),
            Some(if open { 2 } else { 1 })
        );
        assert!(!view.enabled_cursor_hover(&assets, None, Some(&[76])));
    }
    view.set_city_view(true);
    let [l, t, r, b] = assets.regions[1][57];
    assert!(!view.enabled_cursor_hover(
        &assets,
        Some([(l + r) as i32, (t + b) as i32]),
        Some(&[76])
    ));
}

#[test]
fn city_view_holds_the_panel_open_without_its_toggle() {
    let mut assets = synthetic_assets();
    // Tag row 8's button (88..=90) and contour (71/72) textures.
    for texture in [71, 72, 88, 89, 90] {
        assets.generic[texture].pixels = vec![texture as u8, 0, 0, 255];
    }
    let toggles = |surfaces: &[Surface]| {
        surfaces
            .iter()
            .filter(|s| [71, 72, 88, 89, 90].contains(&s.pixels[0]) && !s.vertices.is_empty())
            .count()
    };
    let mut view = View::new(Data {
        objective: 0,
        rows: vec![],
    });
    view.state.open = false;
    let shown = |view: &View| {
        assets
            .surfaces(
                &view.state,
                &[],
                &[],
                &[true; 6],
                &settled_presentation(&[(0, 100.)]),
                None,
                None,
                view.toggle_visible(),
            )
            .unwrap()
    };
    assert_eq!(toggles(&shown(&view)), 2, "3D views draw the toggle");
    // 427210: interface mode 3 opens the closed panel and hides row 8.
    view.set_city_view(true);
    assert!(view.state.open && !view.toggle_visible());
    assert_eq!(toggles(&shown(&view)), 0, "City View has no toggle");
    // The toggle cannot be hovered or pressed while hidden.
    let [l, t, r, b] = assets.regions[1][57];
    let point = [(l + r) as i32, (t + b) as i32];
    assert_eq!(assets.button_at(&view.state, point), Some(0));
    view.pointer(&assets, Some(point));
    view.mouse(true);
    view.mouse(false);
    assert!(view.state.open);
    // Leaving City View closes the panel it opened and shows the toggle.
    view.set_city_view(false);
    assert!(!view.state.open && view.toggle_visible());
    assert_eq!(toggles(&shown(&view)), 2);
    // A panel the player left open stays open on both sides of City View.
    view.state.open = true;
    view.set_city_view(true);
    view.set_city_view(false);
    assert!(view.state.open);
}

#[test]
fn issue_297_rows_add_gradient_alpha_to_every_player_palette_entry() {
    let mut assets = synthetic_assets();
    // Distinct opaque colours exercise every character, including a player
    // whose character differs from its roster slot. No original assets needed.
    assets.colors = std::array::from_fn(|i| 0xff000000 | ((i as u32 + 1) * 0x091305));
    assets.icons = std::array::from_fn(|i| 200 + i);
    for character in 0..10 {
        let mut player = [0u8; 440];
        player[0x14c..0x150].copy_from_slice(&(character as u32).to_le_bytes());
        let surfaces = assets
            .surfaces(
                &State::new(0),
                &[player],
                &[(0, 100.)],
                &[true; 6],
                &settled_presentation(&[(0, 100.)]),
                None,
                None,
                true,
            )
            .unwrap();
        let solid = &surfaces[25];
        let rgb = assets.colors[character];
        let expected = [
            (rgb >> 16 & 255) as f32 / 255.,
            (rgb >> 8 & 255) as f32 / 255.,
            (rgb & 255) as f32 / 255.,
        ];
        assert!(solid.vertices[..30].iter().all(|v| v[3..6] == expected));
        // The full bar's inset yields alpha 253/128 BEFORE adding ff000000.
        assert_eq!(&solid.alpha[..6], &[252, 252, 127, 252, 127, 127]);
        assert_eq!(&solid.alpha[6..12], &[254, 254, 126, 254, 126, 126]);
        // Empty rows have no palette alpha to add and remain grey.
        assert_eq!(&solid.alpha[30..36], &[255, 255, 127, 255, 127, 127]);
        assert_eq!(solid.vertices[30][3..6], [63. / 255.; 3]);
    }
}

#[test]
fn issue_297_long_title_wraps_at_label_width_with_normal_font_pitch() {
    let mut assets = synthetic_assets();
    let mut state = State::new(0);
    state.mode = 1;
    let label = state.label() as usize;
    let bounds = [73.55924, 306., 166.97983, 324.4];
    assets.regions[1][67] = bounds;
    // Six-pixel advance makes the first two words fit (90px), while the full
    // title (126px) must wrap. The W height, not the widget height, is pitch.
    for glyph in 0..95 {
        let at = 4 + glyph * 44;
        assets.tab[at + 32..at + 36].copy_from_slice(&7i32.to_le_bytes());
        assets.tab[at + 36..at + 40].copy_from_slice(&10i32.to_le_bytes());
    }
    let glyphs = |text: &[u8]| text.iter().map(|b| b - 32).collect::<Vec<_>>();
    let render = |assets: &Assets| {
        let surfaces = assets
            .surfaces(
                &state,
                &[],
                &[],
                &[true; 6],
                &Presentation::default(),
                None,
                None,
                true,
            )
            .unwrap();
        surfaces[surfaces.len() - 2..]
            .iter()
            .flat_map(|s| {
                s.vertices.as_chunks::<6>().0.iter().map(|q| {
                    let xs = q.map(|v| v[0]);
                    let ys = q.map(|v| v[1]);
                    [
                        xs.into_iter().fold(f32::INFINITY, f32::min),
                        ys.into_iter().fold(f32::INFINITY, f32::min),
                        xs.into_iter().fold(f32::NEG_INFINITY, f32::max),
                        ys.into_iter().fold(f32::NEG_INFINITY, f32::max),
                    ]
                })
            })
            .collect::<Vec<_>>()
    };
    assets.strings[label] = glyphs(b"Midwinter's 9pm tolls");
    let long = render(&assets);
    assert_eq!(long.len(), 20); // The separating space is replaced by a row terminator.
    let first_top = long[0][1];
    assert!(long[..15].iter().all(|q| q[1] == first_top));
    assert!(long[15..].iter().all(|q| q[1] == first_top + 10.));
    assert_eq!(long[0][0], 74.5); // Truncated label left + style-3 inset - half pixel.
    assert_eq!(long[15][0], long[0][0]);
    assert_eq!(first_top, 305.5);
    assets.strings[label] = glyphs(b"Harbor Worth");
    let short = render(&assets);
    assert_eq!(short.len(), 12);
    assert!(short.iter().all(|q| q[1] == 309.5));
    for q in long.iter().chain(&short) {
        assert_eq!(
            [q[2] - q[0], q[3] - q[1]],
            [7., 10.],
            "both titles retain the same glyph size"
        );
    }
}

fn synthetic_light() -> openmt2001::lighting::SceneLight {
    openmt2001::lighting::SceneLight {
        direction: [0., 1., 0.],
        diffuse: 0xff000000,
        ambient: 0xffd2b4ce,
        scale: 1.,
        night_threshold: 0,
        fog: openmt2001::lighting::SceneFog {
            color: 0,
            start_fraction: 0.,
            range_fraction: 1.,
        },
    }
}

// Regression coverage uses synthetic fonts and real loopback chat delivery.
fn accented_chat_assets() -> Assets {
    let mut assets = synthetic_assets();
    for (byte, glyph) in [(0xe9usize, 7), (0xfc, 8), (0xdf, 9), (0xf1, 10)] {
        assets.strings[0][byte - 32] = glyph;
    }
    assets
}

fn received_city_chat(sender: &[u8], text: &[u8]) -> openmt2001::network::chat::View {
    received_city_chats(sender, &[text.to_vec()])
}

fn received_city_chats(sender: &[u8], messages: &[Vec<u8>]) -> openmt2001::network::chat::View {
    use openmt2001::network::{
        self,
        lobby::{
            self,
            worker::{Handle, Open, Update},
        },
    };
    use std::time::{Duration, Instant};
    let wait = |handle: &Handle, accept: fn(&Update) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(update) = handle.poll() {
                assert!(!matches!(update, Update::Failed(_)), "{update:?}");
                if accept(&update) {
                    break update;
                }
            }
            assert!(Instant::now() < deadline, "worker update timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let settings = lobby::Settings {
        name: b"Session".to_vec(),
        level: 300001,
        parameter_bits: 10000f32.to_bits(),
        difficulty: 0,
        map: b"Map".to_vec(),
        map_checksum: 0,
        release: openmt2001::executable::release::Release::V1_4,
    };
    let host = Handle::open_isolated(
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot: lobby::Snapshot::host(settings.clone(), sender.to_vec(), 0).unwrap(),
            token_names: std::array::from_fn(|i| format!("Token {i}").into_bytes()),
        },
        None,
    )
    .unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    let probe = Handle::open_isolated(Open::Probe(initial.address), None).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        unreachable!()
    };
    drop(probe);
    let client = Handle::open_isolated(
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 3,
            release: openmt2001::executable::release::Release::V1_4,
        },
        None,
    )
    .unwrap();
    wait(&client, |u| matches!(u, Update::Lobby(_)));
    client.action(lobby::Action::Ready).unwrap();
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    );
    host.action(lobby::Action::Start).unwrap();
    let content = network::Content {
        level: settings.level,
        parameter_bits: settings.parameter_bits,
        difficulty: settings.difficulty,
        map_checksum: 0,
        fingerprint: [7; 32],
    };
    for handle in [&host, &client] {
        wait(handle, |u| matches!(u, Update::Prepare(_)));
        handle.prepared(Ok(content)).unwrap();
    }
    for handle in [&host, &client] {
        wait(handle, |u| matches!(u, Update::Validated));
        handle.bind_world(42).unwrap();
    }
    let expected: Vec<Vec<u8>> = messages[messages.len().saturating_sub(10)..]
        .iter()
        .map(|text| [sender, b": ", text.as_slice()].concat())
        .collect();
    for text in messages {
        assert!(host.submit_chat(text.clone(), None).unwrap());
        let deadline = Instant::now() + Duration::from_secs(30);
        let last = [sender, b": ", text.as_slice()].concat();
        loop {
            if client
                .chat_view()
                .is_some_and(|view| view.lines.last().is_some_and(|line| line.text == last))
            {
                break;
            }
            assert!(Instant::now() < deadline, "received city chat timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let view = client.chat_view().unwrap();
    assert!(view.lines.iter().map(|line| &line.text).eq(&expected));
    view
}

#[test]
fn city_chat_history_draws_oldest_first_at_native_origins_and_size() {
    let mut assets = synthetic_assets();
    assets.tab = crate::ui::synthetic_text_font(9, 12);
    assets.colors = std::array::from_fn(|i| 0x010101 * (i as u32 + 1));
    for count in [0, 1, 2, 10] {
        let mut chat = recipient_chat(2);
        chat.lines = (0..count)
            .map(|row| openmt2001::network::chat::Line {
                row: 0,
                token: row as i8,
                text: b"Host: hi".to_vec(),
            })
            .collect();
        let surfaces = assets
            .chat_surfaces(&chat, &crate::chat_panel::Panel::default(), 0)
            .unwrap();
        let vertices = &surfaces[1].vertices;
        assert_eq!(vertices.len(), count * b"Host: hi".len() * 6);
        for (row, line) in vertices
            .as_chunks::<{ b"Host: hi".len() * 6 }>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(line[0][0], 199.5);
            assert_eq!(line[2][1], 469.5 - 10. * (count - row) as f32);
            for glyph in line.as_chunks::<6>().0 {
                assert_eq!(glyph[1][0] - glyph[0][0], 9.);
                assert_eq!(glyph[0][1] - glyph[2][1], 12.);
                let color = chat.lines[row].color(&assets.colors);
                assert_eq!(
                    &glyph[0][3..6],
                    &[16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
                );
            }
        }
    }
}

#[test]
fn city_chat_received_hostile_and_maximum_lines_keep_native_size_and_bounded_history() {
    let mut assets = synthetic_assets();
    assets.tab = crate::ui::synthetic_text_font(9, 12);
    let sender = b"%s%i%n\xff\x81Host";
    let mut messages = vec![
        b"good message".to_vec(),
        vec![b'W'; openmt2001::network::chat::Packet::MAX_TEXT],
        vec![0xff, 0x81, 0xfe],
        vec![b'W'; 80],
    ];
    for message in &messages {
        let chat = received_city_chat(sender, message);
        let surfaces = assets
            .chat_surfaces(&chat, &crate::chat_panel::Panel::default(), 0)
            .unwrap();
        let vertices = &surfaces[1].vertices;
        assert!(!vertices.is_empty());
        assert_eq!(vertices[0][0], 199.5);
        assert_eq!(vertices[2][1], 459.5);
        assert_eq!(vertices[1][0] - vertices[0][0], 9.);
        assert!(vertices.iter().flatten().all(|v| v.is_finite()));
        assert!(vertices.iter().all(|v| v[0] <= 639.5));
        if message.len() >= 80 {
            assert!(vertices.iter().any(|v| v[0] == 639.5));
            assert!(vertices.len() < chat.lines[0].text.len() * 6);
        }
    }
    messages.extend((0..30).map(|i| format!("message {i}").into_bytes()));
    let chat = received_city_chats(sender, &messages);
    assert_eq!(chat.lines.len(), 10);
    assets
        .chat_surfaces(&chat, &crate::chat_panel::Panel::default(), 0)
        .unwrap();
}

#[test]
fn city_chat_received_accented_line_renders_in_clients_city() {
    let assets = accented_chat_assets();
    let chat = received_city_chat(b"Host", b"\xe9\xfc\xdf\xf1");
    let surfaces = assets
        .chat_surfaces(&chat, &crate::chat_panel::Panel::default(), 0)
        .unwrap();
    assert_eq!(
        surfaces.iter().map(|s| s.vertices.len()).sum::<usize>(),
        chat.lines[0].text.len() * 6
    );
}

#[test]
fn city_chat_received_accented_sender_renders_in_clients_city() {
    let assets = accented_chat_assets();
    let chat = received_city_chat(b"\xe9\xfc\xdf\xf1", b"hello");
    let surfaces = assets
        .chat_surfaces(&chat, &crate::chat_panel::Panel::default(), 0)
        .unwrap();
    assert_eq!(
        surfaces.iter().map(|s| s.vertices.len()).sum::<usize>(),
        chat.lines[0].text.len() * 6
    );
}

#[test]
fn city_chat_typed_accents_are_retained_with_language_map() {
    let assets = accented_chat_assets();
    let mut panel = crate::chat_panel::Panel::default();
    panel.text("éüßñ", |text| assets.chat_text_width(text));
    assert_eq!(panel.input, [0xe9, 0xfc, 0xdf, 0xf1]);
    assert_eq!(assets.chat_glyphs(&panel.input).unwrap(), [7, 8, 9, 10]);
    assert_eq!(assets.chat_text_width(&panel.input).unwrap(), 12);
}

#[test]
fn peer_text_bytes_and_protocol_boundaries_do_not_fail_city_chat_or_comparison() {
    use crate::ui::peer_text_test as peer;
    use openmt2001::network::chat;
    let mut assets = accented_chat_assets();
    let panel = crate::chat_panel::Panel::default();
    for alphabet in [peer::alphabet(), (0..95).collect()] {
        assets.strings[0] = alphabet;
        for text in peer::cases() {
            // Probe both raw receiving boundaries; rejected bytes never reach UI.
            let received_line = peer::received_chat(&text);
            let received_name = peer::received_snapshot(&text, 2);
            let mut chat = chat::View {
                local_peer: 1,
                snapshot: peer::snapshot(),
                lines: vec![],
            };
            for raw in received_line.iter().chain(std::iter::once(&text)) {
                chat.lines = vec![chat::Line {
                    row: 0,
                    token: 0,
                    text: [b"Host: ".as_slice(), raw].concat(),
                }];
                assets.chat_surfaces(&chat, &panel, 0).unwrap();
            }
            if let Some(snapshot) = received_name {
                let name = &snapshot.rows[0].player.name;
                chat.lines[0].text = [name.as_slice(), b": hi"].concat();
                assets.chat_surfaces(&chat, &panel, 0).unwrap();
                let mut player = [0; 440];
                player[0x154..0x154 + name.len()].copy_from_slice(name);
                assets
                    .surfaces(
                        &State::new(0),
                        &[player],
                        &[(0, 100.)],
                        &[true; 6],
                        &settled_presentation(&[(0, 100.)]),
                        None,
                        None,
                        true,
                    )
                    .unwrap();
            }
            // Defense in depth for retained names without a terminator.
            let mut player = [0; 440];
            let name = &mut player[0x154..];
            for (at, byte) in name.iter_mut().enumerate() {
                *byte = text.get(at % text.len().max(1)).copied().unwrap_or(0);
            }
            assets
                .surfaces(
                    &State::new(0),
                    &[player],
                    &[(0, 100.)],
                    &[true; 6],
                    &settled_presentation(&[(0, 100.)]),
                    None,
                    None,
                    true,
                )
                .unwrap();
        }
    }
}

#[test]
fn city_chat_window_named_space_dispatch_edits_and_submits_without_a_city_hotkey() {
    use crate::chat_panel::{InspectionKey, inspection_key_route};
    use winit::{
        event::ElementState,
        keyboard::{Key, ModifiersState, NamedKey},
    };
    let mut assets = accented_chat_assets();
    let chat = recipient_chat(2);
    let mut panel = crate::chat_panel::Panel::default();
    panel.select_player(1, &chat);
    let mut hotkeys = Vec::new();
    // These are the logical key/state fields dispatched by App's real
    // WindowEvent::KeyboardInput branch, including winit's named Space.
    for (key, state) in [
        (Key::Character("a".into()), ElementState::Pressed),
        (Key::Named(NamedKey::Space), ElementState::Pressed),
        (Key::Named(NamedKey::Space), ElementState::Released),
        (Key::Character("b".into()), ElementState::Pressed),
    ] {
        match inspection_key_route(&key, state, ModifiersState::empty(), panel.open, false) {
            Some(InspectionKey::Text(text)) => panel.text(text, |s| assets.chat_text_width(s)),
            Some(InspectionKey::Named(key)) if state == ElementState::Pressed => hotkeys.push(key),
            _ => (),
        }
    }
    assert!(hotkeys.is_empty(), "Space must not reach a city hotkey");
    assert_eq!(panel.input, b"a b");
    assert_eq!(panel.take_submission(&chat).unwrap().0, b"a b");
    assert!(panel.open);
    let space = Key::Named(NamedKey::Space);
    // Give the byte cap room independently of the pixel cap.
    assets.tab = crate::ui::synthetic_text_font(2, 6);
    panel.input = vec![b'i'; 128];
    let type_space = |panel: &mut crate::chat_panel::Panel, assets: &Assets| {
        if let Some(InspectionKey::Text(text)) = inspection_key_route(
            &space,
            ElementState::Pressed,
            ModifiersState::empty(),
            true,
            false,
        ) {
            panel.text(text, |s| assets.chat_text_width(s));
        }
    };
    type_space(&mut panel, &assets);
    assert_eq!(panel.input.len(), 128);
    assets.tab = crate::ui::synthetic_text_font(4, 6);
    // A two-pixel space reaches exactly 230 after 76 three-pixel glyphs.
    assets.tab[36..40].copy_from_slice(&3i32.to_le_bytes());
    panel.input = vec![b'i'; 76];
    type_space(&mut panel, &assets);
    assert_eq!(assets.chat_text_width(&panel.input).unwrap(), 230);
    assert_eq!(panel.input.len(), 77);
    type_space(&mut panel, &assets);
    assert_eq!(panel.input.len(), 77);
    assert_eq!(
        inspection_key_route(
            &space,
            ElementState::Pressed,
            ModifiersState::empty(),
            false,
            false
        ),
        Some(InspectionKey::Named(NamedKey::Space))
    );
    assert_eq!(
        inspection_key_route(
            &space,
            ElementState::Pressed,
            ModifiersState::empty(),
            true,
            true
        ),
        Some(InspectionKey::Named(NamedKey::Space)),
        "focus reconciliation cannot invent a typed space"
    );
    for modifiers in [ModifiersState::CONTROL, ModifiersState::SUPER] {
        assert_eq!(
            inspection_key_route(&space, ElementState::Pressed, modifiers, true, false),
            Some(InspectionKey::Named(NamedKey::Space))
        );
    }
}

fn recipient_chat(count: usize) -> openmt2001::network::chat::View {
    let mut snapshot = crate::ui::peer_text_test::snapshot();
    for (i, row) in snapshot.rows.iter_mut().enumerate() {
        row.player.kind = if i < count {
            openmt2001::network::RowKind::Human
        } else {
            openmt2001::network::RowKind::Closed
        };
        row.player.token = i as i8;
        row.peer = (i < count).then_some(i as u8);
    }
    openmt2001::network::chat::View {
        snapshot,
        local_peer: 0,
        lines: vec![],
    }
}

#[test]
fn city_chat_selected_portraits_and_clicks_use_the_same_compact_descending_order() {
    let mut assets = synthetic_assets();
    for (token, states) in assets.chat_portraits.iter_mut().enumerate() {
        *states = [100 + token * 3, 101 + token * 3, 102 + token * 3];
    }
    // Distinct texture pixels let us identify the real drawing's image choice.
    for (index, surface) in assets.generic.iter_mut().enumerate() {
        surface.pixels = vec![index as u8, 0, 0, 255];
    }
    let layout = &assets.chat_art.layout;
    let point = |bounds: [f32; 4]| {
        Some([
            (bounds[0] + bounds[2]) as i32,
            (bounds[1] + bounds[3]) as i32,
        ])
    };
    for count in [3, 4] {
        let chat = recipient_chat(count);
        let mut panel = crate::chat_panel::Panel::default();
        panel.select_player(0, &chat);
        for highest in (1..count).rev() {
            let expected: Vec<_> = (1..=highest).rev().collect();
            assert_eq!(panel.recipient_rows(&chat), expected);
            panel.pointer(None);
            let surfaces = assets.chat_surfaces(&chat, &panel, 0).unwrap();
            assert_eq!(surfaces.len(), expected.len() + 5);
            // Surface zero is the solid backing, followed by visible portraits.
            for (slot, row) in expected.iter().enumerate() {
                let portrait = &surfaces[slot + 1];
                assert_eq!(portrait.pixels[0], (100 + row * 3) as u8);
                assert_eq!(&portrait.vertices[0][..2], &layout.icons[slot][..2]);
            }
            let click = point(layout.icons[0]);
            panel.pointer(click);
            let hover = assets.chat_surfaces(&chat, &panel, 0).unwrap();
            assert_eq!(hover[1].pixels[0], (102 + highest * 3) as u8);
            panel.mouse(click, true, layout, &chat);
            let held = assets.chat_surfaces(&chat, &panel, 0).unwrap();
            assert_eq!(held[1].pixels[0], (101 + highest * 3) as u8);
            panel.mouse(click, false, layout, &chat);
            assert!(!panel.recipients.0[highest]);
        }
        assert!(panel.recipient_rows(&chat).is_empty());
        // Clicking the now-empty portrait slot cannot add a recipient.
        panel.mouse(point(layout.icons[0]), true, layout, &chat);
        panel.mouse(point(layout.icons[0]), false, layout, &chat);
        assert!(panel.recipient_rows(&chat).is_empty());
        panel.mouse(point(layout.all), true, layout, &chat);
        panel.mouse(point(layout.all), false, layout, &chat);
        assert_eq!(
            panel.recipient_rows(&chat),
            (1..count).rev().collect::<Vec<_>>()
        );
        if count == 4 {
            // Remove a middle recipient too: the remaining lower one moves
            // into exactly that slot, and clicking it removes that player.
            panel.mouse(point(layout.icons[1]), true, layout, &chat);
            panel.mouse(point(layout.icons[1]), false, layout, &chat);
            assert_eq!(panel.recipient_rows(&chat), [3, 1]);
            panel.pointer(None);
            let surfaces = assets.chat_surfaces(&chat, &panel, 0).unwrap();
            assert_eq!(surfaces.len(), 7);
            assert_eq!(surfaces[2].pixels[0], 103);
            assert_eq!(&surfaces[2].vertices[0][..2], &layout.icons[1][..2]);
            panel.mouse(point(layout.icons[1]), true, layout, &chat);
            panel.mouse(point(layout.icons[1]), false, layout, &chat);
            assert_eq!(panel.recipient_rows(&chat), [3]);
        }
    }
}

#[test]
fn city_chat_action_images_and_caption_alignment_match_the_original_widgets() {
    let mut assets = synthetic_assets();
    for (index, surface) in assets.generic.iter_mut().enumerate() {
        surface.pixels = vec![index as u8, 0, 0, 255];
    }
    for id in [1481, 1482, 1483, 1761] {
        assets.strings[id] = vec![b'A' - 32];
    }
    let chat = recipient_chat(1);
    let mut panel = crate::chat_panel::Panel::default();
    panel.select_player(0, &chat);
    let layout = &assets.chat_art.layout;
    for (button, bounds, normal, hover, held) in
        [(1, layout.all, 82, 83, 84), (2, layout.close, 85, 86, 87)]
    {
        panel.pointer(None);
        assert_eq!(
            assets.chat_surfaces(&chat, &panel, 0).unwrap()[button].pixels[0],
            normal
        );
        let p = Some([
            (bounds[0] + bounds[2]) as i32,
            (bounds[1] + bounds[3]) as i32,
        ]);
        panel.pointer(p);
        assert_eq!(
            assets.chat_surfaces(&chat, &panel, 0).unwrap()[button].pixels[0],
            hover
        );
        panel.mouse(p, true, layout, &chat);
        assert_eq!(
            assets.chat_surfaces(&chat, &panel, 0).unwrap()[button].pixels[0],
            held
        );
        // Release elsewhere so Cancel doesn't close while checking captions.
        panel.mouse(None, false, layout, &chat);
    }
    let surfaces = assets.chat_surfaces(&chat, &panel, 0).unwrap();
    let font = &surfaces[surfaces.len() - 2];
    for (caption, bounds) in [layout.title, layout.to, layout.all, layout.close]
        .into_iter()
        .enumerate()
    {
        let vertices = &font.vertices[caption * 6..caption * 6 + 6];
        let origin: [f32; 2] = std::array::from_fn(|axis| {
            vertices
                .iter()
                .map(|v| v[axis])
                .fold(f32::INFINITY, f32::min)
        });
        let x = if caption == 1 {
            bounds[0] + 2.
        } else {
            bounds[0] + ((bounds[2] - bounds[0] - 3.) * 0.5 + 0.5).trunc()
        };
        let y = bounds[1] + ((bounds[3] - bounds[1] - 6.) * 0.5).trunc();
        assert_eq!(origin, [x - 0.5, y - 0.5], "caption {caption}");
    }
}

#[test]
fn city_chat_bad_recipient_roster_and_hostile_peer_line_remain_drawable() {
    use openmt2001::network::chat::Line;
    let assets = accented_chat_assets();
    let mut chat = recipient_chat(4);
    let mut panel = crate::chat_panel::Panel::default();
    panel.select_player(0, &chat);
    chat.lines = vec![Line {
        row: 1,
        token: 1,
        text: b"Peer: hello world".to_vec(),
    }];
    assert_eq!(panel.recipient_rows(&chat), [3, 2, 1]);
    assets.chat_surfaces(&chat, &panel, 0).unwrap();
    // A stale/all-selected set can include local, empty, closed or invalid
    // character rows. The displayed projection and clicks omit them together.
    chat.snapshot.rows[1].player.token = -1;
    chat.snapshot.rows[2].player.token = i8::MAX;
    chat.snapshot.rows[3].player.kind = openmt2001::network::RowKind::Closed;
    assert!(panel.recipient_rows(&chat).is_empty());
    for text in crate::ui::peer_text_test::cases() {
        chat.lines[0] = Line {
            row: usize::MAX,
            token: i8::MIN,
            text,
        };
        assets.chat_surfaces(&chat, &panel, 0).unwrap();
    }
    let p = Some([60, 670]);
    panel.mouse(p, true, &assets.chat_art.layout, &chat);
    panel.mouse(p, false, &assets.chat_art.layout, &chat);
    assert!(panel.open);
    assert!(panel.recipient_rows(&chat).is_empty());
}

#[test]
fn comparison_token_click_selects_the_ranked_player_on_matching_release() {
    let mut assets = synthetic_assets();
    for regions in &mut assets.regions {
        for slot in 0..6 {
            let top = 328. + slot as f32 * 24.;
            regions[59 + slot] = [6., top, 29., top + 24.];
        }
    }
    let mut view = View::new(Data {
        objective: 0,
        rows: vec![(2, [200.; 9]), (0, [100.; 9]), (1, [300.; 9])],
    });
    let chat = recipient_chat(4);
    let mut panel = crate::chat_panel::Panel::default();
    for open in [false, true] {
        view.state.open = open;
        for (slot, expected) in [1, 2, 0].into_iter().enumerate() {
            let point = Some([36, 680 + slot as i32 * 48]);
            assert_eq!(view.chat_mouse(&assets, point, true), None);
            let player = view.chat_mouse(&assets, point, false).unwrap();
            assert_eq!(player, expected);
            panel.select_player(player, &chat);
            assert!(panel.open);
            if player == 0 {
                assert_eq!(panel.recipient_rows(&chat), [3, 2, 1]);
            } else {
                assert_eq!(panel.recipient_rows(&chat), [player]);
            }
            panel.close();
        }
        view.chat_mouse(&assets, Some([36, 680]), true);
        assert_eq!(view.chat_mouse(&assets, Some([36, 728]), false), None);
        view.chat_mouse(&assets, Some([36, 680]), true);
        assert_eq!(view.chat_mouse(&assets, None, false), None);
        assert_eq!(view.chat_mouse(&assets, Some([36, 824]), true), None);
        assert_eq!(view.chat_mouse(&assets, Some([36, 824]), false), None);
    }
}

#[test]
fn comparison_token_press_survives_refresh_and_resolves_the_current_ranked_player() {
    let mut assets = synthetic_assets();
    for regions in &mut assets.regions {
        regions[59] = [6., 328., 29., 352.];
    }
    let mut old = View::new(Data {
        objective: 0,
        rows: vec![(1, [200.; 9]), (0, [100.; 9])],
    });
    let point = Some([36, 680]);
    assert_eq!(old.chat_mouse(&assets, point, true), None);
    let mut refreshed = View::new(old.data.clone());
    refreshed.retain_ui_from(&old);
    assert_eq!(refreshed.chat_mouse(&assets, point, false), Some(1));

    // 0x427210 resolves the armed rank slot against the refreshed owner order.
    let mut reordered = View::new(Data {
        objective: 0,
        rows: vec![(1, [100.; 9]), (0, [300.; 9])],
    });
    reordered.retain_ui_from(&old);
    assert_eq!(reordered.chat_mouse(&assets, point, false), Some(0));
    assert_eq!(reordered.chat_mouse(&assets, point, false), None);
}

#[test]
fn cash_warning_overlay_follows_manager_identity_clock_and_open_state() {
    let mut assets = synthetic_assets();
    let warning_image = openmt2001::gameplay_values::panels::COMPARISON_CASH_WARNING_IMAGE;
    assets.generic[warning_image].pixels = vec![71, 83, 97, 255];
    assets.generic[10].pixels = vec![13, 29, 43, 255];
    let mut players = [[0u8; 440]; 3];
    for p in &mut players {
        p[0x154] = b'Z';
    }
    // Manager 2 leads the ranking; manager 0 is in the second screen slot.
    let rows = [(0, 30.), (2, 80.), (1, 10.)];
    let mut presentation = Presentation::new(&rows);
    let mut view = View::new(Data {
        objective: 0,
        rows: rows.iter().map(|&(p, value)| (p, [value; 9])).collect(),
    });
    for clock in [0, 16, 17, 31, 32, 49] {
        presentation.observe_cash_status(&[0, 0, 7, 0, 0, 0], clock);
        let mut snapshot = Runtime::new(view.data.clone()).snapshot;
        snapshot.presentation = presentation.clone();
        view.dirty = false;
        view.apply_live(&snapshot);
        assert_eq!(
            view.presentation.cash_warnings[2],
            matches!(clock, 17 | 31 | 49)
        );
        for open in [true, false] {
            view.state.open = open;
            let surfaces = assets
                .surfaces(
                    &view.state,
                    &players,
                    &rows,
                    &[true; 6],
                    &view.presentation,
                    None,
                    None,
                    true,
                )
                .unwrap();
            let overlays: Vec<_> = surfaces
                .iter()
                .enumerate()
                .filter(|(_, s)| s.pixels == [71, 83, 97, 255] && !s.vertices.is_empty())
                .collect();
            let visible = open && matches!(clock, 17 | 31 | 49);
            assert_eq!(
                overlays.len(),
                usize::from(visible),
                "clock {clock}, open {open}"
            );
            if visible {
                let (index, overlay) = overlays[0];
                let normal = &surfaces[index - 1];
                assert_eq!(normal.pixels, [13, 29, 43, 255]);
                assert_eq!(
                    normal.vertices, overlay.vertices,
                    "overlay uses the exact cash-icon rectangle"
                );
                assert_eq!(overlay.vertices[0][1], assets.regions[1][13][1]);
            }
        }
    }
    presentation.observe_cash_status(&[0; 6], 17);
    assert_eq!(presentation.cash_warnings, [false; 6]);
}

#[test]
fn negative_money_targets_color_the_amount_before_interpolation_crosses_zero() {
    let assets = synthetic_assets();
    let mut player = [0u8; 440];
    player[0x154] = b'Q';
    let negative = openmt2001::gameplay_values::panels::TEXT_PALETTE.colors[6];
    let rgb = [16, 8, 0].map(|shift| ((negative >> shift) & 255) as f32 / 255.);
    for mode in 0..9 {
        for target in [-12., 0., -0., 14., f32::NAN] {
            let mut state = State::new(0);
            state.mode = mode;
            let rows = [(0, target)];
            let mut presentation = Presentation::new(&[(0, 21.)]);
            presentation.amounts[0].target = target;
            let surfaces = assets
                .surfaces(
                    &state,
                    &[player],
                    &rows,
                    &[true; 6],
                    &presentation,
                    None,
                    None,
                    true,
                )
                .unwrap();
            let red = surfaces
                .iter()
                .rev()
                .take(2)
                .flat_map(|s| &s.vertices)
                .any(|v| v[3..6] == rgb);
            assert_eq!(
                red,
                matches!(mode, 0 | 3 | 4 | 5) && (target.is_nan() || target < 0.),
                "mode {mode}, target {target}"
            );
        }
    }
}

#[test]
fn transition_frames_keep_portraits_and_withhold_report_body() {
    let assets = synthetic_assets();
    let state = State::new(0);
    let mut player = [0u8; 440];
    player[0x154] = b'Q';
    let rows = [(0, 43.)];
    let presentation = Presentation::new(&rows);
    for frame in 0..9 {
        let surfaces = assets
            .surfaces_at_frame(
                &state,
                &[player],
                &rows,
                &[true; 6],
                &presentation,
                None,
                None,
                true,
                frame,
                None,
            )
            .unwrap();
        // Model, toggle backing/glyph, retained portrait, row placeholder
        // surface and fonts; the report controls and amounts are absent.
        assert_eq!(surfaces.len(), assets.model_surfaces(frame).len() + 6);
    }
    let open = assets
        .surfaces_at_frame(
            &state,
            &[player],
            &rows,
            &[true; 6],
            &presentation,
            None,
            None,
            true,
            9,
            None,
        )
        .unwrap();
    assert!(open.len() > assets.model_surfaces(9).len() + 6);
}

#[test]
fn comparison_draw_selects_normal_held_and_hover_portrait_images() {
    let mut assets = synthetic_assets();
    assets.icons[0] = 191;
    assets.chat_portraits[0] = [191, 192, 193];
    for (index, surface) in assets.generic.iter_mut().enumerate() {
        surface.pixels = vec![index as u8, 0, 0, 255];
    }
    let mut player = [0u8; 440];
    player[0x154] = b'Q';
    let rows = [(0, 43.)];
    let state = State::new(0);
    let presentation = Presentation::new(&rows);
    for (feedback, expected) in [
        (None, 191),
        (Some((0, 1)), 192),
        (Some((0, 2)), 193),
        (Some((1, 2)), 191),
    ] {
        let surfaces = assets
            .surfaces_at_frame(
                &state,
                &[player],
                &rows,
                &[true; 6],
                &presentation,
                None,
                None,
                true,
                9,
                feedback,
            )
            .unwrap();
        let portraits: Vec<_> = surfaces
            .iter()
            .filter_map(|s| (191..=193).contains(&s.pixels[0]).then_some(s.pixels[0]))
            .collect();
        assert_eq!(portraits, vec![expected]);
    }
}

use super::*;

fn font() -> Vec<u8> {
    let mut tab = vec![0; 4 + 95 * 44];
    tab[..4].copy_from_slice(&95u32.to_le_bytes());
    for glyph in 0..95 {
        for (offset, value) in [(32, 9i32), (36, 7), (40, 4)] {
            let at = 4 + glyph * 44 + offset;
            tab[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    tab
}

#[test]
fn plate_text_keeps_full_glyphs_and_bottom_aligns_cash_using_font_metrics() {
    use openmt2001::gameplay_values::panels::AUCTION_PARTICIPANT_TEXT_INSET as INSET;
    let tab = font();
    let text = b"Alpha j".map(|b| b - b' ');
    for bounds in [[10., 20., 120., 55.], [10., 20., 40., 55.]] {
        for bottom in [false, true] {
            let mut pages = vec![Surface::solid()];
            participant_text(&mut pages, &tab, &text, bounds, bottom, u32::MAX).unwrap();
            assert_eq!(pages[0].vertices.len(), text.len() * 6);
            for glyph in pages[0].vertices.as_chunks::<6>().0.iter() {
                let low = |axis| glyph.iter().map(|v| v[axis]).fold(f32::INFINITY, f32::min);
                let high = |axis| {
                    glyph
                        .iter()
                        .map(|v| v[axis])
                        .fold(f32::NEG_INFINITY, f32::max)
                };
                assert_eq!(high(0) - low(0), 9., "long names must not shrink");
                assert_eq!(high(1) - low(1), 7., "descenders must not clip");
                if bottom {
                    // Bottom alignment uses line height, then adds the glyph's rise.
                    assert_eq!(high(1), bounds[3] - INSET + 4. - 0.5);
                } else {
                    assert_eq!(low(1), bounds[1] + INSET + 4. - 0.5);
                }
            }
            let right = pages[0]
                .vertices
                .iter()
                .map(|v| v[0])
                .fold(f32::NEG_INFINITY, f32::max);
            // The final glyph includes the pixel omitted by the inter-glyph gap.
            let edge = bounds[2] - INSET + 1. - 0.5;
            // Negative offsets for overlong names truncate toward zero.
            assert!((edge..=edge + 1.).contains(&right));
        }
    }
}

fn assets(tokens: [Vec<Surface>; 3]) -> Assets {
    let panel = || Panel {
        base: vec![],
        fill: Surface::solid(),
        title: [0., 0., 110., 40.],
        regions: vec![],
        backing: [0., 0., 110., 40.],
    };
    let mut title_icon = Surface::solid();
    title_icon.pixels = vec![91, 81, 71, 255];
    Assets {
        bid: panel(),
        timer: panel(),
        top: panel(),
        layout: panel(),
        map: panel(),
        map_texture: Surface::solid(),
        ownership_texture: Surface::solid(),
        background: 0,
        category_titles: vec![],
        character_colors: vec![0x345678; 10],
        portraits: vec![title_icon; 10],
        participant_tokens: tokens,
        buttons: [[0.; 4]; 5],
        hidden_bid_toggle: [0.; 4],
        textures: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        toggle_indicators: std::array::from_fn(|_| Surface::solid()),
        fonts: [vec![], vec![]],
        tabs: [vec![], vec![]],
        label_font: vec![Surface::solid()],
        label_tab: font(),
        text_colors: vec![u32::MAX; 18],
        strings: vec![vec![]; 4096],
        timer_labels: [vec![], vec![]],
    }
}

#[test]
fn all_seat_plates_draw_supplied_bare_tokens_instead_of_title_portraits() {
    // Each bank has authored, deliberately different dimensions and pixels.
    let sizes = [[5, 7], [9, 11], [13, 17]];
    let pixels = sizes.map(|[width, height]| {
        (0..10)
            .map(|i| [i, width as u8, height as u8, 255].repeat((width * height) as usize))
            .collect::<Vec<_>>()
    });
    let generics = std::array::from_fn::<_, 3, _>(|bank| TextureSet {
        textures: pixels[bank]
            .iter()
            .map(|p| openmt2001::texture::TextureRecord {
                header: [0; 14],
                width: sizes[bank][0],
                height: sizes[bank][1],
                texels: p,
            })
            .collect(),
    });
    let art = openmt2001::game_data::presentation::CharacterArt {
        badges: [0; 10],
        portraits: std::array::from_fn(|i| (9 - i) as u32),
        outcome_portraits: [0; 14],
    };
    let assets = assets(
        generics
            .each_ref()
            .map(|generic| participant_images(generic, &art).unwrap()),
    );
    let participants = (0..6)
        .map(|character| crate::auction_labels::Participant {
            name: b"Alpha".to_vec(),
            character,
            seated: true,
            label: crate::auction_labels::Label {
                status: crate::auction_labels::Text::Empty,
                status_font: 0,
                cash: 123,
                cash_color: 0,
            },
            high_bidder: false,
            winner: false,
        })
        .collect::<Vec<_>>();
    for (display, bank, expected_size) in [
        ([800, 600], 1, [9, 11]),
        ([1024, 768], 2, [13, 17]),
        ([640, 480], 0, [5, 7]),
        ([1600, 1200], 1, [9, 11]),
        ([1280, 960], 0, [5, 7]),
        ([1920, 1080], 2, [13, 17]),
    ] {
        let mut surfaces = vec![];
        let projection = Projection::new(
            [1280., 960.],
            crate::render_settings::FrameLayout::Stretch,
            display,
        );
        assets
            .participant_surfaces(&mut surfaces, &participants, projection)
            .unwrap();
        assert_eq!(surfaces.len(), participants.len() * 3);
        for (slot, plate) in surfaces.as_chunks::<3>().0.iter().enumerate() {
            let icon = &plate[1];
            assert_eq!([icon.width, icon.height], expected_size, "{display:?}");
            assert_eq!(icon.pixels, pixels[bank][9 - slot]);
            assert_ne!(icon.pixels, assets.portraits[slot].pixels);
            let extent = |axis| {
                icon.vertices
                    .iter()
                    .map(|v| v[axis])
                    .fold(f32::NEG_INFINITY, f32::max)
                    - icon
                        .vertices
                        .iter()
                        .map(|v| v[axis])
                        .fold(f32::INFINITY, f32::min)
            };
            let height =
                crate::auction_labels::Bounds::from_projected([0., 0.], [37, 29], false, false)
                    .name_cash[3];
            assert!((extent(0) - height).abs() < 0.001);
            assert!((extent(1) - height).abs() < 0.001);
        }
    }
}

#[test]
fn participant_frame_alpha_preserves_character_word_arithmetic() {
    let mut assets = assets(std::array::from_fn(|_| vec![Surface::solid(); 10]));
    let participant = crate::auction_labels::Participant {
        name: b"Alpha".to_vec(),
        character: 0,
        seated: true,
        label: crate::auction_labels::Label {
            status: crate::auction_labels::Text::Empty,
            status_font: 0,
            cash: 123,
            cash_color: 0,
        },
        high_bidder: false,
        winner: false,
    };
    // Invented non-opaque colours independently exercise ordinary and wrapping
    // byte arithmetic. RGB must survive; outlines stay separately opaque.
    for (color, expected) in [
        (0x71345678, [112, 112, 240, 112, 240, 240]),
        (0x00345678, [255, 255, 127, 255, 127, 127]),
    ] {
        assets.character_colors[0] = color;
        let mut surfaces = vec![];
        assets
            .participant_surfaces(
                &mut surfaces,
                std::slice::from_ref(&participant),
                Projection::default(),
            )
            .unwrap();
        let fill = &surfaces[0];
        assert_eq!(fill.alpha.len(), 6 + 2 * 30);
        for frame in fill.alpha[6..].as_chunks::<30>().0 {
            assert_eq!(&frame[..6], &expected);
            assert!(frame[6..].iter().all(|&alpha| alpha == 255));
        }
        for vertex in &fill.vertices[6..12] {
            assert_eq!(&vertex[3..6], &[52. / 255., 86. / 255., 120. / 255.]);
        }
    }
}

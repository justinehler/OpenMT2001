use super::*;

fn font_table() -> Vec<u8> {
    let count = 128usize;
    let mut tab = vec![0; 4 + count * 44];
    tab[..4].copy_from_slice(&(count as u32).to_le_bytes());
    for glyph in 0..count {
        let at = 4 + glyph * 44;
        for (i, uv) in [0.125f32, 0.75, 0.875, 0.75, 0.875, 0.25, 0.125, 0.25]
            .into_iter()
            .enumerate()
        {
            tab[at + i * 4..at + i * 4 + 4].copy_from_slice(&uv.to_le_bytes());
        }
        metric(&mut tab, glyph, 32, 11);
        metric(&mut tab, glyph, 36, 15);
    }
    tab
}

fn metric(tab: &mut [u8], glyph: usize, field: usize, value: i32) {
    let at = 4 + glyph * 44 + field;
    tab[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn list_glyphs_retain_overhang_and_uvs_on_both_pages() {
    let mut tab = font_table();
    metric(&mut tab, 1, 40, -4);
    metric(&mut tab, 96, 40, 4);
    let layout = openmt2001::frontend_list::Layout::new([10., 20., 24., 48.], 10., 2.).unwrap();
    assert_eq!(layout.visible_rows(), 2);
    let mut pages = [Surface::solid(), Surface::solid()];
    list_text(&mut pages, &tab, &[1, 96], layout, 0).unwrap();
    list_text(&mut pages, &tab, &[1, 96], layout, 1).unwrap();
    assert_eq!(pages.each_ref().map(|p| p.vertices.len()), [12, 12]);
    assert_eq!(pages[0].vertices[2][1], 17.5, "top overhang survives");
    assert_eq!(pages[1].vertices[1][0], 32.5, "right overhang survives");
    assert_eq!(pages[1].vertices[6][1], 50.5, "last-row descender survives");
    for page in pages {
        for row in page.vertices.as_chunks::<6>().0 {
            assert_eq!(row[0][6..], [0.125, 0.75]);
            assert_eq!(row[1][6..], [0.875, 0.75]);
            assert_eq!(row[2][6..], [0.875, 0.25]);
        }
    }
}

#[test]
fn style9_centers_mixed_rows_from_the_first_extent_and_keeps_line_pitch() {
    let mut tab = font_table();
    metric(&mut tab, 1, 36, 4);
    metric(&mut tab, 1, 40, 1);
    metric(&mut tab, 2, 36, 18);
    metric(&mut tab, 2, 40, 2);
    metric(&mut tab, usize::from(b'W' - 32), 36, 8);
    let mut pages = [Surface::solid(), Surface::solid()];
    text_widget_style9(&mut pages, &tab, &[1, 0, 2], [10., 20., 25., 70.], u32::MAX).unwrap();
    let vertices = &pages[0].vertices;
    assert_eq!(vertices.len(), 12);
    assert_eq!(
        vertices[2][1], 40.5,
        "two rows use the first extent of five"
    );
    assert_eq!(vertices[8][1], 49.5, "second row advances by the W pitch");
    let first_positions = vertices.iter().map(|v| [v[0], v[1]]).collect::<Vec<_>>();
    metric(&mut tab, 2, 36, 31);
    let mut taller = [Surface::solid(), Surface::solid()];
    text_widget_style9(
        &mut taller,
        &tab,
        &[1, 0, 2],
        [10., 20., 25., 70.],
        u32::MAX,
    )
    .unwrap();
    assert_eq!(&taller[0].vertices[..6], &vertices[..6]);
    assert_eq!(taller[0].vertices[8][1], first_positions[8][1]);
}

#[test]
fn style9_empty_text_emits_no_geometry() {
    let mut pages = [Surface::solid(), Surface::solid()];
    text_widget_style9(
        &mut pages,
        &font_table(),
        &[],
        [10., 20., 25., 70.],
        u32::MAX,
    )
    .unwrap();
    assert!(pages.iter().all(|page| page.vertices.is_empty()));
}

//! Original42ad50 civic/utility icons and strategic short-label placement.
use openmt2001::{
    gameplay_values::panels::{STRATEGIC_LABEL_BASELINE, STRATEGIC_LABEL_GAP},
    pe::PeImage,
};
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    pub texture: usize,
    pub color: u32,
}
pub fn icon(image: &PeImage<'_>, text_id: u32) -> Result<Option<Icon>, String> {
    let data = image.game_data()?;
    let Ok(icons) = data.get(openmt2001::game_data::panels::STRATEGIC_ICONS) else {
        return Ok(None);
    };
    for row in &icons.rows {
        if row.label.0 == text_id {
            return Ok(Some(Icon {
                texture: row.texture as usize,
                color: row.color,
            }));
        }
    }
    Ok(None)
}
pub fn label_point(point: [f32; 2], width: f32) -> [f32; 2] {
    [
        (f64::from(point[0]) - f64::from((width * 0.5).trunc())) as f32,
        (f64::from(point[1]) + 19.) as f32,
    ]
}
/// Use the same glyph metrics for a projected label and its cached width.
pub fn label_glyphs(
    tab: &[u8],
    text: &[u8],
    point: [f32; 2],
    width: f32,
) -> Result<Vec<openmt2001::font::GlyphQuad>, String> {
    let label = label_point(point, width);
    openmt2001::font::Font::parse(tab)?.layout(
        text,
        openmt2001::font::Layout {
            origin: [label[0].trunc() + 2., label[1].trunc()],
            depth: 0.5,
            scale: 1.,
            // 42ad50 renders a font0 text widget. Its startup spacing is
            // shared with 4e74f0 measurement; its baseline starts at zero.
            gap: STRATEGIC_LABEL_GAP,
            baseline: STRATEGIC_LABEL_BASELINE,
        },
    )
}

pub fn background(point: [f32; 2]) -> [f32; 4] {
    [
        point[0] - 15.,
        point[1] - 15.,
        point[0] + 16.,
        point[1] + 16.,
    ]
}
pub fn icon_point(point: [f32; 2], size: [u32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| point[i] - (size[i] / 2) as f32)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn font() -> Vec<u8> {
        let mut tab = crate::ui::synthetic_text_font(8, 13);
        for (glyph, width, rise) in [(1usize, 5i32, 3i32), (2, 11, 4), (3, 7, 2)] {
            let at = 4 + glyph * 44;
            tab[at + 32..at + 36].copy_from_slice(&width.to_le_bytes());
            tab[at + 40..at + 44].copy_from_slice(&rise.to_le_bytes());
        }
        tab
    }

    #[test]
    fn projected_label_advances_match_cached_measurement() {
        let tab = font();
        let text = [1, 2, 3, 2, 1];
        let width = crate::ui::text_width(&tab, &text, 1.).unwrap() as f32;
        let quads = label_glyphs(&tab, &text, [77.75, 53.25], width).unwrap();
        let left = quads[0].positions[0][0];
        for (index, quad) in quads.iter().enumerate() {
            let prefix = crate::ui::text_width(&tab, &text[..index], 1.).unwrap() as f32;
            assert_eq!(quad.positions[0][0] - left, prefix, "glyph {index}");
        }
    }

    #[test]
    fn projected_label_baseline_and_edge_clipping_match_widget_text() {
        let tab = font();
        let text = [1, 2, 3, 2, 1];
        let width = crate::ui::text_width(&tab, &text, 1.).unwrap() as f32;
        for point in [[8.75, 53.25], [77.75, 53.25]] {
            let anchor = label_point(point, width);
            let origin = [anchor[0].trunc() + 2., anchor[1].trunc()];
            let mut pages = vec![crate::ui::Surface::solid(); 2];
            let canvas = [0., 0., 83., 123.];
            crate::ui::text(
                &mut pages,
                &tab,
                &text,
                [origin[0], origin[1], 200., 200.],
                false,
                0xffffffff,
            )
            .unwrap();
            // GPU viewport clipping crops the submitted map quads. Compare
            // the surviving spans with the ordinary widget's measured glyphs.
            let visible = |bounds: [f32; 4]| {
                let [l, t, r, b] = bounds;
                let clipped = [
                    l.max(canvas[0]),
                    t.max(canvas[1]),
                    r.min(canvas[2]),
                    b.min(canvas[3]),
                ];
                (clipped[0] < clipped[2] && clipped[1] < clipped[3]).then_some(clipped)
            };
            let expected: Vec<_> = pages[0]
                .vertices
                .as_chunks::<6>()
                .0
                .iter()
                .filter_map(|q| visible([q[0][0], q[2][1], q[1][0], q[0][1]]))
                .collect();
            let actual: Vec<_> = label_glyphs(&tab, &text, point, width)
                .unwrap()
                .iter()
                .filter_map(|q| {
                    visible([
                        q.positions[0][0],
                        q.positions[2][1],
                        q.positions[1][0],
                        q.positions[0][1],
                    ])
                })
                .collect();
            assert_eq!(actual, expected, "point {point:?}");
            assert!(actual.len() < text.len(), "exercise viewport edge clipping");
        }
    }

    #[test]
    #[ignore = "private original strategic label fixture"]
    fn matches_native_strategic_labels() {
        let exe = std::fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let b = std::fs::read(openmt2001::fixtures::path("NATIVE_STRATEGIC_LABELS")).unwrap();
        assert_eq!(&b[..8], b"MTSTLBL1");
        let mut at = 8;
        let word = |at: &mut usize| {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v
        };
        let count = word(&mut at);
        for _ in 0..count {
            let id = word(&mut at);
            let point = std::array::from_fn(|_| f32::from_bits(word(&mut at)) * 0.5);
            let width = f32::from_bits(word(&mut at));
            let size = std::array::from_fn(|_| word(&mut at));
            for v in label_point(point, width) {
                assert_eq!(v.to_bits(), word(&mut at));
            }
            let present = word(&mut at) != 0;
            let actual = icon(&image, id).unwrap();
            assert_eq!(actual.is_some(), present);
            if let Some(actual) = actual {
                for v in background(point) {
                    assert_eq!(v.to_bits(), word(&mut at));
                }
                assert_eq!(actual.color, word(&mut at));
                for v in icon_point(point, size) {
                    assert_eq!(v.to_bits(), word(&mut at));
                }
                assert_eq!(actual.texture, word(&mut at) as usize);
            }
        }
        assert_eq!(at, b.len());
    }
}

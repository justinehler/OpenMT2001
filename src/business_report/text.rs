//! Original430480 two-column admission and4419f0 per-line palette selection.
use crate::{pe::PeImage, x87::Sum};

/// Widths come from the last left line and first incoming right line in the
/// original font. Overflow inserts a blank right line, then pads the left list.
pub fn value_wrap(field: [f32; 2], margin: i32, widths: [i32; 2]) -> Result<bool, String> {
    let mut available = Sum::from_f32(field[1])?;
    available.add_f32(-field[0])?;
    available.add(Sum::from_i32(margin.wrapping_mul(2)).negated());
    Ok(widths[0].wrapping_add(widths[1]) > available.ftol_low_word())
}

///440b10 stores bytes, and4419f0 alternates palettes only when flag==1.
pub fn color(image: &PeImage<'_>, style: [u32; 3], ui_tick: u32) -> Result<u32, String> {
    let index = palette_index(style, ui_tick);
    image
        .game_data()?
        .get(crate::game_data::panels::TEXT_PALETTE)
        .map_err(|error| error.to_string())?
        .colors
        .get(usize::from(index))
        .copied()
        .ok_or_else(|| format!("report text palette index {index} is out of range"))
}

pub fn palette_index(style: [u32; 3], ui_tick: u32) -> u8 {
    if style[2] as u8 == 1 && ui_tick & 31 > 16 {
        style[1] as u8
    } else {
        style[0] as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        executable::notice::Report,
        game_data::{
            Absence, SourceId, StoreBuilder,
            panels::{TEXT_PALETTE, TextPalette},
        },
    };

    // Header-only invented PE: no legacy palette address is available to read.
    fn fixture(base: u32) -> Vec<u8> {
        let mut bytes = vec![0; 0xb8];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        bytes[0xb4..0xb8].copy_from_slice(&base.to_le_bytes());
        bytes
    }

    #[test]
    fn colors_use_named_palette_without_legacy_image_bytes() {
        for (layout, base) in [0x1100_0000, 0x2300_0000, 0x3700_0000, 0x4900_0000]
            .into_iter()
            .enumerate()
        {
            let bytes = fixture(base);
            let palette = TextPalette {
                colors: std::array::from_fn(|i| 0xab123400 + (layout * 32 + i) as u32),
            };
            let mut builder = StoreBuilder::new(Report::default());
            builder
                .declare(TEXT_PALETTE, SourceId(0), 0, vec![], vec![])
                .unwrap();
            builder
                .insert(TEXT_PALETTE, palette.clone(), false)
                .unwrap();
            let store = builder.finish().unwrap();
            let image = PeImage::with_game_data(&bytes, &store).unwrap();
            assert_eq!(
                color(&image, [0x103, 0x107, 0x101], 16).unwrap(),
                palette.colors[3]
            );
            assert_eq!(
                color(&image, [0x103, 0x107, 0x101], 17).unwrap(),
                palette.colors[7]
            );
            assert_eq!(color(&image, [3, 7, 2], 17).unwrap(), palette.colors[3]);
            assert!(color(&image, [250, 7, 0], 0).is_err());
        }
    }

    #[test]
    fn missing_named_palette_reports_item_absence() {
        let bytes = fixture(0x1100_0000);
        let mut builder = StoreBuilder::new(Report::default());
        builder
            .declare(TEXT_PALETTE, SourceId(0), 0, vec![], vec![])
            .unwrap();
        builder.unavailable(TEXT_PALETTE, Absence::Missing).unwrap();
        let store = builder.finish().unwrap();
        let image = PeImage::with_game_data(&bytes, &store).unwrap();
        assert!(
            color(&image, [3, 7, 0], 0)
                .unwrap_err()
                .contains("panel.text_palette")
        );
    }

    #[test]
    #[ignore = "requires original430480/4419f0 executions"]
    fn matches_original_text_layout_and_palette() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_REPORT_TEXT")).unwrap();
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        assert_eq!(&bytes[..8], b"MTBTXT01");
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(word(8), 0x37f);
        let wraps = word(12) as usize;
        let colors = word(16) as usize;
        assert_eq!(bytes.len(), 20 + wraps * 24 + colors * 20);
        for i in 0..wraps {
            let at = 20 + i * 24;
            assert_eq!(
                value_wrap(
                    [f32::from_bits(word(at)), f32::from_bits(word(at + 4))],
                    word(at + 8) as i32,
                    [word(at + 12) as i32, word(at + 16) as i32]
                )
                .unwrap(),
                word(at + 20) != 0,
                "wrap{i}"
            );
        }
        for i in 0..colors {
            let at = 20 + wraps * 24 + i * 20;
            assert_eq!(
                color(
                    &image,
                    [word(at), word(at + 4), word(at + 8)],
                    word(at + 12)
                )
                .unwrap(),
                word(at + 16),
                "color{i}"
            );
        }
    }
}

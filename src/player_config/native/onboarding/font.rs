//! Text for the setup window. Setup runs before any game file is readable, so
//! the letters come from two small fonts built into the program (Noto Sans
//! Regular and Bold, Latin subset, SIL Open Font License; see
//! `licenses/NotoSans-OFL.txt`). Sizes are in logical points; the same
//! outlines are measured for layout and rasterised at the screen's own pixel
//! size, so text stays sharp on Retina and other high-density screens.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};

const REGULAR: &[u8] = include_bytes!("fonts/NotoSans-Regular.subset.ttf");
const BOLD: &[u8] = include_bytes!("fonts/NotoSans-Bold.subset.ttf");

pub(super) struct Fonts {
    regular: FontRef<'static>,
    bold: FontRef<'static>,
}

/// One letter drawn at a pixel size: coverage values and where they sit
/// relative to the pen position on the baseline.
pub(super) struct Raster {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub coverage: Vec<u8>,
}

impl Fonts {
    pub fn new() -> Self {
        Self {
            regular: FontRef::try_from_slice(REGULAR).expect("built-in regular font"),
            bold: FontRef::try_from_slice(BOLD).expect("built-in bold font"),
        }
    }
    fn face(&self, bold: bool) -> &FontRef<'static> {
        if bold { &self.bold } else { &self.regular }
    }
    /// `PxScale` is the height from the lowest descender to the highest
    /// ascender; type sizes are in ems, so convert.
    fn scale(&self, bold: bool, em: f32) -> PxScale {
        let face = self.face(bold);
        let per_em = face.height_unscaled() / face.units_per_em().unwrap_or(1000.);
        PxScale::from(em * per_em)
    }
    pub fn advance(&self, bold: bool, em: f32, character: char) -> f32 {
        let face = self.face(bold);
        face.as_scaled(self.scale(bold, em))
            .h_advance(face.glyph_id(character))
    }
    pub fn width(&self, text: &str, em: f32, bold: bool) -> f32 {
        text.chars()
            .map(|character| self.advance(bold, em, character))
            .sum()
    }
    /// The letter as coverage, `None` for a blank one.
    pub fn raster(&self, bold: bool, em: f32, character: char) -> Option<Raster> {
        let face = self.face(bold);
        let glyph = face
            .glyph_id(character)
            .with_scale_and_position(self.scale(bold, em), point(0., 0.));
        let outline = face.outline_glyph(glyph)?;
        let bounds = outline.px_bounds();
        let (width, height) = (bounds.width().ceil() as u32, bounds.height().ceil() as u32);
        if width == 0 || height == 0 {
            return None;
        }
        let mut coverage = vec![0u8; (width * height) as usize];
        outline.draw(|x, y, value| {
            if x < width && y < height {
                coverage[(y * width + x) as usize] = (value.clamp(0., 1.) * 255.).round() as u8;
            }
        });
        Some(Raster {
            width,
            height,
            left: bounds.min.x.floor() as i32,
            top: bounds.min.y.floor() as i32,
            coverage,
        })
    }

    /// The text cut to fit `max` points, with an ellipsis where it was cut.
    pub fn fit(&self, text: &str, em: f32, bold: bool, max: f32) -> String {
        if self.width(text, em, bold) <= max {
            return text.to_owned();
        }
        let dots = self.advance(bold, em, '\u{2026}');
        let mut out = String::new();
        let mut used = dots;
        for character in text.chars() {
            let next = self.advance(bold, em, character);
            if used + next > max {
                break;
            }
            used += next;
            out.push(character);
        }
        out.push('\u{2026}');
        out
    }
    /// A path or name cut in the middle, so both its start and its end show.
    pub fn fit_middle(&self, text: &str, em: f32, bold: bool, max: f32) -> String {
        if self.width(text, em, bold) <= max {
            return text.to_owned();
        }
        let characters: Vec<char> = text.chars().collect();
        let dots = self.advance(bold, em, '\u{2026}');
        let (mut head, mut tail) = (0usize, 0usize);
        let mut used = dots;
        loop {
            let take_head = head <= tail;
            let index = if take_head {
                head
            } else {
                characters.len() - 1 - tail
            };
            let Some(&character) = characters.get(index) else {
                break;
            };
            let next = self.advance(bold, em, character);
            if used + next > max || head + tail + 1 >= characters.len() {
                break;
            }
            used += next;
            if take_head {
                head += 1;
            } else {
                tail += 1;
            }
        }
        let start: String = characters[..head].iter().collect();
        let end: String = characters[characters.len() - tail..].iter().collect();
        format!("{start}\u{2026}{end}")
    }
    /// Words kept whole on lines of at most `max` points; a word longer than
    /// a line is cut. At most `lines` lines, the last ending in an ellipsis
    /// when text was left over.
    pub fn wrap(&self, text: &str, em: f32, bold: bool, max: f32, lines: usize) -> Vec<String> {
        let space = self.advance(bold, em, ' ');
        let mut out: Vec<String> = Vec::new();
        let mut line = String::new();
        let mut used = 0.;
        let words = text.split_whitespace();
        for word in words {
            let mut word = word.to_owned();
            loop {
                let size = self.width(&word, em, bold);
                let gap = if line.is_empty() { 0. } else { space };
                if used + gap + size <= max {
                    if !line.is_empty() {
                        line.push(' ');
                    }
                    line.push_str(&word);
                    used += gap + size;
                    break;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    used = 0.;
                    continue;
                }
                // One word wider than a whole line.
                let cut = self.fit(&word, em, bold, max);
                let kept = cut.trim_end_matches('\u{2026}').chars().count().max(1);
                out.push(word.chars().take(kept).collect());
                word = word.chars().skip(kept).collect();
                if word.is_empty() {
                    break;
                }
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
        if out.len() > lines {
            out.truncate(lines);
            if let Some(last) = out.last_mut() {
                last.push('\u{2026}');
                *last = self.fit(last, em, bold, max);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_fonts_cover_what_setup_says() {
        let fonts = Fonts::new();
        let text =
            "OpenMT2001 \u{b7} Version 1.4 (US) \u{2026} Install & Play 97.0 MB \u{e9}\u{f1}\u{fc}";
        for bold in [false, true] {
            for character in text.chars().filter(|c| *c != ' ') {
                assert!(
                    fonts.face(bold).glyph_id(character).0 != 0,
                    "{character:?} missing (bold: {bold})"
                );
                assert!(
                    fonts.raster(bold, 14., character).is_some(),
                    "{character:?}"
                );
            }
        }
    }

    #[test]
    fn the_subset_stays_small() {
        assert!(REGULAR.len() < 100_000 && BOLD.len() < 100_000);
    }

    #[test]
    fn widths_grow_with_size_and_bold_is_wider() {
        let fonts = Fonts::new();
        let text = "Choose Folder...";
        let small = fonts.width(text, 13., false);
        assert!(small > 60. && small < 130., "{small}");
        assert!((fonts.width(text, 26., false) / small - 2.).abs() < 0.01);
        assert!(fonts.width(text, 13., true) > small);
        assert_eq!(fonts.width("", 13., false), 0.);
    }

    #[test]
    fn rasters_sit_around_the_baseline() {
        let fonts = Fonts::new();
        let letter = fonts.raster(false, 40., 'H').unwrap();
        assert!(letter.top < 0, "a capital rises above the baseline");
        assert!(letter.top + letter.height as i32 <= 1);
        assert!(letter.coverage.iter().any(|v| *v > 200));
        let descender = fonts.raster(false, 40., 'g').unwrap();
        assert!(descender.top + descender.height as i32 > 3, "g drops below");
        assert!(fonts.raster(false, 40., ' ').is_none());
    }

    #[test]
    fn long_text_is_cut_to_fit_with_an_ellipsis() {
        let fonts = Fonts::new();
        let text = "A very long installed game folder name that cannot fit";
        let cut = fonts.fit(text, 14., false, 120.);
        assert!(cut.ends_with('\u{2026}'));
        assert!(fonts.width(&cut, 14., false) <= 120.);
        assert_eq!(fonts.fit("short", 14., false, 120.), "short");
        let middle = fonts.fit_middle(
            "/home/someone/.local/share/OpenMT2001/game-data",
            14.,
            false,
            150.,
        );
        assert!(
            middle.starts_with("/home") && middle.ends_with("data"),
            "{middle}"
        );
        assert!(middle.contains('\u{2026}'));
        assert!(fonts.width(&middle, 14., false) <= 150.);
    }

    #[test]
    fn wrapping_keeps_words_whole_and_limits_lines() {
        let fonts = Fonts::new();
        let text = "That folder holds a game disc image. Choose the image or its folder instead and try again.";
        let lines = fonts.wrap(text, 13., false, 200., 5);
        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|l| fonts.width(l, 13., false) <= 200.));
        assert_eq!(lines.join(" "), text);
        let short = fonts.wrap(text, 13., false, 200., 2);
        assert_eq!(short.len(), 2);
        assert!(short[1].ends_with('\u{2026}'));
        let giant = fonts.wrap(&"x".repeat(200), 13., false, 100., 3);
        assert!(giant.iter().all(|l| fonts.width(l, 13., false) <= 100.));
        assert!(fonts.wrap("", 13., false, 100., 3).is_empty());
    }
}

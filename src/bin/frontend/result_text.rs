//! Original4b22e8 result title draw: font4, center X=320, top Y=340,
//! white RGB with the 4b1eb0 controller's alpha byte. The shared title buffer
//! comes from localized IDs (4dad30) or literal script strings (4dad10).
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
use openmt2001::session::result::ResultPresentation;
use openmt2001::{
    archive::ArchiveIndex,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::Path};

pub struct Assets {
    pages: Vec<Surface>,
    tab: Vec<u8>,
    credit_heading_pages: Vec<Surface>,
    credit_heading_tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
}

impl Assets {
    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
    ) -> Result<Self, String> {
        Self::load_impl(index, archive, installer, language, None)
    }
    pub fn load_shared(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
        shared: &crate::ui_text::resources::UiTextResources,
    ) -> Result<Self, String> {
        Self::load_impl(index, archive, installer, language, Some(shared))
    }
    fn load_impl(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
        shared: Option<&crate::ui_text::resources::UiTextResources>,
    ) -> Result<Self, String> {
        let (pages, tab, credit_heading_pages, credit_heading_tab) = if let Some(shared) = shared {
            (
                shared.surfaces(4)?,
                shared.table(4)?.to_vec(),
                shared.surfaces(3)?,
                shared.table(3)?.to_vec(),
            )
        } else {
            let entry = index
                .find("gamedata2/font640/textures.gtd")
                .ok_or("result font archive missing")?;
            let set = TextureSet::parse(
                archive
                    .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                    .ok_or("result font archive range")?,
            )
            .map_err(|e| e.to_string())?;
            // Native4b230b selects font4. The original font640 pair for font4 is
            // the same pair used by the reconstructed menu's font4 presentation.
            let pages = set
                .textures
                .get(8..10)
                .ok_or("result font4 pages missing")?
                .iter()
                .map(Surface::from_cached_texture)
                .collect();
            let tab = fs::read(installer.content_join("Standard/fonts/coppgoth23p.tab"))
                .map_err(|e| e.to_string())?;
            openmt2001::font::Font::parse(&tab)?;
            // Native4b26ef selects font3 for the row heading;4b270a selects
            // font4 for each of its five possible names.
            let credit_heading_pages = set
                .textures
                .get(6..8)
                .ok_or("result font3 pages missing")?
                .iter()
                .map(Surface::from_cached_texture)
                .collect();
            let credit_heading_tab =
                fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
                    .map_err(|e| e.to_string())?;
            openmt2001::font::Font::parse(&credit_heading_tab)?;
            (pages, tab, credit_heading_pages, credit_heading_tab)
        };
        let loaded;
        let packed = match shared {
            Some(text) => &text.fonts().language,
            None => {
                loaded = openmt2001::packed_language::PackedLanguage::load(
                    &language.content_join("tycoon"),
                )?;
                &loaded
            }
        };
        let strings = packed.rows().into_iter().map(<[u8]>::to_vec).collect();
        Ok(Self {
            pages,
            tab,
            credit_heading_pages,
            credit_heading_tab,
            strings,
        })
    }

    /// Produces a 640x480 overlay to draw after the world and actor meshes.
    /// The original title is absent until a result-script title setter supplies it.
    /// Caller supplies the current 50 Hz result-controller alpha.
    pub fn prepare(
        &self,
        renderer: &Renderer,
        result: &ResultPresentation,
        alpha: u8,
    ) -> Result<Option<PreparedScene>, String> {
        let Some(surfaces) = self.surfaces(result, alpha)? else {
            return Ok(None);
        };
        self.prepare_surfaces(renderer, &surfaces).map(Some)
    }

    /// Original4b26ec draws the current credit record at Y220 heading and
    /// Y240,260,280,300,320 names, with the controller's shared alpha.
    pub fn prepare_credit(
        &self,
        renderer: &Renderer,
        result: &ResultPresentation,
        row: usize,
        alpha: u8,
    ) -> Result<Option<PreparedScene>, String> {
        let Some(surfaces) = self.credit_surfaces(result, row, alpha)? else {
            return Ok(None);
        };
        self.prepare_surfaces(renderer, &surfaces).map(Some)
    }

    /// Settings and campaign completion use the same original credit layout.
    pub fn prepare_credit_rows(
        &self,
        renderer: &Renderer,
        rows: &[openmt2001::session::result::CreditRow],
        row: usize,
        alpha: u8,
    ) -> Result<Option<PreparedScene>, String> {
        self.credit_row_surfaces(rows, row, alpha)?
            .map(|surfaces| self.prepare_surfaces(renderer, &surfaces))
            .transpose()
    }

    fn prepare_surfaces(
        &self,
        renderer: &Renderer,
        surfaces: &[Surface],
    ) -> Result<PreparedScene, String> {
        let draws = surfaces.iter().map(Surface::draw).collect::<Vec<_>>();
        renderer.prepare(
            &draws,
            [
                2. / 640.,
                0.,
                0.,
                0.,
                0.,
                -2. / 480.,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
                -1.,
                1.,
                0.,
                1.,
            ],
            None,
        )
    }

    fn surfaces(
        &self,
        result: &ResultPresentation,
        alpha: u8,
    ) -> Result<Option<Vec<Surface>>, String> {
        if !result.has_title() || alpha == 0 {
            return Ok(None);
        }
        let literal;
        let glyphs = if let Some(text) = &result.cut_scene_string {
            literal = self.literal_glyphs(text)?;
            &literal
        } else {
            self.strings
                .get(result.text_id().ok_or("result title absent")? as usize)
                .ok_or("result text language ID")?
        };
        let mut pages = self.pages.clone();
        centered_line(&mut pages, &self.tab, glyphs, 340., alpha)?;
        Ok(Some(pages))
    }

    /// 4e7690 maps C-string bytes through the active language's row0 alphabet.
    /// Newline expands to the original two control glyphs; other controls end it.
    fn literal_glyphs(&self, text: &[u8]) -> Result<Vec<u8>, String> {
        let alphabet = self
            .strings
            .first()
            .ok_or("result title alphabet missing")?;
        ui::literal_text(&self.tab, alphabet, text)
    }

    fn credit_surfaces(
        &self,
        result: &ResultPresentation,
        row: usize,
        alpha: u8,
    ) -> Result<Option<Vec<Surface>>, String> {
        self.credit_row_surfaces(&result.credit_lines, row, alpha)
    }

    fn credit_row_surfaces(
        &self,
        rows: &[openmt2001::session::result::CreditRow],
        row: usize,
        alpha: u8,
    ) -> Result<Option<Vec<Surface>>, String> {
        if alpha == 0 {
            return Ok(None);
        }
        let record = rows.get(row).ok_or("result credit row index")?;
        let mut heading = self.credit_heading_pages.clone();
        if let Some(id) = record.heading_id {
            let glyphs = self
                .strings
                .get(id as usize)
                .ok_or("result credit heading ID")?;
            centered_line(&mut heading, &self.credit_heading_tab, glyphs, 220., alpha)?;
        }
        let mut names = self.pages.clone();
        for (index, glyphs) in record.names.iter().enumerate() {
            if index >= 5 {
                return Err("original credit row has more than five names".into());
            }
            centered_line(
                &mut names,
                &self.tab,
                glyphs,
                240. + index as f32 * 20.,
                alpha,
            )?;
        }
        heading.extend(names);
        Ok(Some(heading))
    }
}

fn centered_line(
    pages: &mut [Surface],
    tab: &[u8],
    glyphs: &[u8],
    y: f32,
    alpha: u8,
) -> Result<(), String> {
    let width = ui::text_width(tab, glyphs, 1.)?;
    // Native4b21a4/4b2230/4b2342 halves signed width with SAR before
    // subtracting from320; Font::layout applies the D3D8 half-pixel offset.
    let left = (320 - width / 2) as f32;
    ui::text(
        pages,
        tab,
        glyphs,
        [left, y, 640., 480.],
        false,
        (u32::from(alpha) << 24) | 0x00ff_ffff,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::outcome_notice::Sequence;

    #[test]
    fn overwide_result_titles_keep_the_native_center_and_render_without_error() {
        let tab = ui::synthetic_text_font(5, 8);
        for length in [160, 161, 255, 256, 4096] {
            let glyphs = vec![b'A' - 32; length];
            let mut pages = [Surface::solid(), Surface::solid()];
            centered_line(&mut pages, &tab, &glyphs, 340., 255).unwrap();
            let vertices = &pages[0].vertices;
            assert!(!vertices.is_empty() && vertices.len() <= length * 6);
            assert_eq!(vertices.len() % 6, 0);
            assert_eq!(vertices[0][0], (320 - length as i32 * 4 / 2) as f32 - 0.5);
            assert!(vertices.iter().all(|vertex| vertex[0] <= 639.5));
        }
    }

    #[test]
    fn literal_result_text_all_bytes_and_lengths_draw_without_font_errors() {
        use crate::ui::peer_text_test as peer;
        let mut assets = Assets {
            pages: vec![Surface::solid(); 2],
            tab: ui::synthetic_text_font(5, 8),
            credit_heading_pages: vec![],
            credit_heading_tab: vec![],
            strings: vec![peer::alphabet()],
        };
        for map in [peer::alphabet(), (0..95).collect()] {
            assets.strings[0] = map;
            for name in peer::cases() {
                let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
                result.cut_scene_string = Some(name);
                assets.surfaces(&result, 255).unwrap();
            }
        }
    }

    #[test]
    fn literal_title_reaches_font4_centered_draw_model_through_the_language_alphabet() {
        let mut alphabet = (0..224).collect::<Vec<u8>>();
        alphabet[usize::from(b'A' - 32)] = 7;
        let assets = Assets {
            pages: vec![Surface::solid(); 2],
            tab: ui::synthetic_text_font(11, 14),
            credit_heading_pages: vec![Surface::solid(); 2],
            credit_heading_tab: ui::synthetic_text_font(3, 6),
            strings: vec![alphabet],
        };
        assert_eq!(
            assets.literal_glyphs(b"A\nB\x01ignored").unwrap(),
            [7, 60, 78, 34]
        );
        let mut result = ResultPresentation::new(Sequence::Win, (0, 1));
        result
            .apply(
                &openmt2001::level_script::Command::ResultCutSceneString,
                &[openmt2001::lua4::Value::Bytes(b"AAA".to_vec())],
            )
            .unwrap();
        let surfaces = assets.surfaces(&result, 128).unwrap().unwrap();
        let mut expected = assets.pages.clone();
        centered_line(&mut expected, &assets.tab, &[7; 3], 340., 128).unwrap();
        for (actual, expected) in surfaces.iter().zip(expected) {
            assert_eq!(actual.vertices, expected.vertices);
            assert_eq!(actual.alpha, expected.alpha);
        }
        assert!(surfaces.iter().any(|s| !s.vertices.is_empty()));
        assert!(assets.surfaces(&result, 0).unwrap().is_none());
    }

    #[test]
    fn settings_credits_layout_centres_small_role_and_five_large_names_with_shared_fade() {
        let assets = Assets {
            pages: vec![Surface::solid(); 2],
            tab: ui::synthetic_text_font(11, 14),
            credit_heading_pages: vec![Surface::solid(); 2],
            credit_heading_tab: ui::synthetic_text_font(3, 6),
            strings: vec![vec![33; 3]],
        };
        let rows = vec![openmt2001::session::result::CreditRow {
            heading_id: Some(0),
            names: (1..=5).map(|n| vec![33; n]).collect(),
        }];
        let surfaces = assets.credit_row_surfaces(&rows, 0, 128).unwrap().unwrap();
        let rect = |pages: &[Surface], top: f32| {
            let vertices = pages
                .iter()
                .flat_map(|p| &p.vertices)
                .filter(|v| v[1] >= top - 0.5 && v[1] < top + 15.)
                .collect::<Vec<_>>();
            let left = vertices.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
            let right = vertices
                .iter()
                .map(|v| v[0])
                .fold(f32::NEG_INFINITY, f32::max);
            (left, right)
        };
        let (left, right) = rect(&surfaces[..2], 220.);
        assert_eq!((left, right), (316.5, 323.5));
        for row in 0..5 {
            let (left, right) = rect(&surfaces[2..], 240. + row as f32 * 20.);
            assert_eq!(left + right, 640.);
            assert_eq!(right - left, (row + 1) as f32 * 10. + 1.);
        }
        assert!(surfaces.iter().flat_map(|s| &s.alpha).all(|&a| a == 128));
        assert!(assets.credit_row_surfaces(&rows, 0, 0).unwrap().is_none());
        assert!(assets.credit_row_surfaces(&rows, 1, 128).is_err());
    }

    #[test]
    #[ignore = "requires original v1.4 font atlas, language and optional GPU"]
    fn original_result_titles_layout_and_capture() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let exe_path = openmt2001::fixtures::path("EXE");
        let language = exe_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let assets = Assets::load(&index, &archive, installer, &language).unwrap();
        for (sequence, identifier) in [
            (Sequence::Win, 1),
            (Sequence::Lose, 2),
            (Sequence::Complete, 3),
        ] {
            let mut result = ResultPresentation::new(sequence, (0, 1));
            result.cut_scene_identifier = Some(identifier);
            let surfaces = assets.surfaces(&result, 128).unwrap().unwrap();
            let vertices = surfaces
                .iter()
                .flat_map(|page| &page.vertices)
                .collect::<Vec<_>>();
            assert!(!vertices.is_empty());
            let left = vertices.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
            let right = vertices
                .iter()
                .map(|v| v[0])
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(
                (left + right - 639.).abs() <= 2.,
                "result title {identifier} was not centered"
            );
            assert!(vertices.iter().all(|v| v[1] > 320. && v[1] < 390.));
            assert!(surfaces.iter().flat_map(|s| &s.alpha).all(|&a| a == 128));
            #[cfg(feature = "capture")]
            if let Ok(folder) = std::env::var("OPENMT2001_RESULT_TEXT_CAPTURE") {
                let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
                if cfg!(windows) {
                    descriptor.backends = wgpu::Backends::DX12;
                }
                let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
                let prepared = assets.prepare(&renderer, &result, 254).unwrap().unwrap();
                crate::capture_test::capture_standalone(
                    &renderer,
                    &prepared,
                    &format!("{folder}/result-title-{identifier}.png"),
                );
            }
        }
    }

    #[test]
    #[ignore = "requires original v1.4 credits, fonts, language and optional GPU"]
    fn original_complete_credit_rows_layout_and_capture() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let exe_path = openmt2001::fixtures::path("EXE");
        let language = exe_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let assets = Assets::load(&index, &archive, installer, &language).unwrap();
        let mut result = ResultPresentation::new(Sequence::Complete, (0, 1));
        let mut state = 0x1234_5678;
        result.credit_lines =
            openmt2001::session::result::credit_lines(&image, &mut state).unwrap();
        result.credit_rows = result.credit_lines.len();
        assert_eq!(result.credit_rows, 32);
        for row in [0, 1, 14, 24, 31] {
            let surfaces = assets.credit_surfaces(&result, row, 128).unwrap().unwrap();
            let vertices = surfaces
                .iter()
                .flat_map(|page| &page.vertices)
                .collect::<Vec<_>>();
            assert!(!vertices.is_empty(), "credit row {row}");
            assert!(
                vertices
                    .iter()
                    .all(|v| v[0] > 0. && v[0] < 640. && v[1] > 210. && v[1] < 350.)
            );
            assert!(surfaces.iter().flat_map(|s| &s.alpha).all(|&a| a == 128));
            #[cfg(feature = "capture")]
            if let Ok(folder) = std::env::var("OPENMT2001_RESULT_CREDIT_CAPTURE") {
                let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
                if cfg!(windows) {
                    descriptor.backends = wgpu::Backends::DX12;
                }
                let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
                let prepared = assets
                    .prepare_credit(&renderer, &result, row, 254)
                    .unwrap()
                    .unwrap();
                crate::capture_test::capture_standalone(
                    &renderer,
                    &prepared,
                    &format!("{folder}/complete-credit-{row:02}.png"),
                );
            }
        }
    }
}

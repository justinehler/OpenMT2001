//! Navigator, strategic and ordinary-panel tooltips:43e0a0/43e3c0, font0.
use crate::ui::Surface;
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    font::{Font, Layout},
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::Path};
#[path = "tooltip/world.rs"]
pub mod world;
/// The language rows of each finite caption family, in the order the loaded
/// labels are indexed.
const ICON_IDS: [u32; 8] = [1146, 1147, 1148, 12, 29, 50, 52, 1141];
const CITY_IDS: [u32; 4] = [1150, 1151, 1152, 1153];
const COMPASS_IDS: [u32; 2] = [1142, 1143];
const SPEED_IDS: [u32; 2] = [1144, 1145];
const PANEL_IDS: [u32; 20] = {
    use openmt2001::gameplay_values::panels::{
        BUSINESS_INFORMATION_CAPTION_IDS as INFO, BUSINESS_MODE_CAPTION_IDS as MODE,
    };
    [
        1, 2, 1157, 1158, 1159, 1160, 1161, 1806, 1807, 1808, 1809, 1813, MODE[0], MODE[1],
        MODE[2], MODE[3], MODE[4], MODE[5], INFO[0], INFO[1],
    ]
};
const HUD_IDS: [u32; 2] = [1489, 1681];
pub struct Tooltip {
    pages: Vec<Surface>,
    tab: Vec<u8>,
    names: Vec<Vec<u8>>,
    icon_labels: [Vec<u8>; 8],
    city_labels: [Vec<u8>; 4],
    compass_labels: [Vec<u8>; 2],
    speed_labels: [Vec<u8>; 2],
    panel_labels: [Vec<u8>; PANEL_IDS.len()],
    hud_labels: [Vec<u8>; 2],
}
impl Tooltip {
    pub fn apply_board(&mut self, board: &openmt2001::packed_language::PackedLanguage) {
        self.names = board.rows().into_iter().map(<[u8]>::to_vec).collect();
    }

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
        let (pages, tab) = if let Some(shared) = shared {
            (shared.surfaces(0)?, shared.table(0)?.to_vec())
        } else {
            let entry = index
                .find("gamedata2/font640/textures.gtd")
                .ok_or("tooltip font texture missing")?;
            let textures = TextureSet::parse(
                archive
                    .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                    .ok_or("tooltip texture range")?,
            )
            .map_err(|e| e.to_string())?;
            let pages = textures
                .textures
                .get(..2)
                .ok_or("tooltip font pages missing")?
                .iter()
                .map(Surface::from_cached_texture)
                .collect();
            let tab = fs::read(installer.content_join("Standard/fonts/cust640p.tab"))
                .map_err(|e| e.to_string())?;
            Font::parse(&tab)?;
            (pages, tab)
        };
        let names = board_strings(installer)?;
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
        let labels = packed.rows();
        //40d8f2's four five-word descriptors store these text IDs in child+34.
        let icon_labels = ICON_IDS
            .map(|id| {
                labels
                    .get(id as usize)
                    .map(|s| s.to_vec())
                    .ok_or("panel icon tooltip missing".to_owned())
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "panel icon tooltip count")?;
        //410dbd copies 533788's four descriptor IDs to the green children.
        let city_labels = CITY_IDS
            .map(|id| {
                labels
                    .get(id as usize)
                    .map(|s| s.to_vec())
                    .ok_or("city tab tooltip missing".to_owned())
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "city tab tooltip count")?;
        let compass_labels = COMPASS_IDS
            .map(|id| {
                labels
                    .get(id as usize)
                    .map(|s| s.to_vec())
                    .ok_or("compass focus caption missing".to_owned())
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "compass focus caption count")?;
        let speed_labels = SPEED_IDS
            .map(|id| {
                labels
                    .get(id as usize)
                    .map(|s| s.to_vec())
                    .ok_or("speed tooltip missing".to_owned())
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "speed tooltip count")?;
        // 41fae0: open/close; 4028ce reads the five IDs at 533254+8*i.
        let panel_labels = panel_labels(packed)?;
        let hud_labels = HUD_IDS
            .map(|id| packed.row(id).map(<[u8]>::to_vec))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "HUD tooltip count")?;
        Ok(Self {
            pages,
            tab,
            names,
            icon_labels,
            city_labels,
            compass_labels,
            speed_labels,
            panel_labels,
            hud_labels,
        })
    }
    fn focus_identifier(&self, text_id: u32) -> Result<&[u8], String> {
        if let Some(index) = PANEL_IDS.iter().position(|&id| id == text_id) {
            return Ok(&self.panel_labels[index]);
        }
        let name = match text_id {
            1150..=1153 => &self.city_labels[(text_id - 1150) as usize],
            1489 => &self.hud_labels[0],
            1681 => &self.hud_labels[1],
            1142 => &self.compass_labels[0],
            1143 => &self.compass_labels[1],
            1144 => &self.speed_labels[0],
            1145 => &self.speed_labels[1],
            1146 => &self.icon_labels[0],
            1147 => &self.icon_labels[1],
            1148 => &self.icon_labels[2],
            12 => &self.icon_labels[3],
            29 => &self.icon_labels[4],
            50 => &self.icon_labels[5],
            52 => &self.icon_labels[6],
            1141 => &self.icon_labels[7],
            id => self
                .names
                .get(id.checked_sub(2242).ok_or("tooltip text ID")? as usize + 1)
                .ok_or("tooltip category text range")?,
        };
        Ok(name)
    }
    /// Real 43e0a0 font/extent consumer for the finite identifier captions.
    pub fn measure_focus_identifier(&self, text_id: u32) -> Result<i32, String> {
        let name = self.focus_identifier(text_id)?;
        let width = measure_with_gap(&self.tab, name, -1)?;
        if width >= 150 {
            return Err("tooltip requires unsupported multi-line layout".into());
        }
        Ok(width)
    }
    pub fn prepare(
        &self,
        renderer: &Renderer,
        text_id: u32,
        point: [i32; 2],
    ) -> Result<PreparedScene, String> {
        let name = self.focus_identifier(text_id)?;
        let width = self.measure_focus_identifier(text_id)?;
        self.prepare_rows(renderer, &[name], [width as f32, 10.], point)
    }
    /// 43e0a0's inline/business path uses the same 150-wide NoticeVisual and
    /// 43e3c0 painter as identifier captions, including native word wrapping.
    pub fn prepare_glyphs(
        &self,
        renderer: &Renderer,
        fonts: &crate::ui_text::case_zero_text::Fonts,
        glyphs: &[u8],
        point: [i32; 2],
    ) -> Result<PreparedScene, String> {
        let (rows, size) = world::layout(fonts, glyphs)?;
        let rows = rows.iter().map(Vec::as_slice).collect::<Vec<_>>();
        self.prepare_rows(renderer, &rows, size, point)
    }
    /// A caption whose text is empty still draws its 20x4 backing (43e3c0 pads
    /// the measured extent of no rows): 415220 shows an unlinked building so.
    pub fn prepare_empty(
        &self,
        renderer: &Renderer,
        point: [i32; 2],
    ) -> Result<PreparedScene, String> {
        self.prepare_rows(renderer, &[], [0., 0.], point)
    }
    fn prepare_rows(
        &self,
        renderer: &Renderer,
        rows: &[&[u8]],
        size: [f32; 2],
        point: [i32; 2],
    ) -> Result<PreparedScene, String> {
        //43e040 sets line gap2;4406a0 measures font0 W height8, giving10.
        //4e6d85 initializes font baseline0; glyph gap−1 is independent.
        let b = rectangle(point, size);
        let mut background = Surface::solid();
        background.rect(b, [0x9f000000; 4]);
        let mut pages = self.pages.clone();
        let font = Font::parse(&self.tab)?;
        for (row, name) in rows.iter().enumerate() {
            for q in font.layout(
                name,
                Layout {
                    origin: [
                        (b[0] + 10.).trunc() + 2.,
                        (b[1] + 2.).trunc() + row as f32 * 10.,
                    ],
                    depth: 0.5,
                    scale: 1.,
                    gap: -1,
                    baseline: 0,
                },
            )? {
                pages[q.page].quad(q.positions.map(|p| [p[0], p[1]]), q.uv, [0xffffffff; 4]);
            }
        }
        let mut draws = vec![background.draw()];
        draws.extend(pages.iter().map(Surface::draw));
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
}

/// 4281e0's Card child uses the clock panel's supplied bounds in 640-space.
/// Caption admission is independent of whether the card can be opened.
pub fn hud_card_at([l, t, r, b]: [f32; 4], point: [i32; 2]) -> bool {
    let [x, y] = point.map(|v| v as f32 * 0.5);
    x >= l && x <= r && y >= t && y <= b
}

/// 4024b0's ordinary block tabs, in the same 1280-space pointer domain
/// as their existing click/hover handler. Hidden tabs never acquire focus.
pub fn block_tab_at(buttons: &[[f32; 4]], count: usize, point: [i32; 2]) -> Option<(usize, u32)> {
    let [x, y] = point.map(|v| v as f32 * 0.5);
    let index = buttons
        .iter()
        .take(count.min(5))
        .position(|&[l, t, r, b]| x >= l && x <= r && y >= t && y <= b)?;
    Some((index, 1157 + index as u32))
}

fn panel_labels(
    language: &openmt2001::packed_language::PackedLanguage,
) -> Result<[Vec<u8>; PANEL_IDS.len()], String> {
    PANEL_IDS
        .map(|id| language.row(id).map(<[u8]>::to_vec))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| "main panel tooltip count".into())
}

///43e310 clears the hovered widget timer; 43e3b0 increments each interface
/// frame; 43e3c0 paints only when the timer exceeds 25.
#[derive(Default)]
pub struct IconDwell {
    target: Option<(u32, u32)>,
    ticks: u32,
    clock: Option<u64>,
}
impl IconDwell {
    pub fn advance(&mut self, target: Option<u32>) -> Option<u32> {
        self.advance_widget(target.map(|id| (id, id)))
    }
    /// Keep distinct widgets distinct even when they share one caption row.
    pub fn advance_widget(&mut self, target: Option<(u32, u32)>) -> Option<u32> {
        self.clock = None;
        if self.target != target {
            self.target = target;
            self.ticks = 0;
        }
        let (_, id) = target?;
        self.ticks = self.ticks.saturating_add(1);
        (self.ticks > 25).then_some(id)
    }
    /// Saved-city HUDs publish interface samples even between rendered frames.
    /// Repeated renders of one sample must not consume the 26-update dwell.
    pub fn advance_widget_at(&mut self, target: Option<(u32, u32)>, tick: u64) -> Option<u32> {
        if self.target != target || self.clock.is_none() {
            self.target = target;
            self.ticks = 0;
            self.clock = Some(tick);
        }
        let previous = self.clock.replace(tick).unwrap();
        self.ticks = self
            .ticks
            .saturating_add(tick.wrapping_sub(previous) as u32);
        let (_, id) = target?;
        (self.ticks > 25).then_some(id)
    }
}
/// Controlled gap0 oracle contract; production uses explicit gap−1.
#[cfg(test)]
pub(crate) fn measure(tab: &[u8], name: &[u8]) -> Result<i32, String> {
    measure_with_gap(tab, name, 0)
}
pub(crate) fn measure_with_gap(tab: &[u8], name: &[u8], gap: i32) -> Result<i32, String> {
    Font::parse(tab)?;
    name.iter().try_fold(0i32, |sum, &c| {
        let at = 4 + usize::from(c) * 44 + 32;
        let advance = i32::from_le_bytes(
            tab.get(at..at + 4)
                .ok_or("tooltip glyph metric")?
                .try_into()
                .unwrap(),
        );
        advance
            .checked_add(gap)
            .and_then(|advance| sum.checked_add(advance))
            .ok_or("tooltip width overflow".into())
    })
}
/// 43e3dc/43e41a read the normalized mouse position, not the hovered widget's
/// rectangle. Inspection stores it in 1280x960 space; the painter uses 640x480.
/// 43e0a0 gives a UI child ownership before its dwell expires. A retained
/// Navigator primary cannot cover the child's caption or appear during its wait.
pub fn ordinary_hover_caption(
    primary: Option<(u32, [i32; 2])>,
    child_hovered: bool,
    child_caption: Option<(u32, [i32; 2])>,
) -> Option<(u32, [i32; 2])> {
    if child_hovered {
        child_caption
    } else {
        primary
    }
}

pub fn pointer_anchor(point: [i32; 2]) -> [i32; 2] {
    point.map(|value| value / 2)
}

fn rectangle(point: [i32; 2], size: [f32; 2]) -> [f32; 4] {
    let width = (f64::from(size[0]) + 20.) as f32;
    let height = f64::from(size[1]) + 4.;
    let mut top = (f64::from(point[1]) + 33.) as f32;
    let mut left = (f64::from(point[0])
        - f64::from(point[0]) * f64::from(1f32 / 640.) * f64::from(width))
        as f32;
    left = left.max(0.);
    if f64::from(left) + f64::from(width) >= 640. {
        left = (640. - f64::from(width)) as f32;
    }
    top = top.max(0.);
    if f64::from(top) + height >= 480. {
        top = (480. - height) as f32;
    }
    [
        left,
        top,
        (f64::from(left) + f64::from(width)) as f32,
        (f64::from(top) + height) as f32,
    ]
}
///4922e0 installs supplied USA board strings at2242, skipping source row0.
pub(crate) fn board_strings(installer: &Path) -> Result<Vec<Vec<u8>>, String> {
    //4922e0 installs USA board strings at2242, skipping the source character map.
    //The current native inspection host uses the supplied USA board.
    let path = installer.content_join("Standard/fonts/board/usa");
    let packed =
        openmt2001::packed_language::PackedLanguage::load_board(&path.content_join("tycoon"))?;
    Ok(packed.rows().into_iter().map(<[u8]>::to_vec).collect())
}

/// Original4922e0 replaces base-language placeholders with the selected board's
/// currency and property labels. The current frontend selects supplied USA.
pub fn localized_strings(installer: &Path, base: &[&[u8]]) -> Result<Vec<Vec<u8>>, String> {
    let mut strings: Vec<_> = base.iter().map(|s| s.to_vec()).collect();
    let path = installer.content_join("Standard/fonts/board/usa/tycoon");
    let board = openmt2001::packed_language::PackedLanguage::load_board(&path)?;
    crate::board_selection::overlay(&mut strings, &board)?;
    Ok(strings)
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_empty_caption_backing_is_twenty_by_four_below_the_pointer() {
        // 43e3c0 pads the measured extent of no rows by 20 and 4, 33 below.
        let b = super::rectangle([320, 200], [0., 0.]);
        assert_eq!([b[2] - b[0], b[3] - b[1], b[1]], [20., 4., 233.]);
        assert_eq!(b[0], 310.);
    }
    #[test]
    fn comparison_caption_replaces_retained_navigator_after_its_own_dwell() {
        let primary = Some((401, [520, 360]));
        let pointer = [15, 315];
        let mut dwell = super::IconDwell::default();
        for _ in 0..25 {
            let caption = dwell
                .advance_widget(Some((91, 701)))
                .map(|id| (id, pointer));
            assert_eq!(super::ordinary_hover_caption(primary, true, caption), None);
        }
        let caption = dwell
            .advance_widget(Some((91, 701)))
            .map(|id| (id, pointer));
        assert_eq!(
            super::ordinary_hover_caption(primary, true, caption),
            Some((701, pointer))
        );
        assert_eq!(super::ordinary_hover_caption(primary, false, None), primary);
    }

    #[test]
    fn hud_captions_resolve_and_wait_for_interface_updates() {
        let assets = super::Tooltip {
            pages: vec![],
            tab: vec![],
            names: vec![],
            icon_labels: Default::default(),
            city_labels: Default::default(),
            compass_labels: [b"first view".to_vec(), b"second view".to_vec()],
            speed_labels: Default::default(),
            panel_labels: Default::default(),
            hud_labels: [b"first widget".to_vec(), b"second widget".to_vec()],
        };
        let mut dwell = super::IconDwell::default();
        for (id, text) in super::HUD_IDS.into_iter().chain(super::COMPASS_IDS).zip([
            "first widget",
            "second widget",
            "first view",
            "second view",
        ]) {
            assert_eq!(assets.focus_identifier(id).unwrap(), text.as_bytes());
            let target = Some((id, id));
            assert_eq!(dwell.advance_widget_at(target, 100), None);
            for _ in 0..50 {
                assert_eq!(dwell.advance_widget_at(target, 100), None);
            }
            assert_eq!(dwell.advance_widget_at(target, 125), None);
            assert_eq!(dwell.advance_widget_at(target, 126), Some(id));
            assert_eq!(dwell.advance_widget_at(None, 127), None);
        }
        let bounds = [300., 40., 340., 70.];
        for point in [[600, 80], [680, 140], [650, 110]] {
            assert!(super::hud_card_at(bounds, point));
        }
        for point in [[599, 100], [681, 100], [650, 79], [650, 141]] {
            assert!(!super::hud_card_at(bounds, point));
        }
    }

    #[test]
    fn city_side_icon_tooltips_use_the_same_normalized_pointer_anchor() {
        // 1024x768: one side icon at y=8..46, the next at y=124..162.
        // Their pointer positions in Inspection's doubled UI coordinate space.
        let close = super::pointer_anchor([40, 34]);
        let second = super::pointer_anchor([40, 178]);
        assert_eq!(close, [20, 17]);
        assert_eq!(second, [20, 89]);
        // 43e3dc places each box 33 logical pixels below the mouse, with
        // 43e41a's width-dependent horizontal adjustment and 20x4 padding.
        let close_box = super::rectangle(close, [40., 10.]);
        let second_box = super::rectangle(second, [90., 10.]);
        assert_eq!([close_box[1], close_box[3]], [50., 64.]);
        assert_eq!([second_box[1], second_box[3]], [122., 136.]);
        assert!((close_box[0] - 18.125).abs() < 0.0001);
        assert!((second_box[0] - 16.5625).abs() < 0.0001);
        // At 1024x768 the tops are y=80 and y=195.2, rather than y=337.6
        // from feeding the second icon's unconverted y=178 to the painter.
        assert_eq!(close_box[1] * 1.6, 80.);
        assert_eq!(second_box[1] * 1.6, 195.2);
    }

    #[test]
    fn city_panel_identifiers_resolve_their_localized_rows() {
        let expected = super::PANEL_IDS.map(|id| (id, format!("authored {id}").into_bytes()));
        let mut rows = vec![vec![]; super::PANEL_IDS.into_iter().max().unwrap() as usize + 1];
        for (id, text) in &expected {
            rows[*id as usize] = text.clone();
        }
        let language = openmt2001::packed_language::PackedLanguage::test_rows(rows);
        let assets = super::Tooltip {
            pages: vec![],
            tab: vec![],
            names: vec![],
            icon_labels: Default::default(),
            city_labels: Default::default(),
            compass_labels: Default::default(),
            speed_labels: Default::default(),
            panel_labels: super::panel_labels(&language).unwrap(),
            hud_labels: Default::default(),
        };
        for (id, text) in expected {
            assert_eq!(assets.focus_identifier(id).unwrap(), text);
            let mut dwell = super::IconDwell::default();
            for _ in 0..25 {
                assert_eq!(dwell.advance(Some(id)), None);
            }
            assert_eq!(dwell.advance(Some(id)), Some(id));
        }
    }

    #[test]
    fn city_block_tab_hit_route_honors_hidden_tabs_and_original_dwell() {
        let buttons = [
            [30., 5., 50., 25.],
            [51., 5., 71., 25.],
            [72., 5., 92., 25.],
            [93., 5., 113., 25.],
            [114., 5., 134., 25.],
        ];
        let mut dwell = super::IconDwell::default();
        for (index, bounds) in buttons.iter().enumerate() {
            let [l, t, r, b] = *bounds;
            let point = [(l + r) as i32, (t + b) as i32];
            let target = super::block_tab_at(&buttons, 5, point);
            // The tabs follow the open and close captions.
            let id = super::PANEL_IDS[index + 2];
            assert_eq!(target, Some((index, id)));
            for _ in 0..25 {
                assert_eq!(dwell.advance(target.map(|(_, id)| id)), None);
            }
            assert_eq!(dwell.advance(target.map(|(_, id)| id)), Some(id));
            assert_eq!(super::block_tab_at(&buttons, index, point), None);
        }
        assert_eq!(super::block_tab_at(&buttons, 5, [300, 300]), None);
    }

    #[test]
    fn city_close_buttons_restart_dwell_even_with_the_same_caption() {
        let mut timer = super::IconDwell::default();
        for key in [0x10000, 0x10001] {
            for _ in 0..25 {
                assert_eq!(timer.advance_widget(Some((key, 700))), None);
            }
            assert_eq!(timer.advance_widget(Some((key, 700))), Some(700));
        }
    }

    #[test]
    fn strategic_icon_dwell_needs_26_frames_and_resets_on_exit() {
        let mut timer = super::IconDwell::default();
        for _ in 0..25 {
            assert_eq!(timer.advance(Some(700)), None);
        }
        assert_eq!(timer.advance(Some(700)), Some(700));
        assert_eq!(timer.advance(Some(701)), None);
        assert_eq!(timer.advance(None), None);
        for _ in 0..25 {
            assert_eq!(timer.advance(Some(700)), None);
        }
        assert_eq!(timer.advance(Some(700)), Some(700));
    }

    #[test]
    #[ignore = "supplied original panel descriptors/language/fonts and GPU"]
    fn original_ordinary_toolbar_tooltip_ids_render_with_existing_families() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let exe_path = openmt2001::fixtures::path("EXE");
        let exe = std::fs::read(&exe_path).unwrap();
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let titles = image.at(0x533238, 12).unwrap();
        let ids: [u32; 3] = std::array::from_fn(|n| {
            u32::from_le_bytes(titles[n * 4..n * 4 + 4].try_into().unwrap())
        });
        let installer = openmt2001::fixtures::path("INSTALLER");
        let language = exe_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
        let assets = super::Tooltip::load(&index, &archive, &installer, &language).unwrap();
        let named = super::PANEL_IDS
            .into_iter()
            .chain(super::HUD_IDS)
            .chain(super::COMPASS_IDS)
            .chain(super::SPEED_IDS)
            .chain(super::ICON_IDS[..4].iter().copied())
            .chain(super::CITY_IDS)
            // The first installed board row.
            .chain([2242]);
        for id in ids.into_iter().chain(named) {
            let panel = assets.prepare(&renderer, id, [40, 100]).unwrap();
            #[cfg(feature = "capture")]
            if ids.contains(&id)
                && let Ok(out) = std::env::var("OPENMT2001_TOOLBAR_CAPTURE")
            {
                let path = std::path::PathBuf::from(out).join(format!("toolbar-tooltip-{id}.png"));
                crate::capture_test::capture_standalone(&renderer, &panel, path.to_str().unwrap());
            }
        }
    }

    #[test]
    #[ignore = "original v1.4 PE and localized language inputs"]
    fn strategic_icon_descriptors_and_localized_lines() {
        let path = openmt2001::fixtures::path("EXE");
        let exe = std::fs::read(&path).unwrap();
        let pe = openmt2001::pe::PeImage::parse(&exe).unwrap();
        // The loaded captions are the ones the supplied descriptors name: the
        // toolbar titles, the strategic icons and the city tabs.
        let word = |address| u32::from_le_bytes(pe.at(address, 4).unwrap().try_into().unwrap());
        for (n, &id) in super::ICON_IDS[4..7].iter().enumerate() {
            assert!(word(0x533238 + n as u32 * 4) == id, "title {n}");
        }
        for (row, &id) in super::ICON_IDS[..4].iter().enumerate() {
            let supplied = word(0x533738 + row as u32 * 20 + 12);
            assert!(supplied == id, "strategic icon {row}");
        }
        for (row, &id) in super::CITY_IDS.iter().enumerate() {
            let supplied = word(0x533788 + row as u32 * 8 + 4);
            assert!(supplied == id, "city tab {row}");
        }
        let installer = openmt2001::fixtures::path("INSTALLER");
        let language = installer.join("US/language/usa");
        let off = std::fs::read(language.join("tycoon.off")).unwrap();
        let bin = std::fs::read(language.join("tycoon.bin")).unwrap();
        let tab = std::fs::read(installer.join("Standard/fonts/cust640p.tab")).unwrap();
        let mut at = 0;
        for (id, length) in off.chunks_exact(2).enumerate() {
            let end = at + u16::from_le_bytes(length.try_into().unwrap()) as usize;
            if super::ICON_IDS[..4].contains(&(id as u32)) || super::CITY_IDS.contains(&(id as u32))
            {
                assert!(
                    super::measure_with_gap(&tab, &bin[at..end], -1).unwrap() < 150,
                    "tooltip id {id} exceeds original one-line width"
                );
            }
            at = end;
        }
    }

    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "original archive and GPU"]
    fn capture_strategic_icon_tooltip() {
        let directory = std::fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let installer = openmt2001::fixtures::path("INSTALLER");
        let language = installer.join("US/language/usa");
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
        let asset = super::Tooltip::load(&index, &archive, &installer, &language).unwrap();
        let label = asset
            .prepare(&renderer, super::ICON_IDS[0], [40, 100])
            .unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &label,
            "frontend/strategic-tooltip-locator.png",
        );
    }

    #[test]
    #[ignore = "original production43e3c0/4406a0 tooltip glyph oracle /037f"]
    fn matches_native_production_tooltip_layout() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_TOOLTIP_LAYOUT")).unwrap();
        assert_eq!(&bytes[..8], b"MTTIPL01");
        fn word(bytes: &[u8], at: &mut usize) -> u32 {
            let value = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        }
        let mut at = 8;
        assert_eq!(word(&bytes, &mut at), 0x037f);
        let length = word(&bytes, &mut at) as usize;
        let tab = &bytes[at..at + length];
        at += length;
        assert_eq!(word(&bytes, &mut at), 117);
        let font = openmt2001::font::Font::parse(tab).unwrap();
        for _ in 0..117 {
            let id = word(&bytes, &mut at);
            let length = word(&bytes, &mut at) as usize;
            let name = &bytes[at..at + length];
            at += length;
            let point = std::array::from_fn(|_| word(&bytes, &mut at) as i32);
            let width = f32::from_bits(word(&bytes, &mut at));
            assert_eq!(
                super::measure_with_gap(tab, name, -1).unwrap() as f32,
                width,
                "name{id}"
            );
            let b = super::rectangle(point, [width, 10.]);
            assert_eq!(word(&bytes, &mut at), 12);
            for value in [
                [b[0], b[1], 0.5],
                [b[0], b[3], 0.5],
                [b[2], b[3], 0.5],
                [b[2], b[1], 0.5],
            ]
            .into_iter()
            .flatten()
            {
                assert_eq!(word(&bytes, &mut at), value.to_bits(), "rectangle{id}");
            }
            let mut pages: [(Vec<f32>, Vec<f32>); 2] = Default::default();
            for glyph in font
                .layout(
                    name,
                    openmt2001::font::Layout {
                        origin: [(b[0] + 10.).trunc() + 2., (b[1] + 2.).trunc()],
                        depth: 0.5,
                        scale: 1.,
                        gap: -1,
                        baseline: 0,
                    },
                )
                .unwrap()
            {
                pages[glyph.page]
                    .0
                    .extend(glyph.positions.into_iter().flatten());
                pages[glyph.page].1.extend(glyph.uv.into_iter().flatten());
            }
            assert_eq!(word(&bytes, &mut at), 2);
            for (vertices, uv) in pages {
                for values in [vertices, uv] {
                    assert_eq!(word(&bytes, &mut at) as usize, values.len());
                    for value in values {
                        assert_eq!(
                            word(&bytes, &mut at),
                            value.to_bits(),
                            "glyph{id} at{point:?}"
                        );
                    }
                }
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original tooltip oracle"]
    fn matches_native_tooltip() {
        let b = std::fs::read(openmt2001::fixtures::path("NATIVE_TOOLTIP")).unwrap();
        assert_eq!(&b[..8], b"MTTIP001");
        let w = |a| u32::from_le_bytes(b[a..a + 4].try_into().unwrap());
        let f = |a| f32::from_bits(w(a));
        let mut at = 12;
        for _ in 0..w(8) {
            let bounds =
                super::rectangle([w(at) as i32, w(at + 4) as i32], [f(at + 8), f(at + 12)]);
            at += 16;
            let [l, t, r, bot] = bounds;
            let actual = [[l, t, 0.5], [l, bot, 0.5], [r, bot, 0.5], [r, t, 0.5]]
                .into_iter()
                .flatten()
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>();
            assert_eq!(actual, b[at..at + 48]);
            at += 48;
        }
        let n = w(at) as usize;
        at += 4;
        let tab = &b[at..at + n];
        at += n;
        let count = w(at);
        at += 4;
        for _ in 0..count {
            let id = w(at);
            let n = w(at + 4) as usize;
            let lines = w(at + 8);
            let width = w(at + 12);
            at += 16;
            let text = &b[at..at + n];
            at += n;
            assert_eq!(lines, 1, "text{id}");
            assert_eq!(w(at), 0);
            assert_eq!(w(at + 4), n as u32 + 1);
            assert_eq!(super::measure(tab, text).unwrap() as u32, width);
            assert!(width < 150);
            at += 8;
        }
        assert_eq!(at, b.len());
    }
}

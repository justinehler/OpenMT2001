//! Original network-session panel (0x4a5190); direct-IP is submitted with Return.
use crate::{
    singleplayer::CampaignDescription,
    ui::{self, Surface},
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
    ui_mesh::Region,
};
use std::{fs, path::Path};

const PANEL: &str = "gamedata2\\brand_new_panels\\network_sessionlist_v3.tm";
/// 0x42e4b1 selects text palette 0x536288 entry 9 for the session list.
const EMPTY_LIST_COLOR: u32 = 0xff6ed1e1;
/// The original map warning uses text palette index 2 (0x536290). The
/// selection handler compares checksums and sets it on the Session
/// Information Map value with 0x440b10; the session row stays white.
fn session_color(map_missing: bool) -> u32 {
    if map_missing { 0xffff0000 } else { 0xffffffff }
}
#[derive(Clone, Copy)]
pub(super) enum Text {
    Title,
    Sessions,
    Information,
    Map,
    Players,
    Scenario,
    Difficulty,
    Description,
    Host,
    Join,
    Back,
    Searching,
    HostHint,
    Easy,
    Medium,
    Hard,
}
impl Text {
    pub(super) fn id(self) -> usize {
        // 4a5190 captions/buttons; 4a4fb0 empty list; shared setup difficulty labels.
        match self {
            Self::Title => 0x693,
            Self::Sessions => 0x69d,
            Self::Information => 0x695,
            Self::Map => 0x8bc,
            Self::Players => 0x6a1,
            Self::Scenario => 0x759,
            Self::Difficulty => 0x757,
            Self::Description => 0x75b,
            Self::Host => 0x6a5,
            Self::Join => 0x6a4,
            Self::Back => 0x59f,
            Self::Searching => 0x6a2,
            Self::HostHint => 0x6a3,
            Self::Easy => 1654,
            Self::Medium => 1655,
            Self::Hard => 1658,
        }
    }
    pub(super) fn get(self, strings: &[Vec<u8>]) -> &[u8] {
        strings
            .get(self.id())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}
struct Font {
    pages: Vec<Surface>,
    tab: Vec<u8>,
}
pub(super) struct BrowserPanel {
    base: Vec<Surface>,
    regions: Vec<Region>,
    fonts: Vec<Font>,
    generic: Vec<Surface>,
    /// Optional transport extension; the supplied browser has no address widget.
    pub(super) direct_open: bool,
}
pub(super) struct Presentation<'a> {
    pub ui_tick: u32,
    pub strings: &'a [Vec<u8>],
    pub controls: &'a [(usize, [f32; 4], Vec<u8>, bool)],
    pub direct_label: &'a [u8],
    pub address: &'a [u8],
    pub editing: bool,
    pub probing: bool,
    pub rows: &'a [Vec<u8>],
    pub selected: Option<usize>,
    pub scroll: &'a Scroll,
    pub scroll_press: Option<ScrollAction>,
    pub map_missing: bool,
    pub info: &'a [Vec<u8>; 5],
    pub pointer: Option<[f32; 2]>,
    pub pressed: bool,
    pub panel_alpha: u8,
}
/// Offsets shared by painting, row hit testing and scrollbar input.
#[derive(Default)]
pub(super) struct Scroll {
    pub first: usize,
    pub description_first: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScrollAction {
    pub description: bool,
    pub part: usize,
}
impl Scroll {
    fn value(&mut self, description: bool) -> &mut usize {
        if description {
            &mut self.description_first
        } else {
            &mut self.first
        }
    }
}
impl BrowserPanel {
    pub(super) fn new(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let entry = index
                .find(name)
                .ok_or_else(|| format!("missing session browser asset {name}"))?;
            archive
                .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                .ok_or("session browser asset range".into())
        };
        let mesh = CachedMesh::parse(payload(PANEL)?)?;
        let regions = openmt2001::ui_mesh::regions(&mesh, 0)?;
        let parts = [
            "BLUE_TRIM",
            "BORDER01",
            "BORDER02",
            "BACKING",
            "BORDER03",
            "BORDER04",
            "BORDER05",
        ]
        .into_iter()
        .map(|name| {
            regions
                .iter()
                .find(|region| region.name == format!("NETWORK_{name}"))
                .map(|region| region.part)
                .ok_or_else(|| format!("missing browser art {name}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
        let (base, _) = ui::panel_base(index, archive, PANEL, &parts)?;
        let textures = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let fonts = [
            (1, "tahoma12bldnoantip.tab"),
            (3, "tahoma10bldnoantip.tab"),
            (4, "coppgoth23p.tab"),
        ]
        .into_iter()
        .map(|(id, name)| {
            Ok(Font {
                pages: textures
                    .textures
                    .get(id * 2..id * 2 + 2)
                    .ok_or("missing browser font pages")?
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
                tab: fs::read(installer.content_join("Standard/fonts").content_join(name))
                    .map_err(|e| e.to_string())?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
        let generic = TextureSet::parse(payload("gamedata2\\GenericTextures640\\textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let panel = Self {
            base,
            regions,
            fonts,
            generic,
            direct_open: false,
        };
        for name in [
            "TITLE_AREA",
            "SESSION_TITLE_AREA",
            "SESSION_SESSION_LIST",
            "SCENARIO_BACKING",
            "SCENARIO_TITLE_AREA",
            "CANCEL_BUTTON",
            "JOIN_BUTTON",
            "HOST_BUTTON",
        ] {
            panel.bounds(name)?;
        }
        for row in [1, 2, 3, 4, 7] {
            panel.bounds(&format!("SCEN_LABEL{row}"))?;
            panel.bounds(&format!("SCEN_INFO{row}"))?;
        }
        Ok(panel)
    }
    fn bounds(&self, name: &str) -> Result<[f32; 4], String> {
        self.regions
            .iter()
            .find(|region| region.name == format!("NETWORK_{name}"))
            .map(|region| region.bounds)
            .ok_or_else(|| format!("missing browser region {name}"))
    }
    pub(super) fn control_bounds(&self, id: usize) -> [f32; 4] {
        // Validated when loading the original panel.
        let name = match id {
            0 => "HOST_BUTTON",
            4 => "JOIN_BUTTON",
            5 => "CANCEL_BUTTON",
            _ => "SESSION_SESSION_LIST",
        };
        let mut bounds = self.bounds(name).unwrap_or_default();
        if id == 1 {
            // Only the expanded transport extension reserves this input row.
            bounds[0] += 3.;
            bounds[1] = bounds[3] - 25.;
            bounds[2] -= 19.;
            bounds[3] -= 3.;
        } else if id == 3 {
            bounds[3] = bounds[1] + 20.;
            bounds[2] -= 16.;
        }
        bounds
    }
    fn panel_bounds(&self, description: bool) -> Result<[f32; 4], String> {
        let mut bounds = self.bounds(if description {
            "SCEN_INFO7"
        } else {
            "SESSION_SESSION_LIST"
        })?;
        if !description && self.direct_open {
            bounds[3] = self.control_bounds(1)[1];
        }
        Ok(bounds)
    }
    pub(super) fn slider(&self, description: bool) -> Result<[f32; 4], String> {
        let b = self.panel_bounds(description)?;
        Ok([b[2] - 16., b[1], b[2], b[3]])
    }
    pub(super) fn list_contains(&self, p: [f32; 2]) -> bool {
        self.panel_bounds(false).is_ok_and(|mut b| {
            b[2] -= 16.;
            super::inside(b, p)
        })
    }
    pub(super) fn list_layout(&self) -> Result<openmt2001::frontend_list::Layout, String> {
        let mut b = self.panel_bounds(false)?;
        b[2] -= 16.;
        openmt2001::frontend_list::Layout::from_font(b, &self.fonts[1].tab)
    }
    /// A transport action follows real sessions, never masquerading as a probe.
    /// Empty-list explanations retain their native spacer rows and wrapping.
    pub(super) fn direct_row(&self, rows: usize, strings: &[Vec<u8>]) -> Result<usize, String> {
        if rows != 0 {
            return Ok(rows);
        }
        let bounds = self.panel_bounds(false)?;
        let lines = |text: Text| -> Result<usize, String> {
            Ok(
                CampaignDescription::new(&self.fonts[1].tab, text.get(strings), bounds)?
                    .rows()
                    .count(),
            )
        };
        Ok(lines(Text::Searching)?
            .max(3 + lines(Text::HostHint)?)
            .max(4))
    }
    pub(super) fn list_count(&self, rows: usize, strings: &[Vec<u8>]) -> usize {
        self.direct_row(rows, strings).map_or(rows, |row| row + 1)
    }
    fn address_tail<'a>(&self, text: &'a [u8]) -> Result<&'a [u8], String> {
        let b = self.control_bounds(1);
        let caret = ui::text_width(&self.fonts[1].tab, &[b'I' - 32], 1.)?;
        let available = (b[2] - b[0]) as i32 - caret - 4;
        let mut tail = text;
        while !tail.is_empty() && ui::text_width(&self.fonts[1].tab, tail, 1.)? > available {
            tail = &tail[1..];
        }
        Ok(tail)
    }
    pub(super) fn description(&self, text: &[u8]) -> Result<CampaignDescription, String> {
        CampaignDescription::new(
            &self.fonts[1].tab,
            &ui::supported_text(&self.fonts[1].tab, text)?,
            self.panel_bounds(true)?,
        )
    }
    pub(super) fn limit(
        &self,
        description: bool,
        rows: usize,
        text: &[u8],
    ) -> Result<usize, String> {
        if description {
            Ok(self.description(text)?.limit())
        } else {
            Ok(rows.saturating_sub(self.list_layout()?.visible_rows()))
        }
    }
    pub(super) fn scroll_hit(&self, point: [f32; 2]) -> Result<Option<ScrollAction>, String> {
        for description in [false, true] {
            let b = self.slider(description)?;
            for (part, bounds) in ui::slider_arrows(b, true)
                .into_iter()
                .chain([ui::slider_track(b, true)])
                .enumerate()
            {
                if super::inside(bounds, point) {
                    return Ok(Some(ScrollAction { description, part }));
                }
            }
        }
        Ok(None)
    }
    pub(super) fn activate_scroll(
        &self,
        scroll: &mut Scroll,
        action: ScrollAction,
        point: [f32; 2],
        rows: usize,
        text: &[u8],
    ) -> Result<(), String> {
        let max = self.limit(action.description, rows, text)?;
        let value = scroll.value(action.description);
        *value = match action.part {
            0 => value.saturating_sub(1).min(max),
            1 => value.saturating_add(1).min(max),
            2 => ui::slider_selection(
                ui::slider_track(self.slider(action.description)?, true),
                point[1],
                max as i32,
                true,
            ) as usize,
            _ => (*value).min(max),
        };
        Ok(())
    }
    pub(super) fn wheel(
        &self,
        scroll: &mut Scroll,
        point: [f32; 2],
        delta: i32,
        rows: usize,
        text: &[u8],
    ) -> Result<(), String> {
        for description in [false, true] {
            if super::inside(self.panel_bounds(description)?, point) {
                let max = self.limit(description, rows, text)?;
                let value = scroll.value(description);
                *value = (*value as i64 + i64::from(delta)).clamp(0, max as i64) as usize;
            }
        }
        Ok(())
    }
    fn surfaces(&self, view: Presentation<'_>) -> Result<Vec<Surface>, String> {
        let mut shapes = Surface::solid();
        let mut pages = self
            .fonts
            .iter()
            .map(|font| font.pages.clone())
            .collect::<Vec<_>>();
        shapes.rect(
            self.bounds("TITLE_AREA")?,
            [0xff00ff00, 0xff00ff00, 0x8000ff00, 0x8000ff00],
        );
        for name in ["SCENARIO_BACKING", "SESSION_SESSION_LIST", "SCEN_INFO7"] {
            shapes.rect(self.bounds(name)?, [0xbb000a28; 4]);
        }
        for name in ["SESSION_TITLE_AREA", "SCENARIO_TITLE_AREA"] {
            shapes.rect(
                self.bounds(name)?,
                [0xff909090, 0xff909090, 0x7f909090, 0x7f909090],
            );
        }
        for row in [1, 2, 3, 4, 7] {
            shapes.rect(self.bounds(&format!("SCEN_LABEL{row}"))?, [0xff01762f; 4]);
            if row != 7 {
                shapes.rect(self.bounds(&format!("SCEN_INFO{row}"))?, [0xff1b254b; 4]);
            }
        }
        for (name, text, font) in [
            ("TITLE_AREA", Text::Title, 2),
            ("SESSION_TITLE_AREA", Text::Sessions, 0),
            ("SCENARIO_TITLE_AREA", Text::Information, 0),
        ] {
            ui::text_widget_style9(
                &mut pages[font],
                &self.fonts[font].tab,
                text.get(view.strings),
                self.bounds(name)?,
                0xffffffff,
            )?;
        }
        for (row, text) in [
            (1, Text::Map),
            (2, Text::Players),
            (3, Text::Scenario),
            (4, Text::Difficulty),
            (7, Text::Description),
        ] {
            ui::text_widget_style9(
                &mut pages[0],
                &self.fonts[0].tab,
                text.get(view.strings),
                self.bounds(&format!("SCEN_LABEL{row}"))?,
                ui::FIELD_CAPTION_COLOR,
            )?;
        }
        self.paint_values(&mut pages[1], view.info, view.map_missing)?;
        self.description(&view.info[4])?.paint(
            &mut pages[1],
            &self.fonts[1].tab,
            view.scroll.description_first,
        )?;
        let layout = self.list_layout()?;
        let direct_row = self.direct_row(view.rows.len(), view.strings)?;
        let list_count = direct_row + 1;
        for (i, row) in view
            .rows
            .iter()
            .enumerate()
            .skip(view.scroll.first)
            .take(layout.visible_rows())
        {
            ui::list_highlight(
                &mut shapes,
                layout,
                i - view.scroll.first,
                view.selected == Some(i),
                view.pointer
                    .and_then(|p| layout.hit(p, view.scroll.first, list_count))
                    == Some(i),
                view.ui_tick,
            );
            ui::list_text(
                &mut pages[1],
                &self.fonts[1].tab,
                &ui::supported_text(&self.fonts[1].tab, row)?,
                layout,
                i - view.scroll.first,
            )?;
        }
        if view.rows.is_empty() {
            let bounds = self.panel_bounds(false)?;
            // 0x4a4fb0 inserts 1698, two spacer rows, then 1699 whenever
            // no sessions remain, independently of enumeration/probe activity.
            for (first, text) in [(0, Text::Searching), (3, Text::HostHint)] {
                for (row, text) in
                    CampaignDescription::new(&self.fonts[1].tab, text.get(view.strings), bounds)?
                        .rows()
                        .enumerate()
                        .filter_map(|(row, text)| {
                            (first + row)
                                .checked_sub(view.scroll.first)
                                .map(|row| (row, text))
                        })
                        .take_while(|(row, _)| *row < layout.visible_rows())
                {
                    let mut bounds = layout.text_bounds(row);
                    bounds[0] = layout.text_origin(row)[0];
                    ui::text(
                        &mut pages[1],
                        &self.fonts[1].tab,
                        text,
                        bounds,
                        false,
                        EMPTY_LIST_COLOR,
                    )?;
                }
            }
        }
        let mut images = Vec::new();
        for description in [false, true] {
            let maximum = self.limit(description, list_count, &view.info[4])?;
            let first = if description {
                view.scroll.description_first
            } else {
                view.scroll.first
            };
            ui::Slider {
                bounds: self.slider(description)?,
                vertical: true,
                value: first as f32,
                range: [0., maximum as f32],
                pointer: view.pointer,
                pressed: if view.pressed
                    && view
                        .scroll_press
                        .is_some_and(|a| a.description == description)
                {
                    view.pointer
                } else {
                    None
                },
            }
            .paint(&mut shapes, &mut images, &self.generic);
        }
        if let Some(row) = direct_row.checked_sub(view.scroll.first)
            && row < layout.visible_rows()
        {
            ui::list_highlight(
                &mut shapes,
                layout,
                row,
                self.direct_open,
                !view.probing
                    && view
                        .pointer
                        .and_then(|p| layout.hit(p, view.scroll.first, list_count))
                        == Some(direct_row),
                view.ui_tick,
            );
            ui::list_text(
                &mut pages[1],
                &self.fonts[1].tab,
                &ui::supported_text(&self.fonts[1].tab, view.direct_label)?,
                layout,
                row,
            )?;
        }
        if self.direct_open {
            let entry = self.control_bounds(1);
            shapes.rect(entry, [0xff909090; 4]);
            shapes.rect(
                [entry[0] + 1., entry[1] + 1., entry[2] - 1., entry[3] - 1.],
                [0xff1b254b; 4],
            );
            ui::text_entry(
                &mut pages[1],
                &mut shapes,
                &self.fonts[1].tab,
                self.address_tail(view.address)?,
                entry,
                false,
                view.editing && !view.probing,
                view.ui_tick,
            )?;
        }
        for (id, bounds, text, enabled) in view.controls {
            let hovered = view.pointer.is_some_and(|p| super::inside(*bounds, p));
            let color = match id {
                0 => [166, 133, 0],
                4 => [80, 148, 34],
                _ => [175, 6, 6],
            };
            ui::button(
                &mut shapes,
                *bounds,
                color,
                hovered,
                hovered && view.pressed,
                !*enabled,
            )?;
            ui::button_label(&mut pages[0], &self.fonts[0].tab, text, *bounds, !*enabled)?;
        }
        let mut surfaces = self.base.clone();
        // Like Host setup, fade only bound panel art. The custom paint and
        // children keep their own alpha (notably 0xbb on the blue backings).
        crate::modal_frame::set_alpha(&mut surfaces, view.panel_alpha);
        surfaces.push(shapes);
        surfaces.extend(images);
        surfaces.extend(pages.into_iter().flatten());
        Ok(surfaces)
    }
    pub(super) fn draw(
        &self,
        renderer: &Renderer,
        view: Presentation<'_>,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.surfaces(view)?;
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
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
    fn paint_values(
        &self,
        pages: &mut [Surface],
        info: &[Vec<u8>; 5],
        map_missing: bool,
    ) -> Result<(), String> {
        for (i, text) in info[..4].iter().enumerate() {
            ui::text_widget_style4(
                pages,
                &self.fonts[1].tab,
                &ui::supported_text(&self.fonts[1].tab, text)?,
                self.bounds(&format!("SCEN_INFO{}", i + 1))?,
                // The selection handler colours only the Map value (row 0).
                if i == 0 {
                    session_color(map_missing)
                } else {
                    0xffffffff
                },
            )?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn input_fixture() -> Self {
        let mut panel = tests::panel();
        for (name, bounds) in [
            ("HOST_BUTTON", [20., 400., 100., 430.]),
            ("JOIN_BUTTON", [120., 400., 200., 430.]),
            ("CANCEL_BUTTON", [220., 400., 300., 430.]),
        ] {
            panel.regions.push(Region {
                name: format!("NETWORK_{name}"),
                part: 0,
                bounds,
            });
        }
        panel
    }
    #[cfg(test)]
    pub(super) fn inert() -> Self {
        Self {
            base: vec![],
            regions: vec![],
            fonts: vec![],
            generic: vec![],
            direct_open: false,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn peer_text_bytes_and_protocol_boundaries_do_not_fail_browser_rows_or_information() {
        use crate::ui::peer_text_test as peer;
        let panel = drawable_panel();
        let strings = vec![vec![]; 2300];
        for map in [peer::alphabet(), (0..95).collect()] {
            for text in peer::cases() {
                for field in [0, 1] {
                    let _ = peer::received_snapshot(&text, field);
                }
                let encoded = openmt2001::prompt_format::map_text_lossy(&text, &map);
                panel
                    .surfaces(Presentation {
                        ui_tick: 0,
                        strings: &strings,
                        controls: &[],
                        direct_label: &[],
                        address: &[],
                        editing: false,
                        probing: false,
                        rows: std::slice::from_ref(&encoded),
                        selected: Some(0),
                        scroll: &Scroll::default(),
                        scroll_press: None,
                        map_missing: false,
                        info: &std::array::from_fn(|_| encoded.clone()),
                        pointer: None,
                        pressed: false,
                        panel_alpha: 255,
                    })
                    .unwrap();
            }
        }
    }

    fn drawable_panel() -> BrowserPanel {
        let mut panel = panel();
        let mut regions = vec![
            ("TITLE_AREA".to_owned(), [20., 10., 490., 40.]),
            ("SESSION_TITLE_AREA".to_owned(), [20., 30., 240., 50.]),
            ("SCENARIO_BACKING".to_owned(), [270., 30., 490., 300.]),
            ("SCENARIO_TITLE_AREA".to_owned(), [270., 30., 490., 50.]),
        ];
        for (i, row) in [1, 2, 3, 4, 7].into_iter().enumerate() {
            let top = 50. + i as f32 * 40.;
            regions.push((format!("SCEN_LABEL{row}"), [270., top, 490., top + 20.]));
            if row != 7 {
                regions.push((
                    format!("SCEN_INFO{row}"),
                    [270., top + 20., 490., top + 40.],
                ));
            }
        }
        panel
            .regions
            .extend(regions.into_iter().map(|(name, bounds)| Region {
                name: format!("NETWORK_{name}"),
                part: 0,
                bounds,
            }));
        panel.fonts = (0..3)
            .map(|_| Font {
                pages: vec![Surface::solid(); 2],
                tab: ui::synthetic_text_font(5, 10),
            })
            .collect();
        let mut art = Surface::solid();
        art.rect([10., 10., 500., 400.], [0xffffffff; 4]);
        panel.base.push(art);
        panel.generic = vec![Surface::solid(); 109];
        panel
    }
    fn paint(
        panel: &BrowserPanel,
        strings: &[Vec<u8>],
        rows: &[Vec<u8>],
        probing: bool,
        panel_alpha: u8,
    ) -> Vec<Surface> {
        panel
            .surfaces(Presentation {
                ui_tick: 0,
                strings,
                controls: &[],
                direct_label: &[],
                address: &[],
                editing: false,
                probing,
                rows,
                selected: None,
                scroll: &Scroll::default(),
                scroll_press: None,
                map_missing: false,
                info: &Default::default(),
                pointer: None,
                pressed: false,
                panel_alpha,
            })
            .unwrap()
    }
    #[test]
    fn browser_backings_keep_translucent_fill_when_panel_art_fades() {
        let panel = drawable_panel();
        for alpha in [255, 125] {
            let surfaces = paint(&panel, &vec![vec![]; 2240], &[], false, alpha);
            assert_eq!(surfaces[0].alpha, [alpha; 6], "only panel art fades");
            let shapes = &surfaces[1];
            // The three native backing rectangles follow the title quad.
            for (i, name) in ["SCENARIO_BACKING", "SESSION_SESSION_LIST", "SCEN_INFO7"]
                .into_iter()
                .enumerate()
            {
                let at = (i + 1) * 6;
                let bounds = panel.bounds(name).unwrap();
                assert_eq!(&shapes.vertices[at][..2], &bounds[..2]);
                assert_eq!(&shapes.vertices[at + 2][..2], &bounds[2..]);
                assert_eq!(&shapes.alpha[at..at + 6], &[0xbb; 6]);
                for vertex in &shapes.vertices[at..at + 6] {
                    assert_eq!(&vertex[3..6], &[0., 10. / 255., 40. / 255.]);
                }
            }
        }
    }
    #[test]
    fn browser_information_captions_draw_original_mint() {
        let panel = drawable_panel();
        let mut strings = vec![vec![]; 2240];
        for text in [
            Text::Map,
            Text::Players,
            Text::Scenario,
            Text::Difficulty,
            Text::Description,
        ] {
            strings[text.id()] = vec![33];
        }
        let surfaces = paint(&panel, &strings, &[], false, 255);
        let captions = &surfaces[6];
        assert_eq!(captions.vertices.len(), 5 * 6);
        for vertex in &captions.vertices {
            assert_eq!(&vertex[3..6], &[58. / 255., 253. / 255., 135. / 255.]);
        }
        assert_eq!(captions.alpha, [255; 30]);
    }
    #[test]
    fn browser_empty_list_always_draws_both_cyan_messages_with_spacer_rows() {
        let panel = drawable_panel();
        let mut strings = vec![vec![]; 2240];
        strings[1698] = vec![33, 34];
        strings[1699] = vec![35, 36, 37];
        for probing in [false, true] {
            let surfaces = paint(&panel, &strings, &[], probing, 255);
            let text = &surfaces[8];
            assert_eq!(text.vertices.len(), 5 * 6);
            let layout = panel.list_layout().unwrap();
            assert_eq!(
                text.vertices[12][1] - text.vertices[0][1],
                3. * layout.pitch
            );
            assert_eq!(text.vertices[12][0], text.vertices[0][0]);
            for vertex in &text.vertices {
                assert_eq!(&vertex[3..6], &[110. / 255., 209. / 255., 225. / 255.]);
            }
            assert_eq!(text.alpha, [255; 30]);
            let surfaces = paint(&panel, &strings, &[vec![38]], probing, 255);
            let text = &surfaces[8];
            assert_eq!(text.vertices.len(), 6, "a session replaces both messages");
            assert!(text.vertices.iter().all(|vertex| vertex[3..6] == [1.; 3]));
        }
    }
    pub(super) fn panel() -> BrowserPanel {
        let mut panel = BrowserPanel::inert();
        panel.regions = [
            ("SESSION_SESSION_LIST", [20., 50., 240., 200.]),
            ("SCEN_INFO7", [270., 100., 490., 160.]),
        ]
        .into_iter()
        .map(|(name, bounds)| Region {
            name: format!("NETWORK_{name}"),
            part: 0,
            bounds,
        })
        .collect();
        panel.fonts = (0..2)
            .map(|_| Font {
                pages: vec![],
                tab: ui::synthetic_text_font(5, 10),
            })
            .collect();
        panel
    }
    #[test]
    fn session_information_values_are_centred_within_each_row() {
        let mut panel = panel();
        for row in 1..=4 {
            panel.regions.push(Region {
                name: format!("NETWORK_SCEN_INFO{row}"),
                part: 0,
                bounds: [270., 50. + row as f32 * 20., 490., 70. + row as f32 * 20.],
            });
        }
        let info = [vec![1; 9], vec![2; 3], vec![3; 15], vec![4; 4], vec![5; 30]];
        let mut pages = vec![Surface::solid(); 2];
        panel.paint_values(&mut pages, &info, false).unwrap();
        let mut at = 0;
        for (i, text) in info[..4].iter().enumerate() {
            let b = panel.bounds(&format!("SCEN_INFO{}", i + 1)).unwrap();
            let width = ui::text_width(&panel.fonts[1].tab, text, 1.).unwrap() as f32;
            let expected = b[0] + ((b[2] - b[0] - width) * 0.5 + 0.5).trunc();
            // Font quads use the original half-pixel raster offset.
            assert_eq!(
                pages[0].vertices[at][0] + 0.5,
                expected,
                "value row {}",
                i + 1
            );
            at += text.len() * 6;
        }
        assert_eq!(pages[0].vertices.len(), at, "description paints separately");
    }
    #[test]
    fn direct_ip_collapsed_list_uses_full_native_bounds() {
        let panel = panel();
        let layout = panel.list_layout().unwrap();
        assert_eq!(layout.visible_rows(), 12);
        assert!(panel.list_contains([30., 190.]));
        assert_eq!(layout.hit([30., 190.], 0, 12), Some(11));
    }
    #[test]
    fn direct_ip_extension_paints_only_when_open_and_shares_list_slider_geometry() {
        let mut panel = drawable_panel();
        let strings = vec![vec![]; 2300];
        let entry = panel.control_bounds(1);
        let has_entry = |surfaces: &[Surface]| {
            surfaces[1]
                .vertices
                .as_chunks::<6>()
                .0
                .iter()
                .any(|quad| quad[0][..2] == entry[..2] && quad[2][..2] == entry[2..])
        };
        assert!(!has_entry(&paint(&panel, &strings, &[], false, 255)));
        let full_slider = panel.slider(false).unwrap();
        panel.direct_open = true;
        assert!(has_entry(&paint(&panel, &strings, &[], false, 255)));
        assert_eq!(panel.slider(false).unwrap()[3], entry[1]);
        assert!(panel.slider(false).unwrap()[3] < full_slider[3]);
        assert!(!panel.list_contains([entry[0] + 2., entry[1] + 2.]));
        assert_eq!(
            panel
                .scroll_hit([full_slider[0] + 2., full_slider[3] - 2.])
                .unwrap(),
            None
        );
        panel.direct_open = false;
        assert_eq!(panel.slider(false).unwrap(), full_slider);
    }
    #[test]
    fn direct_ip_action_label_paints_in_its_list_hit_row() {
        let panel = drawable_panel();
        let strings = vec![vec![]; 2300];
        let surfaces = panel
            .surfaces(Presentation {
                ui_tick: 0,
                strings: &strings,
                controls: &[],
                direct_label: &[41, 42, 43],
                address: &[44; 60],
                editing: false,
                probing: false,
                rows: &[],
                selected: None,
                scroll: &Scroll::default(),
                scroll_press: None,
                map_missing: false,
                info: &Default::default(),
                pointer: None,
                pressed: false,
                panel_alpha: 255,
            })
            .unwrap();
        let text = &surfaces[8];
        assert_eq!(text.vertices.len(), 18, "hidden address never paints");
        let layout = panel.list_layout().unwrap();
        let row = panel.direct_row(0, &strings).unwrap();
        assert_eq!(
            layout.hit(
                [text.vertices[0][0] + 1., text.vertices[0][1] + 1.],
                0,
                row + 1
            ),
            Some(row)
        );
    }
    #[test]
    fn direct_ip_action_follows_wrapped_empty_explanations_and_long_address_shows_tail() {
        let panel = panel();
        let mut strings = vec![vec![]; 2300];
        strings[Text::HostHint.id()] = (0..55).flat_map(|_| [33, 33, 33, 33, 0]).collect();
        let row = panel.direct_row(0, &strings).unwrap();
        assert!(
            row > 4,
            "long explanations must not overlap the transport action"
        );
        assert_eq!(panel.list_count(0, &strings), row + 1);
        assert_eq!(panel.direct_row(2, &strings).unwrap(), 2);
        let short = [22; 5];
        assert_eq!(panel.address_tail(&short).unwrap(), short);
        let long = [23; 64];
        let tail = panel.address_tail(&long).unwrap();
        assert!(!tail.is_empty() && tail.len() < long.len());
        assert_eq!(tail, &long[long.len() - tail.len()..]);
        let bounds = panel.control_bounds(1);
        assert!(
            ui::text_width(&panel.fonts[1].tab, tail, 1.).unwrap() < (bounds[2] - bounds[0]) as i32
        );
    }
    #[test]
    fn browser_list_arrows_move_first_visible_row_and_hit_the_scrolled_row() {
        let panel = panel();
        let mut scroll = Scroll::default();
        let layout = panel.list_layout().unwrap();
        let count = layout.visible_rows() + 3;
        let arrows = ui::slider_arrows(panel.slider(false).unwrap(), true);
        let point = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
        let down = panel.scroll_hit(point(arrows[1])).unwrap().unwrap();
        panel
            .activate_scroll(&mut scroll, down, point(arrows[1]), count, &[])
            .unwrap();
        assert_eq!(scroll.first, 1);
        assert_eq!(layout.hit([30., 54.], scroll.first, count), Some(1));
        for _ in 0..10 {
            panel
                .activate_scroll(&mut scroll, down, point(arrows[1]), count, &[])
                .unwrap();
        }
        assert_eq!(scroll.first, 3);
        let up = panel.scroll_hit(point(arrows[0])).unwrap().unwrap();
        panel
            .activate_scroll(&mut scroll, up, point(arrows[0]), count, &[])
            .unwrap();
        assert_eq!(scroll.first, 2);
        assert_eq!(layout.hit(point(arrows[0]), scroll.first, count), None);
        panel
            .activate_scroll(&mut scroll, down, point(arrows[1]), 1, &[])
            .unwrap();
        assert_eq!(scroll.first, 0, "fitting content never scrolls");
    }
    #[test]
    fn browser_description_arrows_scroll_wrapped_lines_and_clamp() {
        let panel = panel();
        // The frontend stores glyph indices; glyph 0 separates words.
        // Each 45-glyph word fits alone in the description's text width.
        let text: Vec<u8> = (1..=8)
            .flat_map(|glyph| std::iter::repeat_n(glyph, 45).chain([0]))
            .collect();
        let mut scroll = Scroll::default();
        let b = ui::slider_arrows(panel.slider(true).unwrap(), true)[1];
        let p = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
        let down = panel.scroll_hit(p).unwrap().unwrap();
        panel
            .activate_scroll(&mut scroll, down, p, 0, &text)
            .unwrap();
        assert_eq!(scroll.description_first, 1);
        assert_eq!(
            panel
                .description(&text)
                .unwrap()
                .rows()
                .nth(scroll.description_first),
            Some([2; 45].as_slice())
        );
        panel
            .wheel(&mut scroll, [280., 110.], 100, 0, &text)
            .unwrap();
        assert_eq!(
            scroll.description_first,
            panel.description(&text).unwrap().limit()
        );
        panel
            .activate_scroll(
                &mut scroll,
                ScrollAction {
                    description: true,
                    part: 0,
                },
                p,
                0,
                &text,
            )
            .unwrap();
        assert_eq!(
            scroll.description_first,
            panel.description(&text).unwrap().limit() - 1
        );
        panel
            .activate_scroll(&mut scroll, down, p, 0, &[1, 2])
            .unwrap();
        assert_eq!(scroll.description_first, 0);
    }
    #[test]
    fn multiplayer_missing_map_value_uses_original_warning_red() {
        assert_eq!(session_color(false), 0xffffffff);
        assert_eq!(session_color(true), 0xffff0000);
    }
    macro_rules! language_test {
        ($name:ident, $text:ident, $id:expr) => {
            #[test]
            fn $name() {
                let mut strings = vec![vec![11]; 2240];
                strings[$id] = vec![41, 42, 43];
                assert_eq!(Text::$text.id(), $id);
                assert_eq!(Text::$text.get(&strings), [41, 42, 43]);
            }
        };
    }
    language_test!(network_banner_id, Title, 0x693);
    language_test!(available_sessions_id, Sessions, 0x69d);
    language_test!(session_information_id, Information, 0x695);
    language_test!(map_id, Map, 0x8bc);
    language_test!(number_of_players_id, Players, 0x6a1);
    language_test!(scenario_name_id, Scenario, 0x759);
    language_test!(difficulty_id, Difficulty, 0x757);
    language_test!(scenario_description_id, Description, 0x75b);
    language_test!(host_button_id, Host, 0x6a5);
    language_test!(join_button_id, Join, 0x6a4);
    language_test!(back_button_id, Back, 0x59f);
    language_test!(searching_id, Searching, 0x6a2);
    language_test!(host_hint_id, HostHint, 0x6a3);
    language_test!(easy_id, Easy, 1654);
    language_test!(medium_id, Medium, 1655);
    language_test!(hard_id, Hard, 1658);

    #[test]
    #[ignore = "requires supplied original panel assets"]
    fn original_browser_panel_regions_and_art() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let archive = read("ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&read("ARCHIVE_DIR"), archive.len() as u64).unwrap();
        let panel =
            BrowserPanel::new(&index, &archive, &openmt2001::fixtures::path("INSTALLER")).unwrap();
        assert!(!panel.base.is_empty());
        let sessions = panel.bounds("SESSION_SESSION_LIST").unwrap();
        for id in [1, 3] {
            let b = panel.control_bounds(id);
            assert!(
                b[0] >= sessions[0]
                    && b[1] >= sessions[1]
                    && b[2] <= sessions[2]
                    && b[3] <= sessions[3]
            );
        }
        assert!(panel.control_bounds(3)[3] < panel.control_bounds(1)[1]);
    }
}

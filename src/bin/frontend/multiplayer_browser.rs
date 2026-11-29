//! Original network-session panel (0x4a5190); direct-IP is submitted with Return.
use crate::{
    singleplayer::CampaignDescription,
    ui::{self, Surface},
};
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
    ui_mesh::Region,
};
use std::{fs, path::Path};

const PANEL: &str = "gamedata2\\brand_new_panels\\network_sessionlist_v3.tm";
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
}
pub(super) struct Presentation<'a> {
    pub ui_tick: u32,
    pub strings: &'a [Vec<u8>],
    pub controls: &'a [(usize, [f32; 4], Vec<u8>, bool)],
    pub address: &'a [u8],
    pub editing: bool,
    pub probing: bool,
    pub row: Option<Vec<u8>>,
    pub selected: bool,
    pub map_missing: bool,
    pub info: &'a [Vec<u8>; 5],
    pub pointer: Option<[f32; 2]>,
    pub pressed: bool,
    pub panel_alpha: u8,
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
                tab: fs::read(installer.join("Standard/fonts").join(name))
                    .map_err(|e| e.to_string())?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
        let panel = Self {
            base,
            regions,
            fonts,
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
            // Keep the transport field within the left pane, below the session list.
            bounds[0] += 3.;
            bounds[1] = bounds[3] - 25.;
            bounds[2] -= 3.;
            bounds[3] -= 3.;
        } else if id == 3 {
            bounds[3] = bounds[1] + 20.;
        }
        bounds
    }
    pub(super) fn draw(
        &self,
        renderer: &Renderer,
        view: Presentation<'_>,
    ) -> Result<PreparedScene, String> {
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
                0xffeeeeee,
            )?;
        }
        for (i, text) in view.info[..4].iter().enumerate() {
            ui::text_widget_style3(
                &mut pages[1],
                &self.fonts[1].tab,
                text,
                self.bounds(&format!("SCEN_INFO{}", i + 1))?,
                // The selection handler colours only the Map value (row 0).
                if i == 0 {
                    session_color(view.map_missing)
                } else {
                    0xffffffff
                },
            )?;
        }
        let description = CampaignDescription::new(
            &self.fonts[1].tab,
            &view.info[4],
            self.bounds("SCEN_INFO7")?,
        )?;
        description.paint(&mut pages[1], &self.fonts[1].tab, 0)?;
        if let Some(row) = &view.row {
            if view.selected {
                shapes.rect(self.control_bounds(3), [0xff01762f; 4]);
            }
            ui::text_widget_style3(
                &mut pages[1],
                &self.fonts[1].tab,
                row,
                self.control_bounds(3),
                0xffffffff,
            )?;
        } else {
            let mut bounds = self.bounds("SESSION_SESSION_LIST")?;
            bounds[3] -= 28.;
            let mut text = Vec::new();
            if view.probing {
                text.extend_from_slice(Text::Searching.get(view.strings));
                text.push(28);
            }
            text.extend_from_slice(Text::HostHint.get(view.strings));
            CampaignDescription::new(&self.fonts[1].tab, &text, bounds)?.paint(
                &mut pages[1],
                &self.fonts[1].tab,
                0,
            )?;
        }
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
            view.address,
            self.control_bounds(1),
            false,
            view.editing && !view.probing,
            view.ui_tick,
        )?;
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
        surfaces.push(shapes);
        surfaces.extend(pages.into_iter().flatten());
        crate::modal_frame::set_alpha(&mut surfaces, view.panel_alpha);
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
    #[cfg(test)]
    pub(super) fn inert() -> Self {
        Self {
            base: vec![],
            regions: vec![],
            fonts: vec![],
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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

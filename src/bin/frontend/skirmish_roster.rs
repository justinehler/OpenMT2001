//! Private offline network_chat_V2 component. No routing or city launch.
use crate::{
    skirmish_setup,
    ui::{self, Surface},
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    skirmish::roster::{Kind, Participant, Roster},
    texture::TextureSet,
    ui_mesh::Region,
};
use std::{fs, path::Path};
const PANEL: &str = "gamedata2\\brand_new_panels\\network_chat_V2.tm";

/// ParticipantLobby's 0x4a1c20 caption, distinct from campaign token setup.
/// A template without directives stays unchanged, as in the native formatter.
pub(super) fn difficulty_caption(
    strings: &[Vec<u8>],
    difficulty: u32,
    objective_kind: i32,
    target: f32,
) -> Result<Vec<u8>, String> {
    use openmt2001::prompt_format::{Argument, resource};
    let id = [1654, 1655, 1658]
        .get(difficulty as usize)
        .ok_or("invalid lobby difficulty")?;
    let template = strings.get(*id).ok_or("lobby difficulty label missing")?;
    if !target.is_finite() {
        return Err("invalid lobby objective target".into());
    }
    // The original truncates to i64, then passes its low word to the widget.
    let target = target.trunc() as i64 as i32;
    let money;
    let argument = if matches!(objective_kind, 3 | 5) {
        money = ui::integer_money(
            target,
            strings.get(2243).ok_or("currency symbol missing")?,
            strings.get(2244).ok_or("currency layout missing")?.first() != Some(&b'L'),
        );
        Argument::Glyphs(&money)
    } else {
        Argument::Word(target as u32)
    };
    let output = resource(template, strings, &[argument]);
    if !output.complete {
        return Err("invalid lobby difficulty template".into());
    }
    Ok(output.glyphs)
}

pub enum Outcome {
    None,
    // Payload is asserted by skirmish_route tests.
    Back(#[allow(dead_code)] skirmish_setup::Handoff),
    Start {
        setup: skirmish_setup::Handoff,
        participants: Vec<Participant>,
    },
}
/// Name bytes are original code-page bytes. Encoding them for display belongs
/// to the host's active language/font mapping, never UTF-8 lossy conversion.
pub struct State {
    pub visible: bool,
    pub busy: bool,
    pub roster: Roster,
    setup: skirmish_setup::Handoff,
    profile_name: Vec<u8>,
    pub name_focused: bool,
    pub chat_focused: bool,
    pub chat_input: Vec<u8>,
    chat: openmt2001::network::chat_ring::Ring,
}
impl State {
    pub fn open(setup: skirmish_setup::Handoff, roster: Roster) -> Result<Self, String> {
        if setup.map.is_empty()
            || setup.directory.is_empty()
            || setup.session_name.is_empty()
            || setup.difficulty > 2
            || !setup.objective_target.is_finite()
        {
            return Err("incomplete offline setup handoff".into());
        }
        let p = roster.slots();
        if p[0].kind != Kind::Human || p[1..].iter().any(|p| p.kind != Kind::Empty) {
            return Err(
                "offline roster must enter with one profile human and five empty slots".into(),
            );
        }
        Ok(Self {
            visible: true,
            busy: false,
            profile_name: p[0].name.clone(),
            roster,
            setup,
            name_focused: false,
            chat_focused: true,
            chat_input: Vec::new(),
            chat: openmt2001::network::chat_ring::Ring::construct452040(
                [[0; openmt2001::network::chat_ring::SLOT_BYTES];
                    openmt2001::network::chat_ring::SLOTS],
            ),
        })
    }
    /// Resolve sender identity at draw time, as the shared native message ring does.
    pub fn chat_lines(&self) -> Vec<openmt2001::network::chat::Line> {
        let mut lines = Vec::new();
        let mut index = self.chat.head();
        while index != self.chat.tail() {
            let bytes = &self.chat.slots()[index as usize];
            index = (index + 1) % openmt2001::network::chat_ring::SLOTS as i32;
            let row = u32::from_le_bytes(bytes[260..264].try_into().unwrap()) as usize;
            let Some(player) = self.roster.slots().get(row) else {
                continue;
            };
            let end = bytes[..256].iter().position(|&b| b == 0).unwrap_or(256);
            let mut text = player.name.clone();
            text.extend_from_slice(b": ");
            text.extend_from_slice(&bytes[..end]);
            lines.push(openmt2001::network::chat::Line {
                row,
                token: player.token.map_or(-1, |token| token as i8),
                text,
            });
        }
        lines
    }
    pub fn focus_chat(&mut self) {
        self.chat_focused = self.visible;
        self.name_focused = false;
    }
    pub fn submit_chat(&mut self) -> Result<(), String> {
        if !self.visible || self.busy || !self.chat_focused || self.chat_input.is_empty() {
            return Ok(());
        }
        let mut text = std::mem::take(&mut self.chat_input);
        text.push(0);
        self.chat.append452070(0, &text)
    }
    pub fn enabled(&self, id: usize) -> bool {
        self.visible
            && !self.busy
            && match id {
                0..=11 => self.roster.slots()[id / 2].kind != Kind::Empty,
                12..=17 => id != 12,
                18..=23 => id == 18,
                24 => true,
                25 => self.roster.start_enabled(),
                _ => false,
            }
    }
    pub fn focus_name(&mut self) {
        self.name_focused = self.visible;
        self.chat_focused = false;
    }
    pub fn text(
        &mut self,
        text: &str,
        measure: impl FnMut(&[u8]) -> Result<i32, String>,
    ) -> Result<(), String> {
        if self.visible && self.chat_focused {
            use openmt2001::gameplay_values::panels::{LOBBY_CHAT_MAX_BYTES, LOBBY_CHAT_MAX_WIDTH};
            crate::chat_panel::append_text(
                &mut self.chat_input,
                text,
                LOBBY_CHAT_MAX_BYTES,
                LOBBY_CHAT_MAX_WIDTH,
                measure,
            );
        } else if self.visible && self.name_focused {
            let mut name = self.roster.slots()[0].name.clone();
            // 49f8c0 configures font 3, 31 bytes and an inclusive 80-pixel limit.
            crate::chat_panel::append_text(&mut name, text, 31, 80, measure);
            self.roster.rename(0, &name)?;
        }
        Ok(())
    }
    pub fn backspace(&mut self) -> Result<(), String> {
        if self.visible && self.chat_focused {
            self.chat_input.pop();
        } else if self.visible && self.name_focused {
            let mut name = self.roster.slots()[0].name.clone();
            name.pop();
            self.roster.rename(0, &name)?;
        }
        Ok(())
    }
    pub fn activate(&mut self, id: usize) -> Result<Outcome, String> {
        if !self.enabled(id) {
            return Ok(Outcome::None);
        }
        self.name_focused = false;
        match id {
            0..=11 => {
                self.roster
                    .cycle_token(id / 2, if id.is_multiple_of(2) { -1 } else { 1 })?;
                //49edc0 restores the profile name when the human input is not active.
                if id / 2 == 0 {
                    self.roster.rename(0, &self.profile_name)?;
                }
            }
            12..=17 => self.roster.toggle_ai(id - 12)?,
            18 => self.roster.toggle_ready(),
            24 => {
                self.visible = false;
                return Ok(Outcome::Back(self.setup.clone()));
            }
            25 => {
                //4a214f..4a21b1 refuses incomplete rows without leaving the panel.
                if self.roster.slots().iter().any(|p| {
                    p.kind != Kind::Empty && (p.token.is_none() || p.name.is_empty() || !p.ready)
                }) {
                    return Ok(Outcome::None);
                }
                let participants = self.roster.compact_ready()?;
                self.visible = false;
                return Ok(Outcome::Start {
                    setup: self.setup.clone(),
                    participants,
                });
            }
            _ => (),
        }
        Ok(Outcome::None)
    }
}
struct Font {
    pages: Vec<Surface>,
    tab: Vec<u8>,
}
struct Character {
    color: u32,
    token: usize,
    portrait: usize,
}
/// Session metadata is supplied as already localized glyphs by setup/host:
/// selected level title and formatted difficulty/objective value respectively.
/// Native4a1c20 uses labels1654/1655/1658 and the authored target; the
/// host supplies that formatted string. INFO3 is computed readiness below.
pub struct RosterPanel {
    pub ui_tick: u32,
    base: Vec<Surface>,
    regions: Vec<Region>,
    generic: Vec<Surface>,
    fonts: Vec<Font>,
    strings: Vec<Vec<u8>>,
    characters: Vec<Character>,
    backing: u32,
    highlight: ui::LobbyHighlight,
}
/// Shared original roster art, with route-specific controls and per-row records.
pub struct Presentation<'a> {
    /// Shared local/connected lobby history and the current input text.
    pub chat: Option<(&'a [openmt2001::network::chat::Line], &'a [u8])>,
    /// None for offline Skirmish; network authority determines the ready caption.
    pub network_host: Option<bool>,
    pub visible: bool,
    pub rows: &'a [Participant; 6],
    pub enabled: [bool; 26],
    pub start_enabled: bool,
    pub local_row: usize,
    pub name_focused: bool,
    pub chat_focused: bool,
    pub closed: [bool; 6],
}
fn inside(b: [f32; 4], p: [f32; 2]) -> bool {
    p[0] > b[0] && p[0] < b[2] && p[1] >= b[1] && p[1] <= b[3]
}
impl RosterPanel {
    pub fn name_text_width(&self, encoded: &[u8]) -> Result<i32, String> {
        ui::text_width(
            &self
                .fonts
                .get(1)
                .ok_or("Missing participant name font")?
                .tab,
            encoded,
            1.,
        )
    }
    pub fn chat_text_width(&self, encoded: &[u8]) -> Result<i32, String> {
        ui::text_width(
            &self.fonts.first().ok_or("Missing lobby chat font")?.tab,
            encoded,
            1.,
        )
    }
    pub fn chat_bounds(&self) -> Result<[f32; 4], String> {
        self.bounds("CHAT_TYPEAREA")
    }
    pub(crate) fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    #[cfg(test)]
    pub(crate) fn inert(strings: Vec<Vec<u8>>) -> Self {
        Self {
            base: vec![],
            regions: vec![],
            generic: vec![],
            fonts: (0..2)
                .map(|id| Font {
                    pages: vec![],
                    tab: ui::synthetic_text_font(if id == 0 { 11 } else { 5 }, 12),
                })
                .collect(),
            strings,
            characters: vec![],
            backing: 0,
            highlight: ui::LobbyHighlight::default(),
            ui_tick: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn test_name_fields(&mut self) {
        for row in 0..6 {
            self.regions.push(Region {
                name: format!("NETWORK_CHAT_NAMESLOT_P{}", row + 1),
                part: 0,
                bounds: [100., 100. + row as f32 * 30., 200., 120. + row as f32 * 30.],
            });
        }
        self.regions.push(Region {
            name: "NETWORK_CHAT_CHAT_TYPEAREA".into(),
            part: 0,
            bounds: [300., 300., 500., 320.],
        });
    }

    #[cfg(test)]
    pub(crate) fn test_lobby_controls(&mut self) {
        self.test_name_fields();
        for row in 0..6 {
            for (part, prefix) in ["LEFT_BUTT_P", "RIGHT_BUTT_P", "SLOT_TOGGLE_P", "CHECKBOX_P"]
                .into_iter()
                .enumerate()
            {
                let x = 220. + part as f32 * 50.;
                let y = 100. + row as f32 * 30.;
                self.regions.push(Region {
                    name: format!("NETWORK_CHAT_{prefix}{}", row + 1),
                    part: 0,
                    bounds: [x, y, x + 20., y + 20.],
                });
            }
        }
        for (i, name) in ["CANCEL_BUTTON", "START_BUTTON"].into_iter().enumerate() {
            self.regions.push(Region {
                name: format!("NETWORK_CHAT_{name}"),
                part: 0,
                bounds: [200. + i as f32 * 100., 400., 280. + i as f32 * 100., 430.],
            });
        }
    }

    #[allow(dead_code)]
    pub fn new(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        executable: &[u8],
        backing: u32,
    ) -> Result<Self, String> {
        let pe = PeImage::parse(executable)?;
        Self::new_with_image(index, archive, installer, strings, &pe, backing)
    }

    pub fn new_with_image(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        pe: &PeImage<'_>,
        backing: u32,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing roster asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("roster asset range".into())
        };
        let mesh = CachedMesh::parse(payload(PANEL)?)?;
        let regions = openmt2001::ui_mesh::regions(&mesh, 0)?;
        // Actual named original art parts0..7 and9..14;8 is dynamic backing.
        let art = [
            "BLUE_TRIM",
            "BORDER01",
            "BORDER02",
            "BACKING",
            "BORDER03",
            "BORDER04",
            "BORDER05",
            "BORDER06",
            "PIC_BORDER01",
            "PIC_BORDER02",
            "PIC_BORDER03",
            "PIC_BORDER04",
            "PIC_BORDER05",
            "PIC_BORDER06",
        ];
        let parts = art
            .iter()
            .map(|name| {
                regions
                    .iter()
                    .find(|r| r.name == format!("NETWORK_CHAT_{name}"))
                    .map(|r| r.part)
                    .ok_or_else(|| format!("missing roster art {name}"))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (base, _) = ui::panel_base(index, archive, PANEL, &parts)?;
        let texture = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let mut fonts = vec![];
        for (id, name) in [
            (1, "tahoma12bldnoantip.tab"),
            (3, "tahoma10bldnoantip.tab"),
            (4, "coppgoth23p.tab"),
        ] {
            fonts.push(Font {
                pages: texture
                    .textures
                    .get(id * 2..id * 2 + 2)
                    .ok_or("missing roster font pages")?
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
                tab: fs::read(installer.content_join("Standard/fonts").content_join(name))
                    .map_err(|e| e.to_string())?,
            });
        }
        let generic = TextureSet::parse(payload("gamedata2\\GenericTextures640\\textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let characters = pe
            .game_data()?
            .get(openmt2001::game_data::front_end::CHARACTER_RECORDS)
            .map_err(|error| error.to_string())?
            .rows
            .iter()
            .map(|row| Character {
                color: row.color,
                token: row.token as usize,
                portrait: row.portrait as usize,
            })
            .collect();
        let panel = Self {
            base,
            regions,
            generic,
            fonts,
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            characters,
            backing,
            highlight: ui::LobbyHighlight::default(),
            ui_tick: 0,
        };
        for id in 1439..=1440 {
            panel.label(id)?;
        }
        for id in 1744..=1759 {
            panel.label(id)?;
        }
        for id in 0..26 {
            panel.action_bounds(id)?;
        }
        for i in 1..=6 {
            for name in [
                format!("NAMESLOT_P{i}"),
                format!("3DPIC_P{i}"),
                format!("TOKEN_P{i}"),
                format!("TINT_SLOT{i}"),
                format!("SLOT_{i}BACKING"),
            ] {
                panel.bounds(&name)?;
            }
        }
        Ok(panel)
    }
    /// Build domain names with the host's inverse language mapping, keeping
    /// names as code-page bytes and text rendering as font glyph indices.
    pub fn initial_roster(
        &self,
        name: &[u8],
        token: usize,
        retained: [i32; 6],
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    ) -> Result<Roster, String> {
        let names = (1744..=1753)
            .map(|id| decode(self.label(id)?))
            .collect::<Result<Vec<_>, String>>()?;
        Roster::new(
            name,
            token,
            names.try_into().map_err(|_| "ten token names")?,
            retained,
        )
    }
    fn label(&self, id: usize) -> Result<&[u8], String> {
        self.strings
            .get(id)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("missing roster label {id}"))
    }
    fn bounds(&self, name: &str) -> Result<[f32; 4], String> {
        self.regions
            .iter()
            .find(|r| r.name == format!("NETWORK_CHAT_{name}"))
            .map(|r| r.bounds)
            .ok_or_else(|| format!("missing roster region {name}"))
    }
    pub fn action_bounds(&self, id: usize) -> Result<[f32; 4], String> {
        self.bounds(&match id {
            0..=11 => format!(
                "{}_BUTT_P{}",
                if id.is_multiple_of(2) {
                    "LEFT"
                } else {
                    "RIGHT"
                },
                id / 2 + 1
            ),
            12..=17 => format!("SLOT_TOGGLE_P{}", id - 11),
            18..=23 => format!("CHECKBOX_P{}", id - 17),
            24 => "CANCEL_BUTTON".into(),
            25 => "START_BUTTON".into(),
            _ => return Err("unknown roster action".into()),
        })
    }
    pub fn hit(&self, state: &State, p: [f32; 2]) -> Result<Option<usize>, String> {
        for id in 0..26 {
            if state.enabled(id) && inside(self.action_bounds(id)?, p) {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }
    /// Name inputs use event22/index0, separate from selector event12 IDs.
    pub fn hit_name(&self, state: &State, p: [f32; 2]) -> Result<bool, String> {
        Ok(state.visible && !state.busy && inside(self.bounds("NAMESLOT_P1")?, p))
    }
    fn image(&self, out: &mut Vec<Surface>, id: usize, b: [f32; 4]) -> Result<(), String> {
        let mut s = self
            .generic
            .get(id)
            .ok_or_else(|| format!("missing roster texture {id}"))?
            .clone();
        let [l, t, r, b] = b;
        s.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        out.push(s);
        Ok(())
    }
    #[allow(clippy::too_many_arguments)] // Shared roster presentation plus parent descriptor alpha.
    pub fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        selected: Option<usize>,
        pressed: bool,
        metadata: [&[u8]; 2],
        encode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        let chat = state.chat_lines();
        self.draw_rows(
            renderer,
            selected,
            pressed,
            metadata,
            encode,
            Presentation {
                chat: Some((&chat, &state.chat_input)),
                network_host: None,
                visible: state.visible,
                rows: state.roster.slots(),
                enabled: std::array::from_fn(|id| state.enabled(id)),
                start_enabled: state.roster.start_enabled(),
                local_row: 0,
                name_focused: state.name_focused,
                chat_focused: state.chat_focused,
                closed: [false; 6],
            },
            panel_alpha,
        )
    }
    #[allow(clippy::too_many_arguments)] // Shared font assets and independent browser presentation.
    pub fn browser(
        &self,
        renderer: &Renderer,
        heading: &[u8],
        lines: &[Vec<u8>],
        controls: &[(usize, [f32; 4], Vec<u8>, bool)],
        selected: Option<usize>,
        pressed: bool,
        mut encode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    ) -> Result<PreparedScene, String> {
        let mut shapes = Surface::solid();
        shapes.rect([35., 35., 605., 445.], [0xf0000a28; 4]);
        let mut pages = self.fonts[0].pages.clone();
        ui::text_widget_style9(
            &mut pages,
            &self.fonts[0].tab,
            &encode(heading)?,
            [45., 45., 595., 75.],
            0xffffffff,
        )?;
        for (i, line) in lines.iter().enumerate() {
            ui::text_widget_style3(
                &mut pages,
                &self.fonts[0].tab,
                &encode(line)?,
                [55., 285. + i as f32 * 22., 585., 307. + i as f32 * 22.],
                0xffffffff,
            )?;
        }
        for (id, bounds, label, enabled) in controls {
            ui::button(
                &mut shapes,
                *bounds,
                [0, 115, 85],
                selected == Some(*id),
                pressed && selected == Some(*id),
                !*enabled,
            )?;
            ui::button_label(
                &mut pages,
                &self.fonts[0].tab,
                &encode(label)?,
                *bounds,
                !*enabled,
            )?;
        }
        let mut out = vec![shapes];
        out.extend(pages);
        renderer.prepare(
            &out.iter().map(Surface::draw).collect::<Vec<_>>(),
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
    pub fn advance_highlight(&mut self) {
        self.highlight.advance();
    }
    pub fn name_bounds(&self, row: usize) -> Result<[f32; 4], String> {
        self.bounds(&format!("NAMESLOT_P{}", row + 1))
    }
    pub fn token_names(
        &self,
        mut decode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    ) -> Result<[Vec<u8>; 10], String> {
        (1744..1754)
            .map(|id| decode(self.label(id)?))
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "ten token names required".into())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rows(
        &self,
        renderer: &Renderer,
        selected: Option<usize>,
        pressed: bool,
        metadata: [&[u8]; 2],
        encode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
        view: Presentation<'_>,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        let out = self.row_surfaces(selected, pressed, metadata, encode, view, panel_alpha)?;
        renderer.prepare(
            &out.iter().map(Surface::draw).collect::<Vec<_>>(),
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
    #[allow(clippy::too_many_arguments)]
    fn row_surfaces(
        &self,
        selected: Option<usize>,
        pressed: bool,
        metadata: [&[u8]; 2],
        mut encode: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
        view: Presentation<'_>,
        panel_alpha: u8,
    ) -> Result<Vec<Surface>, String> {
        let mut out = vec![];
        if view.visible {
            out = self.base.clone();
            crate::modal_frame::set_alpha(&mut out, panel_alpha);
            let mut shapes = Surface::solid();
            let mut images = vec![];
            let mut pages = self
                .fonts
                .iter()
                .map(|f| f.pages.clone())
                .collect::<Vec<_>>();
            if view
                .rows
                .get(view.local_row)
                .is_some_and(|p| p.kind == Kind::Human)
            {
                self.highlight.paint(
                    &mut shapes,
                    self.bounds(&format!("SELECTP{}", view.local_row + 1))?,
                );
            }
            for name in ["PLAYER_BACKING", "SESS_BACKING", "CHAT_BACKING"] {
                shapes.rect(self.bounds(name)?, [self.backing; 4]);
            }
            for name in ["PLAYERS_TITLE_AREA", "SESS_TITLE_AREA", "CHAT_TITLE_AREA"] {
                shapes.rect(
                    self.bounds(name)?,
                    [0xff909090, 0xff909090, 0x80909090, 0x80909090],
                );
            }
            shapes.rect(
                self.bounds("TITLE_AREA")?,
                [0xff00ff00, 0xff00ff00, 0x8000ff00, 0x8000ff00],
            );
            shapes.rect(self.bounds("CHAT_BACKING")?, [0xff000a4b; 4]);
            for name in ["SESS_LABEL1", "SESS_LABEL2", "SESS_LABEL3"] {
                shapes.rect(self.bounds(name)?, [0xff01762f; 4]);
            }
            for (name, id, font) in [
                ("TITLE_AREA", 1878, 2),
                ("PLAYERS_TITLE_AREA", 1684, 0),
                ("SESS_TITLE_AREA", 1685, 0),
                ("CHAT_TITLE_AREA", 1686, 0),
            ] {
                ui::text_widget_style9(
                    &mut pages[font],
                    &self.fonts[font].tab,
                    self.label(id)?,
                    self.bounds(name)?,
                    0xffffffff,
                )?;
            }
            // 4a08ed/4a08fa/4a0903 select the campaign's green caption style.
            for (name, id) in [
                ("SESS_LABEL1", 1615),
                ("SESS_LABEL2", 1879),
                ("SESS_LABEL3", 1616),
            ] {
                ui::section_header(
                    &mut pages[0],
                    &self.fonts[0].tab,
                    self.label(id)?,
                    self.bounds(name)?,
                )?;
            }
            for (i, text) in metadata.iter().enumerate() {
                let b = self.bounds(&format!("SESS_INFO{}", i + 1))?;
                shapes.rect(b, [0xff1b254b; 4]);
                ui::text_widget_style9(&mut pages[0], &self.fonts[0].tab, text, b, 0xffffffff)?;
            }
            let status = self.bounds("SESS_INFO3")?;
            shapes.rect(status, [0xff1b254b; 4]);
            // The original has no loading caption here: while a started
            // game loads, the status keeps its ready label.
            let status_text = self.label(if !view.start_enabled {
                1759
            } else if view.network_host == Some(false) {
                1758 // 49ead0: ready clients wait for the host.
            } else {
                1757
            })?;
            ui::text_widget_style9(
                &mut pages[0],
                &self.fonts[0].tab,
                status_text,
                status,
                0xffffffff,
            )?;
            let chat_input = self.bounds("CHAT_TYPEAREA")?;
            shapes.rect(chat_input, [0xff1f2f70; 4]);
            // 4a0ff0 creates the lobby's active, left-aligned chat input.
            ui::text_entry(
                &mut pages[0],
                &mut shapes,
                &self.fonts[0].tab,
                &ui::supported_text(
                    &self.fonts[0].tab,
                    &encode(view.chat.map_or(&[], |(_, input)| input))?,
                )?,
                chat_input,
                false,
                view.chat_focused,
                self.ui_tick,
            )?;
            if let Some((chat, _)) = view.chat {
                // Lines stack upward from the input bar in the sender's colour.
                let area = self.bounds("CHAT_BACKING")?;
                let mut bottom = chat_input[1] - 2.;
                for line in chat.iter().rev() {
                    let top = bottom - 14.;
                    if top < area[1] {
                        break;
                    }
                    let color = line.color(&std::array::from_fn(|i| {
                        self.characters.get(i).map_or(0xffffff, |c| c.color)
                    }));
                    ui::text_fit(
                        &mut pages[0],
                        &self.fonts[0].tab,
                        &ui::supported_text(&self.fonts[0].tab, &encode(&line.text)?)?,
                        [area[0] + 4., top, area[2] - 4., bottom],
                        false,
                        color,
                    )?;
                    bottom = top;
                }
            }
            for (i, p) in view.rows.iter().enumerate() {
                let row = i + 1;
                let b = self.bounds(&format!("SLOT_{row}BACKING"))?;
                shapes.rect(b, [0xff000a4b; 4]);
                let name = self.bounds(&format!("NAMESLOT_P{row}"))?;
                shapes.rect(name, [0xff000530; 4]);
                let text = if view.closed[i] {
                    // 0x563, pushed at 40722f.
                    self.label(1379)?.to_vec()
                } else if p.kind == Kind::Empty {
                    self.label(1754)?.to_vec()
                } else if p.kind == Kind::Ai {
                    self.label(1744 + p.token.ok_or("AI token missing")?)?
                        .to_vec()
                } else {
                    ui::supported_text(&self.fonts[1].tab, &encode(&p.name)?)?
                };
                ui::text_entry(
                    &mut pages[1],
                    &mut shapes,
                    &self.fonts[1].tab,
                    &text,
                    name,
                    false,
                    view.name_focused && i == view.local_row,
                    self.ui_tick,
                )?;
                let tint = self.bounds(&format!("TINT_SLOT{row}"))?;
                if let Some(token) = p.token {
                    let c = self
                        .characters
                        .get(token)
                        .ok_or("roster token out of range")?;
                    shapes.rect(
                        tint,
                        [
                            c.color,
                            c.color,
                            (c.color & 0xffffff) | 0x7f000000,
                            (c.color & 0xffffff) | 0x7f000000,
                        ],
                    );
                    self.image(&mut images, c.token, self.bounds(&format!("TOKEN_P{row}"))?)?;
                    self.image(
                        &mut images,
                        c.portrait,
                        self.bounds(&format!("3DPIC_P{row}"))?,
                    )?;
                    for id in [2 * i, 2 * i + 1] {
                        // 49f3a0 clears all arrow visibility first, re-enables
                        // AI rows only under offline/host authority, and hides
                        // a ready client's own arrows.
                        if match view.network_host {
                            None => false,
                            Some(true) => p.kind == Kind::Human && i != view.local_row,
                            Some(false) => i != view.local_row || p.ready,
                        } {
                            continue;
                        }
                        self.image(
                            &mut images,
                            if id % 2 == 0 { 97 } else { 101 }
                                + if !view.enabled[id] {
                                    3
                                } else if selected == Some(id) {
                                    if pressed { 2 } else { 1 }
                                } else {
                                    0
                                },
                            self.action_bounds(id)?,
                        )?;
                    }
                } else {
                    shapes.rect(tint, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
                    shapes.rect(self.bounds(&format!("3DPIC_P{row}"))?, [0x7f000000; 4]);
                }
                //4a15e0 selector textures [human259, AI258, empty259, locked257].
                self.image(
                    &mut images,
                    match p.kind {
                        Kind::Human => 259,
                        Kind::Ai => 258,
                        Kind::Empty => {
                            if view.closed[i] {
                                257
                            } else {
                                259
                            }
                        }
                    },
                    self.action_bounds(12 + i)?,
                )?;
                // 4a15e0 skips the ready checkbox when a row is locked/closed.
                if !view.closed[i] {
                    self.image(
                        &mut images,
                        if p.ready { 262 } else { 261 },
                        self.action_bounds(18 + i)?,
                    )?;
                }
            }
            for (id, label, color) in [(24, 1439, [175, 6, 6]), (25, 1440, [80, 148, 34])] {
                let b = self.action_bounds(id)?;
                ui::button(
                    &mut shapes,
                    b,
                    color,
                    selected == Some(id),
                    pressed && selected == Some(id),
                    !view.enabled[id],
                )?;
                ui::button_label(
                    &mut pages[0],
                    &self.fonts[0].tab,
                    self.label(label)?,
                    b,
                    !view.enabled[id],
                )?;
            }
            out.push(shapes);
            out.extend(images);
            for p in pages {
                out.extend(p);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lobby_difficulty_caption_formats_all_objective_kinds_and_difficulties() {
        let packed = |raw: &[u8]| raw.iter().map(|b| b - 32).collect::<Vec<_>>();
        let mut strings = vec![vec![]; 2245];
        strings[0] = (0..224).collect();
        strings[2243] = packed(b"XYZ");
        for kind in 0..=6 {
            for (difficulty, id) in [1654, 1655, 1658].into_iter().enumerate() {
                for (target, digits) in [(12345.875, "12345"), (-12.875, "-12")] {
                    for suffix in [false, true] {
                        strings[2244] = vec![if suffix { b'R' } else { b'L' }];
                        let currency = matches!(kind, 3 | 5);
                        let template =
                            format!("Choice{difficulty}: %{}!", if currency { 's' } else { 'd' });
                        strings[id] = packed(template.as_bytes());
                        let value = if currency {
                            let magnitude = digits.trim_start_matches('-');
                            let sign = if target < 0. { "-" } else { "" };
                            if suffix {
                                format!("{sign}{magnitude}XYZ")
                            } else {
                                format!("{sign}XYZ{magnitude}")
                            }
                        } else {
                            digits.to_owned()
                        };
                        assert_eq!(
                            difficulty_caption(&strings, difficulty as u32, kind, target).unwrap(),
                            packed(format!("Choice{difficulty}: {value}!").as_bytes()),
                            "kind {kind}, difficulty {difficulty}, suffix {suffix}"
                        );
                        strings[id] = packed(b"Standalone label");
                        assert_eq!(
                            difficulty_caption(&strings, difficulty as u32, kind, target).unwrap(),
                            strings[id],
                            "native formatting does not append an unused argument"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn lobby_difficulty_caption_uses_truncated_low_word_and_rejects_invalid_input() {
        let packed = |raw: &[u8]| raw.iter().map(|b| b - 32).collect::<Vec<_>>();
        let mut strings = vec![vec![]; 2245];
        strings[0] = (0..224).collect();
        strings[1654] = packed(b"Target %d");
        assert_eq!(
            difficulty_caption(&strings, 0, 6, 4294967296.).unwrap(),
            packed(b"Target 0")
        );
        assert!(difficulty_caption(&strings, 3, 6, 1.).is_err());
        assert!(difficulty_caption(&strings, 0, 6, f32::NAN).is_err());
        strings[1654] = packed(b"Target %d %d");
        assert!(difficulty_caption(&strings, 0, 6, 1.).is_err());
    }
    #[test]
    fn name_entry_keeps_code_page_bytes_and_uses_font_three_limits() {
        let mut panel = synthetic_panel();
        let mut tab = ui::synthetic_text_font(8, 11);
        for (byte, width) in [(b'W', 13i32), (b'i', 4)] {
            let at = 4 + usize::from(byte - 32) * 44 + 32;
            tab[at..at + 4].copy_from_slice(&width.to_le_bytes());
        }
        panel.fonts[1].tab = tab;
        let mut map: Vec<u8> = (0..224).collect();
        map[0xe9 - 32] = b'e' - 32;
        map[0xfc - 32] = b'u' - 32;
        let measure = |text: &[u8]| {
            panel.name_text_width(
                &openmt2001::prompt_format::map_text(text, &map).ok_or("missing mapping")?,
            )
        };
        let setup = skirmish_setup::Handoff {
            level_id: 300001,
            directory: b"net1".to_vec(),
            map: b"Map".to_vec(),
            objective_kind: 6,
            objective_target: 2000.,
            difficulty: 0,
            session_name: b"Game".to_vec(),
        };
        let roster = Roster::new(
            b"Jos",
            0,
            std::array::from_fn(|_| b"Token".to_vec()),
            [0; 6],
        )
        .unwrap();
        let mut state = State::open(setup, roster).unwrap();
        state.text("ignored", measure).unwrap();
        assert_eq!(state.roster.slots()[0].name, b"Jos");
        state.focus_name();
        state.text("é東京ü\n", measure).unwrap();
        assert_eq!(state.roster.slots()[0].name, b"Jos\xe9\xfc");
        state.roster.rename(0, b"").unwrap();
        state.text(&"W".repeat(40), measure).unwrap();
        assert_eq!(state.roster.slots()[0].name, b"WWWWWW");
        // W advances 12, i advances 3: refuse W, then accept two i at 78.
        state.text("WiiW", measure).unwrap();
        assert_eq!(state.roster.slots()[0].name, b"WWWWWWii");
        state.roster.rename(0, b"").unwrap();
        state.text(&"é".repeat(40), |_| Ok(80)).unwrap();
        assert_eq!(state.roster.slots()[0].name, [0xe9; 31]);
        state.backspace().unwrap();
        state.text("ü", |_| Ok(81)).unwrap();
        assert_eq!(state.roster.slots()[0].name, [0xe9; 30]);
        state.text("ü", |_| Ok(80)).unwrap();
        assert_eq!(state.roster.slots()[0].name.last(), Some(&0xfc));
    }
    #[test]
    fn peer_text_bytes_and_protocol_boundaries_do_not_fail_lobby_chat_or_names() {
        use crate::ui::peer_text_test as peer;
        use openmt2001::network::chat;
        let mut panel = synthetic_panel();
        // Make retained chat visible above the input bar.
        panel
            .regions
            .iter_mut()
            .find(|r| r.name == "NETWORK_CHAT_CHAT_BACKING")
            .unwrap()
            .bounds = [10., 260., 300., 360.];
        for map in [peer::alphabet(), (0..95).collect()] {
            for text in peer::cases() {
                let _ = peer::received_chat(&text);
                let _ = peer::received_snapshot(&text, 2);
                let mut snapshot = peer::snapshot();
                snapshot.rows[0].player.name = text.clone();
                let chat = chat::View {
                    local_peer: 1,
                    snapshot,
                    lines: vec![chat::Line {
                        row: 0,
                        token: 0,
                        text: [text.as_slice(), b": ", text.as_slice()].concat(),
                    }],
                };
                let rows = std::array::from_fn(|i| Participant {
                    kind: if i == 0 { Kind::Human } else { Kind::Empty },
                    name: text.clone(),
                    token: if i == 0 { Some(0) } else { None },
                    ready: false,
                    difficulty: 0,
                });
                panel
                    .row_surfaces(
                        None,
                        false,
                        [&[], &[]],
                        |raw| Ok(openmt2001::prompt_format::map_text_lossy(raw, &map)),
                        Presentation {
                            chat: Some((&chat.lines, &[])),
                            network_host: Some(false),
                            visible: true,
                            rows: &rows,
                            enabled: [false; 26],
                            start_enabled: false,
                            local_row: 1,
                            name_focused: false,
                            chat_focused: true,
                            closed: [false; 6],
                        },
                        255,
                    )
                    .unwrap();
            }
        }
    }

    fn synthetic_panel() -> RosterPanel {
        let mut panel = RosterPanel::inert(vec![vec![]; 1900]);
        panel.backing = 0xbb000a28;
        panel.generic = vec![Surface::solid(); 263];
        panel.characters = (0..10)
            .map(|_| Character {
                color: 0xffaa2222,
                token: 0,
                portrait: 1,
            })
            .collect();
        panel.fonts = (0..3)
            .map(|_| Font {
                pages: vec![Surface::solid(); 2],
                tab: ui::synthetic_text_font(5, 8),
            })
            .collect();
        panel.strings[1440] = openmt2001::level_text::ascii("Begin");
        let mut region = |name: &str, bounds| {
            panel.regions.push(Region {
                name: format!("NETWORK_CHAT_{name}"),
                part: 0,
                bounds,
            })
        };
        for name in [
            "SESS_BACKING",
            "CHAT_BACKING",
            "PLAYERS_TITLE_AREA",
            "SESS_TITLE_AREA",
            "CHAT_TITLE_AREA",
            "TITLE_AREA",
            "SESS_LABEL1",
            "SESS_LABEL2",
            "SESS_LABEL3",
            "SESS_INFO1",
            "SESS_INFO2",
            "SESS_INFO3",
            "CHAT_TYPEAREA",
            "CANCEL_BUTTON",
        ] {
            region(name, [10., 300., 100., 330.]);
        }
        region("START_BUTTON", [450., 400., 580., 435.]);
        region("PLAYER_BACKING", [10., 80., 610., 260.]);
        for row in 1..=6 {
            let x = 20. + (row - 1) as f32 * 96.;
            for (prefix, bounds) in [
                ("SELECTP", [x, 90., x + 88., 254.]),
                ("SLOT_", [x + 3., 194., x + 85., 251.]),
                ("NAMESLOT_P", [x + 3., 93., x + 85., 109.]),
                ("3DPIC_P", [x + 4., 112., x + 84., 191.]),
                ("TINT_SLOT", [x + 4., 195., x + 84., 223.]),
                ("TOKEN_P", [x + 30., 195., x + 58., 223.]),
                ("LEFT_BUTT_P", [x + 5., 200., x + 20., 215.]),
                ("RIGHT_BUTT_P", [x + 65., 200., x + 80., 215.]),
                ("SLOT_TOGGLE_P", [x + 5., 228., x + 20., 243.]),
                ("CHECKBOX_P", [x + 65., 228., x + 80., 243.]),
            ] {
                region(
                    &if prefix == "SLOT_" {
                        format!("SLOT_{row}BACKING")
                    } else {
                        format!("{prefix}{row}")
                    },
                    bounds,
                );
            }
        }
        panel
    }
    fn surfaces(
        panel: &RosterPanel,
        rows: &[Participant; 6],
        enabled: bool,
        local: usize,
    ) -> Vec<Surface> {
        panel
            .row_surfaces(
                Some(25),
                true,
                [&[], &[]],
                |b| Ok(openmt2001::level_text::ascii(&String::from_utf8_lossy(b))),
                Presentation {
                    chat: None,
                    network_host: None,
                    visible: true,
                    rows,
                    enabled: std::array::from_fn(|id| id != 25 || enabled),
                    start_enabled: enabled,
                    local_row: local,
                    name_focused: false,
                    chat_focused: true,
                    closed: [false; 6],
                },
                255,
            )
            .unwrap()
    }
    fn assert_start_style(panel: &RosterPanel, rows: &[Participant; 6], enabled: bool) {
        let out = surfaces(panel, rows, enabled, 0);
        // The Start label is the only nonempty font0 caption in this fixture.
        let label = &out[out.len() - 6];
        let mut expected = vec![Surface::solid(); 2];
        ui::text_widget_style9(
            &mut expected,
            &panel.fonts[0].tab,
            &panel.strings[1440],
            panel.action_bounds(25).unwrap(),
            if enabled { 0xffffffff } else { 0xff646464 },
        )
        .unwrap();
        assert_eq!(label.vertices, expected[0].vertices);
        let mut button = Surface::solid();
        ui::button(
            &mut button,
            panel.action_bounds(25).unwrap(),
            [80, 148, 34],
            true,
            true,
            !enabled,
        )
        .unwrap();
        // Shapes end with Cancel then Start; both label and frame use availability.
        assert!(out[0].vertices.ends_with(&button.vertices));
    }
    #[test]
    fn network_lobby_headers_status_tokens_and_chat_match_host_and_client() {
        use openmt2001::network::lobby::{Request, Settings, Snapshot};
        let mut panel = synthetic_panel();
        for id in [97, 101] {
            panel.generic[id].pixels = vec![0, 100, 255, 255];
            panel.generic[id + 3].pixels = vec![100, 100, 100, 255];
        }
        for (id, text) in [
            (1615, "Chapter!"),
            (1879, "Steepness!"),
            (1616, "Mood:)"),
            (1757, "Eager!"),
            (1758, "Pausing for Chef"),
            (1759, "Pausing for Singers"),
        ] {
            panel.strings[id] = openmt2001::level_text::ascii(text);
        }
        for (name, bounds) in [
            ("SESS_LABEL1", [20., 280., 140., 300.]),
            ("SESS_LABEL2", [20., 310., 140., 330.]),
            ("SESS_LABEL3", [20., 340., 140., 360.]),
            ("SESS_INFO3", [145., 340., 320., 360.]),
            ("CHAT_BACKING", [350., 280., 600., 380.]),
            ("CHAT_TYPEAREA", [350., 390., 600., 415.]),
        ] {
            panel
                .regions
                .iter_mut()
                .find(|r| r.name == format!("NETWORK_CHAT_{name}"))
                .unwrap()
                .bounds = bounds;
        }
        let mut snapshot = Snapshot::host(
            Settings {
                name: b"Host session".to_vec(),
                level: 300001,
                parameter_bits: 2f32.to_bits(),
                difficulty: 0,
                map: b"default".to_vec(),
                map_checksum: 0,
                release: openmt2001::executable::release::Release::V1_4,
            },
            b"Host".to_vec(),
            0,
        )
        .unwrap();
        for phase in 0..4 {
            if phase == 1 {
                snapshot
                    .request(
                        1,
                        Request::Join {
                            name: b"Guest".to_vec(),
                            token: 1,
                            release: openmt2001::executable::release::Release::V1_4,
                        },
                    )
                    .unwrap();
            } else if phase >= 2 {
                snapshot
                    .request(
                        1,
                        Request::Edit {
                            token: 1,
                            ready: phase == 2,
                        },
                    )
                    .unwrap();
            }
            let rows = std::array::from_fn(|i| {
                let p = &snapshot.rows[i].player;
                Participant {
                    kind: if p.kind == openmt2001::network::RowKind::Human {
                        Kind::Human
                    } else {
                        Kind::Empty
                    },
                    token: usize::try_from(p.token).ok(),
                    name: p.name.clone(),
                    ready: p.ready,
                    difficulty: 0,
                }
            });
            for host in [true, false] {
                if !host && phase == 0 {
                    continue;
                }
                let local = usize::from(!host);
                let enabled = std::array::from_fn(|id| match id {
                    0..=11 => id / 2 == local && (host || !rows[local].ready),
                    25 => host && snapshot.start_enabled(),
                    _ => true,
                });
                let out = panel
                    .row_surfaces(
                        None,
                        false,
                        [&[], &[]],
                        |b| Ok(openmt2001::level_text::ascii(&String::from_utf8_lossy(b))),
                        Presentation {
                            chat: None,
                            network_host: Some(host),
                            visible: true,
                            rows: &rows,
                            enabled,
                            start_enabled: snapshot.start_enabled(),
                            local_row: local,
                            name_focused: false,
                            chat_focused: phase == 2,
                            closed: [false; 6],
                        },
                        255,
                    )
                    .unwrap();
                let font = &out[out.len() - 6];
                for (name, id) in [
                    ("SESS_LABEL1", 1615),
                    ("SESS_LABEL2", 1879),
                    ("SESS_LABEL3", 1616),
                ] {
                    let mut expected = vec![Surface::solid(); 2];
                    ui::section_header(
                        &mut expected,
                        &panel.fonts[0].tab,
                        &panel.strings[id],
                        panel.bounds(name).unwrap(),
                    )
                    .unwrap();
                    assert!(
                        font.vertices
                            .windows(expected[0].vertices.len())
                            .any(|v| v == expected[0].vertices)
                    );
                }
                let status = if phase != 2 {
                    1759
                } else if host {
                    1757
                } else {
                    1758
                };
                let mut expected = vec![Surface::solid(); 2];
                ui::text_widget_style9(
                    &mut expected,
                    &panel.fonts[0].tab,
                    &panel.strings[status],
                    panel.bounds("SESS_INFO3").unwrap(),
                    0xffffffff,
                )
                .unwrap();
                let b = panel.bounds("SESS_INFO3").unwrap();
                let actual = font
                    .vertices
                    .iter()
                    .filter(|v| v[0] >= b[0] && v[0] <= b[2] && v[1] >= b[1] && v[1] <= b[3])
                    .copied()
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected[0].vertices, "host={host}, phase={phase}");
                let images = &out[1..out.len() - 6];
                let has_image = |b: [f32; 4]| {
                    images.iter().any(|s| {
                        s.vertices.first().is_some_and(|v| v[..2] == b[..2])
                            && s.vertices.get(2).is_some_and(|v| v[..2] == b[2..])
                    })
                };
                for (i, participant) in rows.iter().enumerate() {
                    for id in [2 * i, 2 * i + 1] {
                        let bounds = panel.action_bounds(id).unwrap();
                        let visible = i == local && (host || !participant.ready);
                        assert_eq!(has_image(bounds), visible, "host={host}, phase={phase}");
                        if visible {
                            let arrow = images
                                .iter()
                                .find(|s| {
                                    s.vertices[0][..2] == bounds[..2]
                                        && s.vertices[2][..2] == bounds[2..]
                                })
                                .unwrap();
                            assert_eq!(
                                arrow.pixels,
                                [0, 100, 255, 255],
                                "visible local arrows use their enabled artwork"
                            );
                        }
                    }
                    if participant.kind == Kind::Human {
                        let token = panel.bounds(&format!("TOKEN_P{}", i + 1)).unwrap();
                        let tint = panel.bounds(&format!("TINT_SLOT{}", i + 1)).unwrap();
                        assert!(has_image(token));
                        assert_eq!(token[0] + token[2], tint[0] + tint[2]);
                    }
                }
                let chat = panel.bounds("CHAT_BACKING").unwrap();
                assert!(
                    out[out.len() - 6..]
                        .iter()
                        .flat_map(|s| &s.vertices)
                        .all(|v| v[0] < chat[0]
                            || v[0] > chat[2]
                            || v[1] < chat[1]
                            || v[1] > chat[3])
                );
                let mut caret = Surface::solid();
                ui::text_entry(
                    &mut expected,
                    &mut caret,
                    &panel.fonts[0].tab,
                    &[],
                    panel.bounds("CHAT_TYPEAREA").unwrap(),
                    false,
                    phase == 2,
                    panel.ui_tick,
                )
                .unwrap();
                let actual = out[0]
                    .vertices
                    .iter()
                    .zip(&out[0].alpha)
                    .filter(|(_, a)| **a == openmt2001::frontend_list::pulse_alpha(panel.ui_tick))
                    .map(|(v, _)| *v)
                    .collect::<Vec<_>>();
                assert_eq!(actual, caret.vertices);
                assert_eq!(actual.len(), if phase == 2 { 6 } else { 0 });
            }
        }
        // Native offline chat keeps its focused editor and the AI token controls.
        let mut offline =
            Roster::new(b"Host", 0, std::array::from_fn(|_| b"AI".to_vec()), [0; 6]).unwrap();
        offline.toggle_ai(1).unwrap();
        let out = surfaces(&panel, offline.slots(), true, 0);
        assert!(
            out[0]
                .alpha
                .contains(&openmt2001::frontend_list::pulse_alpha(panel.ui_tick)),
            "the offline editor paints its focused caret too"
        );
        for id in 0..4 {
            let b = panel.action_bounds(id).unwrap();
            assert!(
                out[1..out.len() - 6]
                    .iter()
                    .any(|s| s.vertices[0][..2] == b[..2])
            );
        }
    }
    #[test]
    fn network_client_hides_ai_character_arrows_while_host_and_offline_keep_them() {
        let mut panel = synthetic_panel();
        for id in [97, 101] {
            panel.generic[id].pixels = vec![0, 100, 255, 255];
            panel.generic[id + 3].pixels = vec![100, 100, 100, 255];
        }
        let empty = Participant {
            kind: Kind::Empty,
            token: None,
            name: Vec::new(),
            ready: false,
            difficulty: 0,
        };
        let has_image = |images: &[Surface], bounds: [f32; 4]| {
            images.iter().any(|surface| {
                surface
                    .vertices
                    .first()
                    .is_some_and(|v| v[..2] == bounds[..2])
                    && surface
                        .vertices
                        .get(2)
                        .is_some_and(|v| v[..2] == bounds[2..])
            })
        };
        for (network_host, local_row, client_ready, expected_rows) in [
            (Some(true), 0, false, [true, false, true]),
            (Some(false), 1, false, [false, true, false]),
            (Some(false), 1, true, [false, false, false]),
            (None, 0, false, [true, true, true]),
        ] {
            let rows = [
                Participant {
                    kind: Kind::Human,
                    token: Some(0),
                    name: b"Host".to_vec(),
                    ready: true,
                    difficulty: 0,
                },
                Participant {
                    kind: Kind::Human,
                    token: Some(1),
                    name: b"Guest".to_vec(),
                    ready: client_ready,
                    difficulty: 0,
                },
                Participant {
                    kind: Kind::Ai,
                    token: Some(2),
                    name: b"Bot".to_vec(),
                    ready: true,
                    difficulty: 0,
                },
                empty.clone(),
                empty.clone(),
                empty.clone(),
            ];
            let host = network_host != Some(false);
            let enabled = std::array::from_fn(|id| match id {
                0..=11 => {
                    let row = id / 2;
                    row == local_row && (host || !rows[row].ready)
                        || host && rows[row].kind == Kind::Ai
                }
                _ => false,
            });
            let out = panel
                .row_surfaces(
                    None,
                    false,
                    [&[], &[]],
                    |b| Ok(openmt2001::level_text::ascii(&String::from_utf8_lossy(b))),
                    Presentation {
                        chat: None,
                        network_host,
                        visible: true,
                        rows: &rows,
                        enabled,
                        start_enabled: false,
                        local_row,
                        name_focused: false,
                        chat_focused: false,
                        closed: [false; 6],
                    },
                    255,
                )
                .unwrap();
            let images = &out[1..out.len() - 6];
            for (row, expected) in expected_rows.into_iter().enumerate() {
                for id in [2 * row, 2 * row + 1] {
                    let bounds = panel.action_bounds(id).unwrap();
                    assert_eq!(
                        has_image(images, bounds),
                        expected,
                        "network_host={network_host:?}, client_ready={client_ready}, row={row}, id={id}"
                    );
                }
            }
        }
    }
    #[test]
    fn closed_lobby_slot_omits_ready_checkbox_while_open_and_occupied_draw_it() {
        let mut panel = synthetic_panel();
        for (id, marker) in [
            (257, [10, 0, 0, 255]),
            (258, [20, 0, 0, 255]),
            (259, [30, 0, 0, 255]),
            (261, [40, 0, 0, 255]),
            (262, [50, 0, 0, 255]),
        ] {
            panel.generic[id].pixels = marker.to_vec();
        }
        let empty = Participant {
            kind: Kind::Empty,
            token: None,
            name: Vec::new(),
            ready: false,
            difficulty: 0,
        };
        let rows = [
            Participant {
                kind: Kind::Human,
                token: Some(0),
                name: b"Host".to_vec(),
                ready: true,
                difficulty: 0,
            },
            Participant {
                kind: Kind::Ai,
                token: Some(1),
                name: b"Bot".to_vec(),
                ready: true,
                difficulty: 0,
            },
            empty.clone(),
            empty.clone(),
            Participant {
                kind: Kind::Human,
                token: Some(2),
                name: b"Guest".to_vec(),
                ready: false,
                difficulty: 0,
            },
            empty,
        ];
        let closed = [false, false, false, true, false, true];
        let out = panel
            .row_surfaces(
                None,
                false,
                [&[], &[]],
                |b| Ok(openmt2001::level_text::ascii(&String::from_utf8_lossy(b))),
                Presentation {
                    chat: None,
                    network_host: Some(true),
                    visible: true,
                    rows: &rows,
                    enabled: [false; 26],
                    start_enabled: false,
                    local_row: 0,
                    name_focused: false,
                    chat_focused: false,
                    closed,
                },
                255,
            )
            .unwrap();
        let images = &out[1..out.len() - 6];
        let image_at = |bounds: [f32; 4]| {
            images.iter().find(|surface| {
                surface
                    .vertices
                    .first()
                    .is_some_and(|v| v[..2] == bounds[..2])
                    && surface
                        .vertices
                        .get(2)
                        .is_some_and(|v| v[..2] == bounds[2..])
            })
        };
        let expected_slot = [259, 258, 259, 257, 259, 257];
        let expected_ready = [Some(262), Some(262), Some(261), None, Some(261), None];
        for row in 0..6 {
            let slot = image_at(panel.action_bounds(12 + row).unwrap())
                .expect("every slot paints its type icon");
            assert_eq!(
                slot.pixels, panel.generic[expected_slot[row]].pixels,
                "row {row}"
            );
            let checkbox = image_at(panel.action_bounds(18 + row).unwrap());
            assert_eq!(
                checkbox.map(|surface| surface.pixels.as_slice()),
                expected_ready[row].map(|id| panel.generic[id].pixels.as_slice()),
                "row {row} closed={}",
                closed[row]
            );
        }
    }
    #[test]
    fn lobby_start_label_and_frame_follow_offline_and_network_availability() {
        use openmt2001::network::lobby::{Request, Settings, Snapshot};
        let mut panel = synthetic_panel();
        panel.generic[262].pixels = vec![0, 255, 0, 255];
        let mut roster =
            Roster::new(b"Host", 0, std::array::from_fn(|_| b"AI".to_vec()), [0; 6]).unwrap();
        assert!(!roster.start_enabled());
        assert_start_style(&panel, roster.slots(), roster.start_enabled());
        roster.toggle_ai(1).unwrap();
        assert!(roster.start_enabled());
        assert_start_style(&panel, roster.slots(), roster.start_enabled());
        roster.toggle_ready();
        assert!(roster.slots()[0].ready);
        assert!(roster.start_enabled());
        assert_start_style(&panel, roster.slots(), roster.start_enabled());
        let out = surfaces(&panel, roster.slots(), roster.start_enabled(), 0);
        let ready = panel.action_bounds(18).unwrap();
        let checkbox = out
            .iter()
            .find(|surface| {
                surface
                    .vertices
                    .first()
                    .is_some_and(|v| v[..2] == ready[..2])
                    && surface
                        .vertices
                        .get(2)
                        .is_some_and(|v| v[..2] == ready[2..])
            })
            .unwrap();
        assert_eq!(checkbox.pixels, panel.generic[262].pixels);
        let mut snapshot = Snapshot::host(
            Settings {
                name: b"Session".to_vec(),
                level: 300001,
                parameter_bits: 2f32.to_bits(),
                difficulty: 0,
                map: b"default".to_vec(),
                map_checksum: 0,
                release: openmt2001::executable::release::Release::V1_4,
            },
            b"Host".to_vec(),
            0,
        )
        .unwrap();
        for phase in 0..3 {
            if phase == 1 {
                snapshot
                    .request(
                        1,
                        Request::Join {
                            name: b"Guest".to_vec(),
                            token: 1,
                            release: openmt2001::executable::release::Release::V1_4,
                        },
                    )
                    .unwrap();
            } else if phase == 2 {
                snapshot
                    .request(
                        1,
                        Request::Edit {
                            token: 1,
                            ready: true,
                        },
                    )
                    .unwrap();
            }
            assert_eq!(snapshot.start_enabled(), phase == 2);
            let rows = std::array::from_fn(|i| {
                let p = &snapshot.rows[i].player;
                Participant {
                    kind: if p.kind == openmt2001::network::RowKind::Human {
                        Kind::Human
                    } else {
                        Kind::Empty
                    },
                    token: usize::try_from(p.token).ok(),
                    name: p.name.clone(),
                    ready: p.ready,
                    difficulty: 0,
                }
            });
            for host in [true, false] {
                assert_start_style(&panel, &rows, host && snapshot.start_enabled());
            }
        }
    }
    #[test]
    fn lobby_has_one_dim_full_slot_frame_and_opaque_lower_interiors() {
        let mut panel = synthetic_panel();
        let mut rows = Roster::new(b"Host", 0, std::array::from_fn(|_| b"AI".to_vec()), [0; 6])
            .unwrap()
            .slots()
            .clone();
        rows[1] = Participant {
            kind: Kind::Human,
            token: Some(1),
            name: b"Guest".to_vec(),
            ready: true,
            difficulty: 0,
        };
        for local in [0, 1, 5] {
            for phase in 0..33 {
                let out = surfaces(&panel, &rows, false, local);
                let shapes = &out[0];
                // The green title gradient shares the marker colour; exclude it.
                let title = panel.bounds("TITLE_AREA").unwrap();
                let markers = shapes
                    .vertices
                    .as_chunks::<6>()
                    .0
                    .iter()
                    .filter(|q| q.iter().all(|v| v[3..6] == [0., 1., 0.]))
                    .filter(|q| !(q[0][..2] == title[..2] && q[2][..2] == title[2..]))
                    .collect::<Vec<_>>();
                assert_eq!(markers.len(), usize::from(local != 5));
                if local != 5 {
                    let bounds = panel.bounds(&format!("SELECTP{}", local + 1)).unwrap();
                    assert_eq!(markers[0][0][..2], bounds[..2]);
                    assert_eq!(markers[0][2][..2], bounds[2..]);
                    assert!(bounds[1] < panel.name_bounds(local).unwrap()[1]);
                    assert!(bounds[3] > panel.action_bounds(18 + local).unwrap()[3]);
                    assert_eq!(shapes.alpha[0], 255 - ((phase * 8) & 255) as u8);
                    // The very next primitive dims green with the native player backing.
                    assert_eq!(&shapes.alpha[6..12], &[0xbb; 6]);
                }
                for row in 1..=6 {
                    let b = panel.bounds(&format!("SLOT_{row}BACKING")).unwrap();
                    let at = shapes
                        .vertices
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .position(|q| q[0][..2] == b[..2] && q[2][..2] == b[2..])
                        .unwrap()
                        * 6;
                    assert_eq!(&shapes.alpha[at..at + 6], &[255; 6]);
                    assert_eq!(shapes.vertices[at][3..6], [0., 10. / 255., 75. / 255.]);
                }
                panel.advance_highlight();
            }
            // Restart the pulse to check its exact wrapping alpha each time.
            panel.highlight = ui::LobbyHighlight::default();
        }
    }
    #[test]
    #[ignore = "requires supplied original assets, English language and offscreen graphics"]
    fn original_offline_roster_controls_and_rendered_panels() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let executable = read("OPENMT2001_EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let offsets = read("OPENMT2001_LANGUAGE_OFF");
        let glyphs = read("OPENMT2001_LANGUAGE_BIN");
        let mut at = 0usize;
        let strings = offsets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| {
                let start = at;
                at += u16::from_le_bytes(*b) as usize;
                &glyphs[start..at]
            })
            .collect::<Vec<_>>();
        let installer = openmt2001::fixtures::path("INSTALLER");
        let localized = crate::tooltip::localized_strings(&installer, &strings).unwrap();
        let strings = localized.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let panel = RosterPanel::new(
            &index,
            &archive,
            &installer,
            &strings,
            &executable,
            0xbb000a28,
        )
        .unwrap();
        let roster = panel
            .initial_roster(b"Justin2", 4, [0; 6], |glyphs| {
                glyphs
                    .iter()
                    .map(|b| b.checked_add(32).ok_or("non-English token glyph".into()))
                    .collect()
            })
            .unwrap();
        let handoff = skirmish_setup::Handoff {
            level_id: 300001,
            directory: b"net1".to_vec(),
            map: b"empty.lua".to_vec(),
            objective_kind: 6,
            objective_target: 2000.,
            difficulty: 0,
            session_name: b"Justin2".to_vec(),
        };
        let mut state = State::open(handoff, roster).unwrap();
        assert!(!state.enabled(25));
        assert!(matches!(state.activate(25).unwrap(), Outcome::None));
        assert!(!state.enabled(2));
        assert!(!state.enabled(12));
        assert!(state.enabled(0));
        let center = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
        assert_eq!(
            panel
                .hit(&state, center(panel.action_bounds(2).unwrap()))
                .unwrap(),
            None
        );
        assert_eq!(
            panel
                .hit(&state, center(panel.action_bounds(13).unwrap()))
                .unwrap(),
            Some(13)
        );
        #[cfg(feature = "capture")]
        let renderer = {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            pollster::block_on(Renderer::new(descriptor)).unwrap()
        };
        #[cfg(feature = "capture")]
        let metadata = [strings[1885], strings[1654]]; // Actual labels; host value formatting is a separate boundary.
        #[cfg(feature = "capture")]
        let encode = |bytes: &[u8]| {
            Ok(openmt2001::level_text::ascii(
                std::str::from_utf8(bytes).map_err(|e| e.to_string())?,
            ))
        };
        #[cfg(feature = "capture")]
        {
            let draw = panel
                .draw(&state, &renderer, None, false, metadata, encode, 255)
                .unwrap();
            crate::capture_test::capture_standalone(
                &renderer,
                &draw,
                "frontend/skirmish-roster-empty.png",
            );
        }
        state.activate(13).unwrap();
        assert!(state.enabled(25));
        state.busy = true;
        assert!((0..26).all(|id| !state.enabled(id)));
        assert!(
            !panel
                .hit_name(&state, center(panel.bounds("NAMESLOT_P1").unwrap()))
                .unwrap()
        );
        assert!(matches!(state.activate(25).unwrap(), Outcome::None));
        state.busy = false;
        assert!(state.enabled(2));
        assert_eq!(
            panel
                .hit(&state, center(panel.action_bounds(2).unwrap()))
                .unwrap(),
            Some(2)
        );
        assert_ne!(state.roster.slots()[0].token, state.roster.slots()[1].token);
        state.roster.rename(0, b"").unwrap();
        assert!(matches!(state.activate(25).unwrap(), Outcome::None));
        assert!(state.visible);
        state.roster.rename(0, b"Justin2").unwrap();
        state.activate(18).unwrap();
        assert!(state.roster.slots()[0].ready);
        assert!(state.enabled(25));
        #[cfg(feature = "capture")]
        {
            let draw = panel
                .draw(&state, &renderer, Some(25), false, metadata, encode, 255)
                .unwrap();
            crate::capture_test::capture_standalone(
                &renderer,
                &draw,
                "frontend/skirmish-roster-one-ai.png",
            );
        }
        let Outcome::Start {
            setup,
            participants,
        } = state.activate(25).unwrap()
        else {
            panic!("expected Start")
        };
        assert_eq!(setup.level_id, 300001);
        assert_eq!(participants.len(), 2);
        assert_eq!(participants[0].name, b"Justin2");
        assert_eq!(participants[1].kind, Kind::Ai);
        assert!(participants.iter().all(|p| p.difficulty == 0));
        assert!(!state.visible);
    }
}

//! Private offline setup component. No menu route, roster construction or launch.
use crate::{
    singleplayer::CampaignDescription,
    ui::{self, Surface},
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    level_catalog::{Catalog, Labels, Level},
    mesh::CachedMesh,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    skirmish::{self, Display, Modifier, Options},
    texture::TextureSet,
    ui_mesh::Region,
};
use std::{fs, path::Path};

const PANEL: &str = "gamedata2\\brand_new_panels\\network_hostnew_v5.tm";
#[derive(Clone, Debug, PartialEq)]
pub struct Handoff {
    pub level_id: u32,
    pub directory: Vec<u8>,
    /// Host-resolved original map identity, never an arbitrary browser path.
    pub map: Vec<u8>,
    pub objective_kind: i32,
    pub objective_target: f32,
    pub difficulty: u32,
    pub session_name: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ok,
    Back,
    Minus,
    Plus,
    Difficulty(u32),
    Row(usize),
    MapRow(usize),
    MapScroll { part: usize },
    Name,
    Scroll { description: bool, part: usize },
}
impl Action {
    pub(crate) fn release_button(self) -> bool {
        matches!(self, Self::Ok | Self::Back)
    }
    pub(crate) fn cue_id(self) -> Option<usize> {
        Some(match self {
            Self::Ok => 0,
            Self::Back => 1,
            Self::Minus => 2,
            Self::Plus => 3,
            Self::Difficulty(i) => 4 + i as usize,
            Self::Scroll {
                description,
                part: part @ 0..=1,
            } => 7 + usize::from(description) * 2 + part,
            Self::MapScroll { part: part @ 0..=1 } => 11 + part,
            _ => return None,
        })
    }
}
/// 4a2980 shares these controls between offline and network setup. The
/// action counter (443360) is independent of the radio-entry latch (42f2b0).
#[derive(Default)]
pub(crate) struct Input {
    pub(crate) down: bool,
    pub(crate) point: Option<[f32; 2]>,
    track: Option<Action>,
    button: Option<Action>,
    picker: crate::menu::PickerInput,
}
impl Input {
    pub(crate) fn cancel(&mut self) {
        *self = Self::default();
    }
    pub(crate) fn captured_track(&self) -> bool {
        self.track.is_some()
    }
    pub(crate) fn sample(
        &mut self,
        panel: &SetupPanel,
        state: &mut State,
        point: Option<[f32; 2]>,
        down: bool,
        service: bool,
        initialize: &mut impl FnMut(&Level) -> Result<i32, String>,
    ) -> Result<(), String> {
        let press = down && !self.down;
        self.point = point;
        self.down = down;
        if !down || !state.visible {
            self.cancel();
            return Ok(());
        }
        let target = point.map(|p| panel.hit(state, p)).transpose()?.flatten();
        if self.track.is_none()
            && self
                .picker
                .retain_button(target.is_some_and(Action::release_button), press || service)
        {
            return Ok(());
        }
        if service && !self.picker.captured() && self.track.is_none() {
            self.track = target.filter(|a| {
                matches!(
                    a,
                    Action::Scroll { part: 2, .. } | Action::MapScroll { part: 2 }
                )
            });
        }
        if press && target == Some(Action::Name) {
            state.name_focused = true;
        } // 443aa0 phase 4
        if let Some(track) = self.track {
            if service && let Some(p) = point {
                panel.activate(state, track, p, initialize)?;
            }
            return Ok(());
        }
        use crate::menu::PickerControl;
        let held = target.and_then(|action| {
            let kind = match action {
                Action::Row(_) | Action::MapRow(_) => PickerControl::Row,
                Action::Difficulty(_) => PickerControl::Radio,
                Action::Scroll {
                    description,
                    part: 0..=1,
                } => PickerControl::ScrollArrow(usize::from(description)),
                Action::MapScroll { part: 0..=1 } => PickerControl::ScrollArrow(2),
                a if !a.release_button() && a.cue_id().is_some() => PickerControl::Repeat,
                _ => return None,
            };
            Some(((0, action.cue_id().unwrap_or(20)), kind))
        });
        if self.picker.sample_target(held, service, press).is_some() {
            let action = self.button.or(target).unwrap();
            if held.is_some_and(|(_, kind)| {
                matches!(kind, PickerControl::Repeat | PickerControl::ScrollArrow(_))
            }) && self.button.is_none()
            {
                self.button = Some(action);
            }
            panel.activate(state, action, point.unwrap_or_default(), initialize)?;
        }
        Ok(())
    }
}
#[derive(Debug, PartialEq)]
pub enum Outcome {
    None,
    Back,
    Roster(Handoff),
}
/// Load the selected hub and dispatch SetObjective, as48d740(id,1) does.
/// Return its actual objective kind; do not run the city Level initializer.
pub struct State {
    pub visible: bool,
    pub catalog: Catalog,
    rows: Vec<usize>,
    selected: Option<usize>,
    kind: i32,
    modifier: Modifier,
    name: Vec<u8>,
    map: Option<Vec<u8>>,
    maps: Vec<Vec<u8>>,
    map_labels: Vec<Vec<u8>>,
    map_selected: Option<usize>,
    map_first: usize,
    /// The content has no map picker; `map` is the launch each hub expects.
    hub_maps: bool,
    pub name_focused: bool,
    first: usize,
    description_first: usize,
}
impl State {
    pub fn open(
        mut catalog: Catalog,
        name: &[u8],
        map: Option<Vec<u8>>,
        options: &Options,
        mut initialize: impl FnMut(&Level) -> Result<i32, String>,
    ) -> Result<Self, String> {
        let rows = skirmish::scenario_rows(&catalog);
        catalog.difficulty = 0;
        catalog.selected = None;
        let mut state = Self {
            visible: true,
            catalog,
            rows,
            selected: None,
            kind: 0,
            modifier: Modifier::default(),
            name: name.iter().copied().take_while(|&b| b != 0).collect(),
            map: None,
            maps: vec![],
            map_labels: vec![],
            map_selected: None,
            map_first: 0,
            hub_maps: false,
            name_focused: false,
            first: 0,
            description_first: 0,
        };
        // Compatibility: old callers still supply one resolved identity.
        state.set_map(map);
        if !state.rows.is_empty() {
            state.select(0, options, &mut initialize)?;
        }
        Ok(state)
    }
    pub fn select(
        &mut self,
        row: usize,
        options: &Options,
        initialize: &mut impl FnMut(&Level) -> Result<i32, String>,
    ) -> Result<(), String> {
        let Some(&index) = self.rows.get(row) else {
            return Ok(());
        };
        // Native48d740 selects by associated ID, including first-match behavior.
        let id = self.catalog.levels[index].id();
        let selected = self
            .catalog
            .levels
            .iter()
            .position(|l| !l.single_player() && l.id() == id)
            .ok_or("Skirmish selection disappeared")?;
        let kind = initialize(&self.catalog.levels[selected])?;
        self.catalog.selected = Some(selected);
        self.selected = Some(row);
        self.kind = kind;
        self.modifier.select(options, kind);
        self.description_first = 0;
        Ok(())
    }
    /// Legacy single-map adapter; None/empty means genuinely no selectable map.
    pub fn set_map(&mut self, original_identity: Option<Vec<u8>>) {
        self.maps = original_identity
            .filter(|m| !m.is_empty())
            .into_iter()
            .collect();
        self.map_labels = self.maps.clone();
        self.map_selected = (!self.maps.is_empty()).then_some(0);
        self.map = self.maps.first().cloned();
        self.map_first = 0;
        self.hub_maps = false;
    }
    /// Offer what this content has: its picker's maps, or none to choose when
    /// each level sets its own map (versions before 1.4).
    pub fn offer_maps(
        &mut self,
        catalog: &openmt2001::skirmish_maps::Catalog,
    ) -> Result<(), String> {
        if catalog.hub_owned() {
            self.set_map(None);
            self.map = Some(openmt2001::skirmish_maps::NO_OVERLAY.into());
            self.hub_maps = true;
            return Ok(());
        }
        self.set_maps(
            catalog
                .names()
                .iter()
                .map(|name| name.as_bytes().to_vec())
                .collect(),
            catalog.default_index(),
        )?;
        self.map_labels = (0..catalog.names().len())
            .map(|i| {
                catalog
                    .display_label(i)
                    .unwrap_or_else(|| catalog.names()[i].clone())
                    .into_bytes()
            })
            .collect();
        Ok(())
    }
    /// Host-validated bare basenames in host order; no discovery, sorting or I/O.
    /// Preserve the current identity if retained, otherwise default/first. Invalid
    /// default/empty identity refuses atomically rather than inventing a map.
    pub fn set_maps(&mut self, rows: Vec<Vec<u8>>, default: Option<usize>) -> Result<(), String> {
        if default.is_some_and(|i| i >= rows.len()) || rows.iter().any(Vec::is_empty) {
            return Err("invalid map default or empty map identity".into());
        }
        let selected = self
            .map
            .as_ref()
            .and_then(|m| rows.iter().position(|r| r == m))
            .or(default)
            .or_else(|| (!rows.is_empty()).then_some(0));
        self.map = selected.map(|i| rows[i].clone());
        self.map_labels = rows.clone();
        self.maps = rows;
        self.map_selected = selected;
        self.hub_maps = false;
        // The panel clamps this anchor to its actual viewport capacity. A newly
        // supplied selected row must be visible even if the default is near EOF.
        self.map_first = selected.unwrap_or(0);
        Ok(())
    }
    fn select_map(&mut self, row: usize) {
        if let Some(identity) = self.maps.get(row) {
            self.map = Some(identity.clone());
            self.map_selected = Some(row);
        }
    }
    pub fn text(&mut self, text: &str) {
        if !self.visible || !self.name_focused {
            return;
        }
        for b in text.chars().filter_map(openmt2001::code_page::windows_1252) {
            if self.name.len() >= 16 {
                break;
            }
            self.name.push(b);
        }
    }
    pub(crate) fn session_name(&self) -> &[u8] {
        &self.name
    }
    /// Programmatic fills (443f30) retain the full default, independently of
    /// the editor's sixteen-byte typing limit. Launch names are at most 31 bytes.
    pub(crate) fn set_session_name(&mut self, name: &[u8]) {
        self.name = name.iter().copied().take_while(|&b| b != 0).collect();
    }
    pub fn backspace(&mut self) {
        if self.visible && self.name_focused {
            self.name.pop();
        }
    }
    /// The map a confirmed setup launches: the selected row, or the hub's own
    /// map on content that has no rows to select.
    fn ready_map(&self) -> Option<&Vec<u8>> {
        let map = self.map.as_ref().filter(|m| !m.is_empty())?;
        let selected = self.map_selected.and_then(|i| self.maps.get(i));
        (self.hub_maps || selected == Some(map)).then_some(map)
    }
    fn map_ready(&self) -> bool {
        self.ready_map().is_some()
    }
    #[cfg(test)]
    pub(crate) fn held_scroll_test_positions(&self) -> [usize; 3] {
        [self.first, self.description_first, self.map_first]
    }
    pub fn confirm(&mut self) -> Outcome {
        if !self.visible {
            return Outcome::None;
        }
        let Some(level) = self.catalog.selected_level() else {
            return Outcome::None;
        };
        // Native refuses the empty string, not whitespace. Missing map is a
        // modern host boundary, except on content that has no map picker.
        let Some(map) = self.ready_map() else {
            return Outcome::None;
        };
        if self.name.is_empty() {
            return Outcome::None;
        }
        let request = Handoff {
            level_id: level.id(),
            directory: level.directory().to_vec(),
            map: map.clone(),
            objective_kind: self.kind,
            objective_target: self.modifier.target(),
            difficulty: self.catalog.difficulty,
            session_name: self.name.clone(),
        };
        Outcome::Roster(request)
    }
    pub fn activate(
        &mut self,
        action: Action,
        options: &Options,
        initialize: &mut impl FnMut(&Level) -> Result<i32, String>,
    ) -> Result<Outcome, String> {
        if !self.visible {
            return Ok(Outcome::None);
        }
        if action == Action::Ok && !self.map_ready() {
            return Ok(Outcome::None);
        }
        self.name_focused = action == Action::Name;
        match action {
            Action::Ok => return Ok(self.confirm()),
            Action::Back => {
                self.visible = false;
                return Ok(Outcome::Back);
            }
            Action::Minus | Action::Plus if self.modifier.controls_visible() => {
                self.modifier.adjust(options, action == Action::Plus)
            }
            Action::Difficulty(d) if d < 3 => self.catalog.difficulty = d,
            Action::Row(row) => self.select(row, options, initialize)?,
            Action::MapRow(row) => self.select_map(row),
            _ => (),
        }
        Ok(Outcome::None)
    }
}
struct Typeface {
    pages: Vec<Surface>,
    tab: Vec<u8>,
}
pub struct SetupPanel {
    pub ui_tick: u32,
    headings: [usize; 2],
    base: Vec<Surface>,
    regions: Vec<Region>,
    generic: Vec<Surface>,
    fonts: Vec<Typeface>,
    strings: Vec<Vec<u8>>,
    options: Options,
    /// Native global5362c0 is a runtime theme color, supplied by the host.
    backing: u32,
}
/// Shown in place of the map list on content without a map picker.
const HUB_MAPS_NOTE: [&[u8]; 2] = [b"No map choice here:", b"the level sets the map."];
fn inside(b: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}
fn moved(value: usize, delta: i32, max: usize) -> usize {
    (value as i64 + i64::from(delta)).clamp(0, max as i64) as usize
}
impl SetupPanel {
    pub(crate) fn apply_board_language(&mut self, strings: &[Vec<u8>]) -> Result<(), String> {
        let rows = strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        self.strings = rows
            .iter()
            .map(|row| crate::scenarios::currency_text(row, &rows))
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn inert(options: Options) -> Self {
        Self {
            base: vec![],
            regions: vec![],
            generic: vec![],
            fonts: vec![],
            strings: vec![],
            options,
            headings: [2226, 2228],
            backing: 0,
            ui_tick: 0,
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
        let image = PeImage::parse(executable)?;
        Self::new_with_image(index, archive, installer, strings, &image, backing)
    }

    pub fn new_with_image(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &PeImage<'_>,
        backing: u32,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing Skirmish asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("Skirmish asset range".into())
        };
        let mesh = CachedMesh::parse(payload(PANEL)?)?;
        let regions = openmt2001::ui_mesh::regions(&mesh, 0)?;
        let art = [
            "BLUE_TRIM",
            "BORDER01",
            "BORDER02",
            "BACKING",
            "BORDER03",
            "BORDER04",
            "BORDER05",
            "BACKING3",
        ];
        let parts = art
            .iter()
            .map(|name| {
                regions
                    .iter()
                    .find(|r| r.name == format!("NETWORK_HOST_{name}"))
                    .map(|r| r.part)
                    .ok_or_else(|| format!("missing host art {name}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (base, _) = ui::panel_base(index, archive, PANEL, &parts)?;
        let texture = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let fonts = [
            (1, "tahoma12bldnoantip.tab"),
            (2, "tahoma11noantip.tab"),
            (3, "tahoma10bldnoantip.tab"),
            (4, "coppgoth23p.tab"),
        ]
        .into_iter()
        .map(|(id, name)| {
            Ok(Typeface {
                pages: texture
                    .textures
                    .get(id * 2..id * 2 + 2)
                    .ok_or("missing font pages")?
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
            headings: [2226, 2228],
            base,
            regions,
            generic,
            fonts,
            strings: strings
                .iter()
                .map(|s| crate::scenarios::currency_text(s, strings))
                .collect::<Result<_, _>>()?,
            options: Options::from_pe(image)?,
            backing,
            ui_tick: 0,
        };
        for name in [
            "TITLE_AREA",
            "SESS_TITLE_AREA",
            "SESS_INFO_TITLE",
            "BACKING2",
            "LABEL1",
            "LABEL2",
            "LABEL4",
            "LABEL7",
            "INFO1",
            "INFO4",
            "INFO7",
            "SESS_LIST",
            "OK_BUTTON",
            "BACK_BUTTON",
            "MOD01_MINUS",
            "MOD01_PLUS",
            "TOGGLE1",
            "TOGGLE2",
            "TOGGLE3",
            "EASY_LABEL",
            "MEDIUM_LABEL",
            "HARD_LABEL",
            "EASY_CUP",
            "MEDIUM_CUP",
            "HARD_CUP",
        ] {
            panel.bounds(name)?;
        }
        Ok(panel)
    }
    pub fn keyboard_activate(
        &self,
        state: &mut State,
        action: Action,
        initialize: &mut impl FnMut(&Level) -> Result<i32, String>,
    ) -> Result<Outcome, String> {
        let outcome = state.activate(action, &self.options, initialize)?;
        if let Action::Row(row) = action {
            let capacity = self.capacity(false)?.max(1);
            if row < state.first {
                state.first = row;
            }
            if row >= state.first + capacity {
                state.first = row + 1 - capacity;
            }
        }
        if let Action::MapRow(row) = action {
            if row < state.maps.len() {
                let capacity = self.map_capacity()?.max(1);
                let first = self.map_first(state)?;
                state.map_first = if row < first {
                    row
                } else if row >= first + capacity {
                    row + 1 - capacity
                } else {
                    first
                };
            }
        }
        Ok(outcome)
    }
    pub fn network_mode(&mut self) {
        self.headings = [1683, 1692]; // Network Game / New Network Session.
    }
    pub fn options(&self) -> &Options {
        &self.options
    }
    fn bounds(&self, name: &str) -> Result<[f32; 4], String> {
        self.regions
            .iter()
            .find(|r| r.name == format!("NETWORK_HOST_{name}"))
            .map(|r| r.bounds)
            .ok_or_else(|| format!("missing host region {name}"))
    }
    fn label(&self, id: usize) -> Result<&[u8], String> {
        self.strings
            .get(id)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("missing host label {id}"))
    }
    fn encoded(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let map = self
            .strings
            .first()
            .ok_or("missing active language mapping")?;
        openmt2001::prompt_format::map_text(bytes, map).ok_or("unmapped setup text".into())
    }
    fn record_text(&self, level: &Level, title: bool) -> Result<Vec<u8>, String> {
        match level.labels() {
            Labels::Localized {
                title: t,
                description: d,
            } => Ok(self.label(if title { t } else { d } as usize)?.to_vec()),
            Labels::Literal {
                title: t,
                description: d,
            } => self.encoded(if title { &t } else { &d }),
        }
    }
    fn viewport(&self, description: bool) -> Result<[f32; 4], String> {
        let mut b = self.bounds(if description { "INFO7" } else { "SESS_LIST" })?;
        if !description {
            b[3] -= 130.;
        } // native conditions/map split
        b[2] -= 16.; // existing original generic vertical scrollbar width
        Ok(b)
    }
    fn map_title(&self) -> Result<[f32; 4], String> {
        let mut b = self.bounds("SESS_TITLE_AREA")?;
        b[1] += 241.;
        b[3] += 241.;
        Ok(b)
    }
    fn map_viewport(&self) -> Result<[f32; 4], String> {
        let mut b = self.map_title()?;
        b[1] += 25.;
        b[3] += 105.;
        b[2] -= 16.;
        Ok(b)
    }
    fn list_layout(&self, bounds: [f32; 4]) -> Result<openmt2001::frontend_list::Layout, String> {
        // 4a2980 configures the condition and map primary payloads at (0,0,3).
        openmt2001::frontend_list::Layout::from_font_with_insets(
            bounds,
            &self.fonts[1].tab,
            [0., 3.],
        )
    }
    fn map_capacity(&self) -> Result<usize, String> {
        Ok(self.list_layout(self.map_viewport()?)?.visible_rows())
    }
    fn map_limit(&self, state: &State) -> Result<usize, String> {
        Ok(state.maps.len().saturating_sub(self.map_capacity()?))
    }
    fn map_first(&self, state: &State) -> Result<usize, String> {
        Ok(state.map_first.min(self.map_limit(state)?))
    }
    fn map_slider(&self) -> Result<[f32; 4], String> {
        let b = self.map_viewport()?;
        Ok([b[2], b[1], b[2] + 16., b[3]])
    }
    fn description(&self, state: &State) -> Result<CampaignDescription, String> {
        let text = state
            .catalog
            .selected_level()
            .map(|level| self.record_text(level, false))
            .transpose()?
            .unwrap_or_default();
        // INFO7 is a rich-text child, like the campaign's Info8, not a LIST BOX.
        // Pass the full mesh bounds: the shared layout reserves the scrollbar.
        CampaignDescription::new(&self.fonts[1].tab, &text, self.bounds("INFO7")?)
    }
    fn capacity(&self, description: bool) -> Result<usize, String> {
        if description {
            return Ok(
                CampaignDescription::new(&self.fonts[1].tab, &[], self.bounds("INFO7")?)?
                    .capacity(),
            );
        }
        Ok(self.list_layout(self.viewport(false)?)?.visible_rows())
    }
    fn limit(&self, state: &State, description: bool) -> Result<usize, String> {
        if description {
            return Ok(self.description(state)?.limit());
        }
        Ok(state.rows.len().saturating_sub(self.capacity(false)?))
    }
    pub fn scroll(&self, state: &mut State, point: [f32; 2], delta: i32) -> Result<(), String> {
        if !state.visible {
            return Ok(());
        }
        for description in [false, true] {
            if inside(
                {
                    let mut b = self.viewport(description)?;
                    b[2] += 16.;
                    b
                },
                point,
            ) {
                let maximum = self.limit(state, description)?;
                let value = if description {
                    &mut state.description_first
                } else {
                    &mut state.first
                };
                *value = moved(*value, delta, maximum);
            }
        }
        let mut b = self.map_viewport()?;
        b[2] += 16.;
        if inside(b, point) {
            state.map_first = moved(self.map_first(state)?, delta, self.map_limit(state)?);
        }
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn held_track_test_points(&self) -> [[f32; 2]; 3] {
        [
            self.slider(false).unwrap(),
            self.slider(true).unwrap(),
            self.map_slider().unwrap(),
        ]
        .map(|b| {
            let t = ui::slider_track(b, true);
            [(t[0] + t[2]) / 2., (t[1] + t[3]) / 2.]
        })
    }
    fn slider(&self, description: bool) -> Result<[f32; 4], String> {
        let b = self.viewport(description)?;
        Ok([b[2], b[1], b[2] + 16., b[3]])
    }
    pub fn hit(&self, state: &State, point: [f32; 2]) -> Result<Option<Action>, String> {
        if !state.visible {
            return Ok(None);
        }
        for (name, action) in [
            ("OK_BUTTON", Action::Ok),
            ("BACK_BUTTON", Action::Back),
            ("INFO1", Action::Name),
            ("TOGGLE1", Action::Difficulty(0)),
            ("TOGGLE2", Action::Difficulty(1)),
            ("TOGGLE3", Action::Difficulty(2)),
        ] {
            if action == Action::Ok && !state.map_ready() {
                continue;
            }
            if inside(self.bounds(name)?, point) {
                return Ok(Some(action));
            }
        }
        if state.modifier.controls_visible() {
            for (name, action) in [("MOD01_MINUS", Action::Minus), ("MOD01_PLUS", Action::Plus)] {
                if inside(self.bounds(name)?, point) {
                    return Ok(Some(action));
                }
            }
        }
        for description in [false, true] {
            if self.limit(state, description)? > 0 {
                let b = self.slider(description)?;
                for (part, bounds) in ui::slider_arrows(b, true)
                    .into_iter()
                    .chain([ui::slider_track(b, true)])
                    .enumerate()
                {
                    if inside(bounds, point) {
                        return Ok(Some(Action::Scroll { description, part }));
                    }
                }
            }
        }
        if self.map_limit(state)? > 0 {
            let b = self.map_slider()?;
            for (part, bounds) in ui::slider_arrows(b, true)
                .into_iter()
                .chain([ui::slider_track(b, true)])
                .enumerate()
            {
                if inside(bounds, point) {
                    return Ok(Some(Action::MapScroll { part }));
                }
            }
        }
        if let Some(row) = self.list_layout(self.map_viewport()?)?.hit(
            point,
            self.map_first(state)?,
            state.maps.len(),
        ) {
            return Ok(Some(Action::MapRow(row)));
        }
        if let Some(row) =
            self.list_layout(self.viewport(false)?)?
                .hit(point, state.first, state.rows.len())
        {
            return Ok(Some(Action::Row(row)));
        }
        Ok(None)
    }
    pub fn activate(
        &self,
        state: &mut State,
        action: Action,
        point: [f32; 2],
        initialize: &mut impl FnMut(&Level) -> Result<i32, String>,
    ) -> Result<Outcome, String> {
        if !state.visible {
            return Ok(Outcome::None);
        }
        if let Action::MapScroll { part } = action {
            let max = self.map_limit(state)?;
            let b = self.map_slider()?;
            let first = self.map_first(state)?;
            state.map_first = match part {
                0 => moved(first, -1, max),
                1 => moved(first, 1, max),
                2 => ui::slider_selection(ui::slider_track(b, true), point[1], max as i32, true)
                    as usize,
                _ => first,
            };
            return Ok(Outcome::None);
        }
        if let Action::Scroll { description, part } = action {
            let max = self.limit(state, description)?;
            let b = self.slider(description)?;
            let value = if description {
                &mut state.description_first
            } else {
                &mut state.first
            };
            *value = match part {
                0 => moved(*value, -1, max),
                1 => moved(*value, 1, max),
                2 => ui::slider_selection(ui::slider_track(b, true), point[1], max as i32, true)
                    as usize,
                _ => *value,
            };
            return Ok(Outcome::None);
        }
        state.activate(action, &self.options, initialize)
    }
    fn image(&self, out: &mut Vec<Surface>, id: usize, b: [f32; 4]) -> Result<(), String> {
        let mut s = self
            .generic
            .get(id)
            .ok_or("Skirmish generic texture")?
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
    fn section_header(&self, pages: &mut [Surface], id: usize, name: &str) -> Result<(), String> {
        ui::section_header(
            pages,
            &self.fonts[0].tab,
            self.label(id)?,
            self.bounds(name)?,
        )
    }
    fn surfaces(
        &self,
        state: &State,
        pointer: Option<[f32; 2]>,
        pressed: bool,
        keyboard: Option<Action>,
    ) -> Result<Vec<Surface>, String> {
        let mut out = if state.visible {
            self.base.clone()
        } else {
            vec![]
        };
        if state.visible {
            let selected = keyboard.or(pointer.map(|p| self.hit(state, p)).transpose()?.flatten());
            let mut shapes = Surface::solid();
            let mut images = vec![];
            let mut pages = self
                .fonts
                .iter()
                .map(|f| f.pages.clone())
                .collect::<Vec<_>>();
            for name in ["BACKING2", "INFO7"] {
                shapes.rect(self.bounds(name)?, [self.backing; 4]);
            }
            shapes.rect(
                self.map_title()?,
                [0xff909090, 0xff909090, 0x7f909090, 0x7f909090],
            );
            let mut conditions = self.viewport(false)?;
            conditions[2] += 16.;
            shapes.rect(conditions, [self.backing; 4]);
            // Native draw's lower backing uses the original list extent,
            // distinct from the inner map row viewport synthesized from title.
            let mut map_backing = self.bounds("SESS_LIST")?;
            map_backing[1] += 241.;
            shapes.rect(map_backing, [self.backing; 4]);
            ui::text_widget_style9(
                &mut pages[0],
                &self.fonts[0].tab,
                self.label(2237)?,
                self.map_title()?,
                0xffffffff,
            )?;
            for name in ["SESS_TITLE_AREA", "SESS_INFO_TITLE"] {
                shapes.rect(
                    self.bounds(name)?,
                    [0xff909090, 0xff909090, 0x7f909090, 0x7f909090],
                );
            }
            shapes.rect(
                self.bounds("TITLE_AREA")?,
                [0xff00ff00, 0xff00ff00, 0x8000ff00, 0x8000ff00],
            );
            for name in ["LABEL1", "LABEL2", "LABEL4", "LABEL7"] {
                shapes.rect(self.bounds(name)?, [0xff01762f; 4]);
            }
            for name in ["INFO1", "INFO4"] {
                shapes.rect(self.bounds(name)?, [0xff1b254b; 4]);
            }
            for (font, name, id) in [
                (3, "TITLE_AREA", self.headings[0]),
                (0, "SESS_TITLE_AREA", self.headings[1]),
            ] {
                ui::text_widget_style9(
                    &mut pages[font],
                    &self.fonts[font].tab,
                    self.label(id)?,
                    self.bounds(name)?,
                    0xffffffff,
                )?;
            }
            // 4a3244..4a326b apply palette16 to these section captions.
            for (name, id) in [("LABEL1", 1880), ("LABEL2", 1879), ("LABEL7", 1883)] {
                self.section_header(&mut pages[0], id, name)?;
            }
            if let Some(level) = state.catalog.selected_level() {
                ui::text_widget_style9(
                    &mut pages[0],
                    &self.fonts[0].tab,
                    &self.record_text(level, true)?,
                    self.bounds("SESS_INFO_TITLE")?,
                    0xffffffff,
                )?;
            }
            ui::text_entry_style0(
                &mut pages[2],
                &mut shapes,
                &self.fonts[2].tab,
                &self.encoded(&state.name)?,
                self.bounds("INFO1")?,
                state.name_focused,
                self.ui_tick,
            )?;
            for (i, name) in ["EASY", "MEDIUM", "HARD"].iter().enumerate() {
                self.image(&mut images, 293 + i, self.bounds(&format!("{name}_CUP"))?)?;
                self.image(
                    &mut images,
                    if state.catalog.difficulty == i as u32 {
                        174
                    } else {
                        175
                    },
                    self.bounds(&format!("TOGGLE{}", i + 1))?,
                )?;
                ui::text_widget_style3(
                    &mut pages[0],
                    &self.fonts[0].tab,
                    self.label(1876 - i)?,
                    self.bounds(&format!("{name}_LABEL"))?,
                    0xffffffff,
                )?;
            }
            if let Some(label) = state.modifier.label(&self.options) {
                self.section_header(&mut pages[0], label as usize, "LABEL4")?;
            }
            let value = match state.modifier.display(&self.options) {
                Display::Hidden => vec![],
                Display::Integer(n) => self.encoded(n.to_string().as_bytes())?,
                Display::Currency(n) => ui::integer_money(
                    n as i32,
                    self.label(2243)?,
                    self.label(2244)?.first() != Some(&0x4c),
                ),
            };
            ui::text_widget_style9(
                &mut pages[0],
                &self.fonts[0].tab,
                &value,
                self.bounds("INFO4")?,
                0xffffffff,
            )?;
            if state.modifier.controls_visible() {
                for (name, action, id) in [
                    ("MOD01_MINUS", Action::Minus, 118),
                    ("MOD01_PLUS", Action::Plus, 122),
                ] {
                    self.image(
                        &mut images,
                        id + if selected == Some(action) {
                            if pressed { 2 } else { 1 }
                        } else {
                            0
                        },
                        self.bounds(name)?,
                    )?;
                }
            }
            let tab = &self.fonts[1].tab;
            for description in [false, true] {
                let first = if description {
                    state.description_first
                } else {
                    state.first
                };
                if description {
                    self.description(state)?.paint(&mut pages[1], tab, first)?;
                } else {
                    let layout = self.list_layout(self.viewport(false)?)?;
                    for (i, &level) in state
                        .rows
                        .iter()
                        .enumerate()
                        .skip(first)
                        .take(layout.visible_rows())
                    {
                        ui::list_highlight(
                            &mut shapes,
                            layout,
                            i - first,
                            state.selected == Some(i),
                            selected == Some(Action::Row(i)),
                            self.ui_tick,
                        );
                        ui::list_text(
                            &mut pages[1],
                            tab,
                            &self.record_text(&state.catalog.levels[level], true)?,
                            layout,
                            i - first,
                        )?;
                    }
                }
                let maximum = self.limit(state, description)?;
                ui::Slider {bounds:self.slider(description)?,vertical:true,value:first as f32,
                    range:[0.,maximum as f32],pointer,pressed:if pressed && matches!(selected,Some(Action::Scroll {description:d,..}) if d==description) {pointer}else{None}}
                    .paint(&mut shapes,&mut images,&self.generic);
            }
            let layout = self.list_layout(self.map_viewport()?)?;
            let first = self.map_first(state)?;
            for (i, identity) in state
                .maps
                .iter()
                .enumerate()
                .skip(first)
                .take(self.map_capacity()?)
            {
                ui::list_highlight(
                    &mut shapes,
                    layout,
                    i - first,
                    state.map_selected == Some(i),
                    selected == Some(Action::MapRow(i)),
                    self.ui_tick,
                );
                let label = state
                    .map_labels
                    .get(i)
                    .map_or(identity.as_slice(), Vec::as_slice);
                ui::list_text(&mut pages[1], tab, &self.encoded(label)?, layout, i - first)?;
            }
            if state.hub_maps {
                for (row, line) in HUB_MAPS_NOTE.iter().enumerate() {
                    ui::list_text(&mut pages[1], tab, &self.encoded(line)?, layout, row)?;
                }
            }
            let maximum = self.map_limit(state)?;
            ui::Slider {
                bounds: self.map_slider()?,
                vertical: true,
                value: first as f32,
                range: [0., maximum as f32],
                pointer,
                pressed: if pressed && matches!(selected, Some(Action::MapScroll { .. })) {
                    pointer
                } else {
                    None
                },
            }
            .paint(&mut shapes, &mut images, &self.generic);
            for (name, action, id, color) in [
                ("OK_BUTTON", Action::Ok, 1435, [80, 148, 34]),
                ("BACK_BUTTON", Action::Back, 1439, [175, 6, 6]),
            ] {
                let b = self.bounds(name)?;
                let disabled = action == Action::Ok && !state.map_ready();
                ui::button(
                    &mut shapes,
                    b,
                    color,
                    selected == Some(action),
                    pressed && selected == Some(action),
                    disabled,
                )?;
                ui::text_widget_style9(
                    &mut pages[0],
                    &self.fonts[0].tab,
                    self.label(id)?,
                    b,
                    if disabled { 0xff909090 } else { 0xffffffff },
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
    pub fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        pointer: Option<[f32; 2]>,
        pressed: bool,
        keyboard: Option<Action>,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        let mut out = self.surfaces(state, pointer, pressed, keyboard)?;
        let model_count = if state.visible { self.base.len() } else { 0 };
        crate::modal_frame::set_alpha(&mut out[..model_count], panel_alpha);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::level_text::ascii;
    #[test]
    fn description_uses_rich_text_width_pitch_and_scroll_capacity() {
        let mut tab = vec![0; 4 + 96 * 44];
        tab[..4].copy_from_slice(&96u32.to_le_bytes());
        for glyph in 0..96 {
            let at = 4 + glyph * 44;
            tab[at + 32..at + 36].copy_from_slice(&5i32.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&10i32.to_le_bytes());
        }
        // INFO7-style full box width40 reserves the16-unit strip and two
        // three-unit insets. Gap -1 fits one two-letter word per line.
        let layout =
            CampaignDescription::new(&tab, &ascii("AA BB CC DD"), [10., 20., 50., 44.]).unwrap();
        assert_eq!(
            layout.rows().collect::<Vec<_>>(),
            [ascii("AA"), ascii("BB"), ascii("CC"), ascii("DD")]
        );
        assert_eq!(layout.capacity(), 2); // rich-text pitch12, not W height10
        assert_eq!(layout.limit(), 2);
        let mut pages = vec![Surface::solid(), Surface::solid()];
        layout.paint(&mut pages, &tab, 0).unwrap();
        let quads = pages[0]
            .vertices
            .as_chunks::<6>()
            .0
            .iter()
            .collect::<Vec<_>>();
        assert_eq!(quads.len(), 4); // only two visible lines
        assert_eq!(quads[0][0][0], 14.5); // left + inset3 + style0 inset2 - half pixel
        assert_eq!(quads[2][2][1] - quads[0][2][1], 12.);
        let mut pages = vec![Surface::solid(), Surface::solid()];
        layout.paint(&mut pages, &tab, layout.limit()).unwrap();
        assert_eq!(pages[0].vertices.len(), 24);
    }

    fn daily_profit() -> (SetupPanel, State) {
        let panel = original_panel();
        let (options, catalog) = original();
        let row = skirmish::scenario_rows(&catalog)
            .iter()
            .position(|&i| catalog.levels[i].id() == 300000)
            .unwrap();
        let mut state = State::open(
            catalog,
            b"Justin2",
            Some(b"empty.lua".to_vec()),
            &options,
            |_| Ok(3),
        )
        .unwrap();
        state.select(row, &options, &mut |_| Ok(3)).unwrap();
        (panel, state)
    }

    #[test]
    #[ignore = "requires original archive, installer fonts, language, PE and scripts"]
    fn original_daily_profit_description_wrap_and_objective_font() {
        let (panel, state) = daily_profit();
        let layout = panel.description(&state).unwrap();
        // The player's own objective description wraps into seven rows.
        let rows = layout.rows().collect::<Vec<_>>();
        assert_eq!(
            rows.iter().map(|row| row.len()).collect::<Vec<_>>(),
            [35, 39, 36, 39, 35, 31, 17]
        );
        assert_eq!(rows.join(&0), panel.label(1991).unwrap());
        assert_eq!(panel.limit(&state, true).unwrap(), 0);
        // Check the actual panel surface builder, including the objective font.
        let surfaces = panel.surfaces(&state, None, false, None).unwrap();
        let value_bounds = panel.bounds("INFO4").unwrap();
        let expected_value = ui::integer_money(10000, panel.label(2243).unwrap(), false);
        let mut expected_pages = panel.fonts[0].pages.clone();
        ui::text_widget_style9(
            &mut expected_pages,
            &panel.fonts[0].tab,
            &expected_value,
            value_bounds,
            0xffffffff,
        )
        .unwrap();
        let expected_vertices = expected_pages
            .iter()
            .flat_map(|p| &p.vertices)
            .copied()
            .collect::<Vec<_>>();
        let actual = surfaces
            .iter()
            .filter(|surface| {
                panel.fonts[0].pages.iter().any(|font| {
                    surface.width == font.width
                        && surface.height == font.height
                        && surface.pixels == font.pixels
                })
            })
            .flat_map(|p| p.vertices.as_chunks::<6>().0.iter())
            .filter(|q| {
                q.iter().all(|v| {
                    v[0] >= value_bounds[0]
                        && v[0] <= value_bounds[2]
                        && v[1] >= value_bounds[1]
                        && v[1] <= value_bounds[3]
                })
            })
            .filter(|q| q.iter().all(|v| v[3..6] == [1., 1., 1.]))
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(actual, expected_vertices);
        let mut pages = panel.fonts[1].pages.clone();
        layout.paint(&mut pages, &panel.fonts[1].tab, 0).unwrap();
        // Inspect the first glyph of every line in the production paint path.
        let ys = pages
            .iter()
            .flat_map(|p| p.vertices.as_chunks::<6>().0.iter())
            .filter(|q| q[0][0] == panel.bounds("INFO7").unwrap()[0].trunc() + 4.5)
            .map(|q| q[2][1])
            .collect::<Vec<_>>();
        let expected_ys = rows
            .iter()
            .enumerate()
            .map(|(line, text)| {
                let at = 4 + usize::from(text[0]) * 44 + 40;
                let baseline =
                    i32::from_le_bytes(panel.fonts[1].tab[at..at + 4].try_into().unwrap());
                (panel.bounds("INFO7").unwrap()[1] + 3.).trunc()
                    + line as f32 * 12.
                    + baseline as f32
                    - 0.5
            })
            .collect::<Vec<_>>();
        assert_eq!(ys, expected_ys);
        println!(
            "Daily Profit: 7 lines, 12 game units (19.2 px at 1024x768) pitch; first-glyph y coordinates {ys:?}"
        );
    }

    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires original assets, offscreen GPU and capture scratch"]
    fn capture_daily_profit_setup() {
        let (panel, state) = daily_profit();
        let output =
            openmt2001::fixtures::scratch("SKIRMISH_CAPTURE").join("daily-profit-setup.png");
        let renderer = pollster::block_on(Renderer::new(
            wgpu::InstanceDescriptor::new_without_display_handle(),
        ))
        .unwrap();
        let prepared = panel
            .draw(&state, &renderer, None, false, None, 255)
            .unwrap();
        crate::capture_test::capture_standalone(&renderer, &prepared, output.to_str().unwrap());
        println!("Captured {}", output.display());
    }

    fn original() -> (Options, Catalog) {
        let exe = fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let scripts = openmt2001::fixtures::path("SCRIPTS");
        (
            Options::from_pe(&image).unwrap(),
            crate::campaign_store::load_catalog(&image, Path::new(&scripts)).unwrap(),
        )
    }
    #[test]
    #[ignore = "player-supplied original PE and scripts; integration setup required"]
    fn original_catalog_setup_handoff_and_refusals() {
        let (options, catalog) = original();
        let rows = skirmish::scenario_rows(&catalog);
        assert!(!rows.is_empty());
        assert!(rows.windows(2).all(|w| w[0] < w[1]));
        assert!(rows.iter().all(|&i| !catalog.levels[i].single_player()));
        let net1 = rows
            .iter()
            .position(|&i| catalog.levels[i].id() == 300001)
            .expect("supplied NET1");
        let map = b"empty.lua".to_vec();
        let mut state =
            State::open(catalog, b"Justin2", Some(map.clone()), &options, |_| Ok(6)).unwrap();
        state.select(net1, &options, &mut |_| Ok(6)).unwrap();
        assert_eq!(state.catalog.selected_level().unwrap().directory(), b"net1");
        assert_eq!(state.catalog.difficulty, 0);
        let rule = options.rules().iter().find(|r| r.kind == 6).unwrap();
        assert_eq!(
            state.modifier.value(),
            rule.initial.clamp(rule.minimum, rule.maximum)
        );
        state
            .activate(Action::Plus, &options, &mut |_| Ok(6))
            .unwrap();
        assert_eq!(state.modifier.value(), rule.initial + rule.step);
        state
            .activate(Action::Difficulty(2), &options, &mut |_| Ok(6))
            .unwrap();
        state.name.clear();
        assert_eq!(state.confirm(), Outcome::None);
        state.name_focused = true;
        state.text("A1234567890123456789");
        assert_eq!(state.name.len(), 16);
        state.backspace();
        assert_eq!(state.name.len(), 15);
        state.set_map(None);
        assert_eq!(state.confirm(), Outcome::None);
        state.set_map(Some(map.clone()));
        let Outcome::Roster(request) = state.confirm() else {
            panic!("expected roster handoff")
        };
        assert_eq!(request.level_id, 300001);
        assert_eq!(request.directory, b"net1");
        assert_eq!(request.map, map);
        assert_eq!(request.difficulty, 2);
        assert_eq!(request.objective_kind, 6);
        assert_eq!(request.objective_target, (rule.initial + rule.step) as f32);
        assert!(state.visible); // Route hides setup only after roster construction commits.
        let mut empty = State::open(
            Catalog::default(),
            b" ",
            Some(b"empty.lua".to_vec()),
            &options,
            |_| panic!("empty list must not initialize"),
        )
        .unwrap();
        assert_eq!(empty.confirm(), Outcome::None);
        assert_eq!(
            empty
                .activate(Action::Back, &options, &mut |_| Ok(0))
                .unwrap(),
            Outcome::Back
        );
    }
    fn original_panel() -> SetupPanel {
        let read = |name| fs::read(openmt2001::fixtures::path(name)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let offsets = read("OPENMT2001_LANGUAGE_OFF");
        let glyphs = read("OPENMT2001_LANGUAGE_BIN");
        let mut at = 0;
        let strings = offsets
            .chunks_exact(2)
            .map(|b| {
                let start = at;
                at += u16::from_le_bytes(b.try_into().unwrap()) as usize;
                &glyphs[start..at]
            })
            .collect::<Vec<_>>();
        let installer = openmt2001::fixtures::path("INSTALLER");
        let localized = crate::tooltip::localized_strings(&installer, &strings).unwrap();
        let strings = localized.iter().map(Vec::as_slice).collect::<Vec<_>>();
        assert_eq!(strings[2243], openmt2001::level_text::ascii("$"));
        SetupPanel::new(
            &index,
            &archive,
            Path::new(&openmt2001::fixtures::path("INSTALLER")),
            &strings,
            &read("OPENMT2001_EXE"),
            0xbb000a28,
        )
        .unwrap()
    }
    #[test]
    #[ignore = "player-supplied original archive, installer, PE, language and scripts"]
    fn original_v5_regions_labels_and_scroll_geometry() {
        let panel = original_panel();
        assert_eq!(panel.bounds("TITLE_AREA").unwrap(), [25., 25., 615., 56.]);
        assert_eq!(
            panel.bounds("TOGGLE1").unwrap()[2] - panel.bounds("TOGGLE1").unwrap()[0],
            16.
        );
        let language = openmt2001::packed_language::PackedLanguage::load(
            &openmt2001::fixtures::path("LANGUAGE").join("tycoon"),
        )
        .unwrap();
        let title = language.row(2226).unwrap();
        assert!(!title.is_empty());
        assert_eq!(panel.label(2226).unwrap(), title);
        let (options, catalog) = original();
        let mut state = State::open(
            catalog,
            b"Justin2",
            Some(b"empty.lua".to_vec()),
            &options,
            |_| Ok(3),
        )
        .unwrap();
        for &i in &state.rows {
            assert!(
                !panel
                    .record_text(&state.catalog.levels[i], true)
                    .unwrap()
                    .is_empty()
            );
            assert!(
                !panel
                    .record_text(&state.catalog.levels[i], false)
                    .unwrap()
                    .is_empty()
            );
        }
        assert!(panel.capacity(false).unwrap() >= state.rows.len());
        // Native dynamic rectangles derive from existing v5 regions, never INFO3/MOD02.
        let original_list = panel.bounds("SESS_LIST").unwrap();
        assert_eq!(
            panel.viewport(false).unwrap(),
            [
                original_list[0],
                original_list[1],
                original_list[2] - 16.,
                original_list[3] - 130.
            ]
        );
        let mut title = panel.bounds("SESS_TITLE_AREA").unwrap();
        title[1] += 241.;
        title[3] += 241.;
        assert_eq!(panel.map_title().unwrap(), title);
        assert_eq!(
            panel.map_viewport().unwrap(),
            [title[0], title[1] + 25., title[2] - 16., title[3] + 105.]
        );
        assert!(!panel.label(2237).unwrap().is_empty());
        assert!(panel.bounds("INFO3").is_err());
        assert!(panel.bounds("MOD02_MINUS").is_err());
        let conditions_before = (
            state.selected,
            state.catalog.selected,
            state.catalog.difficulty,
            state.modifier.value(),
            state.name.clone(),
        );
        // UI-only trusted fixture names, not discovery/start acceptance of these maps.
        let maps = (0..25)
            .map(|i| {
                if i == 0 {
                    b"empty.lua".to_vec()
                } else {
                    format!("fixture{i:02}.lua").into_bytes()
                }
            })
            .collect::<Vec<_>>();
        state.set_maps(maps.clone(), Some(24)).unwrap();
        assert_eq!(
            state.map_selected,
            Some(0),
            "current map wins over requested default"
        );
        let mv = panel.map_viewport().unwrap();
        let h = panel.list_layout(mv).unwrap().pitch;
        assert_eq!(h, 12.);
        assert_eq!(panel.map_capacity().unwrap(), 8);
        let first_point = [mv[0] + 2., mv[1] + h * 0.5];
        assert_eq!(
            panel.hit(&state, first_point).unwrap(),
            Some(Action::MapRow(0))
        );
        assert_eq!(
            panel
                .activate(&mut state, Action::MapRow(1), first_point, &mut |_| panic!(
                    "map selection must not initialize a level"
                ))
                .unwrap(),
            Outcome::None
        );
        assert_eq!(state.map_selected, Some(1));
        assert_eq!(
            (
                state.selected,
                state.catalog.selected,
                state.catalog.difficulty,
                state.modifier.value(),
                state.name.clone()
            ),
            conditions_before
        );
        assert!(matches!(state.confirm(),Outcome::Roster(ref h) if h.map==maps[1]));
        // Actual surface builder used by draw must move exactly one map highlight
        // with selection, independent of condition highlight and keyboard focus.
        // Since #395 the bar uses the shared 430b50 selection colour, the
        // executable's 0xff288be1 at 536294, instead of the earlier 0xff008ed0.
        let map_highlights = |state: &State| {
            panel
                .surfaces(state, None, false, None)
                .unwrap()
                .iter()
                .flat_map(|s| s.vertices.chunks_exact(6))
                .filter(|q| {
                    q.iter()
                        .all(|v| v[3..6] == [40. / 255., 139. / 255., 225. / 255.])
                        && q[0][1] >= mv[1]
                        && q[0][1] < mv[3]
                })
                .map(|q| [q[0][0], q[0][1], q[2][0], q[2][1]])
                .collect::<Vec<_>>()
        };
        assert_eq!(
            map_highlights(&state),
            vec![[mv[0], mv[1] + h + 4., mv[2] - 1., mv[1] + 2. * h + 3.]]
        );
        panel
            .keyboard_activate(&mut state, Action::MapRow(24), &mut |_| {
                panic!("keyboard map row must not initialize level")
            })
            .unwrap();
        assert_eq!(
            panel.map_first(&state).unwrap(),
            25 - panel.map_capacity().unwrap()
        );
        let last_y = mv[1] + (panel.map_capacity().unwrap() - 1) as f32 * h;
        assert_eq!(
            map_highlights(&state),
            vec![[mv[0], last_y + 4., mv[2] - 1., last_y + h + 3.]]
        );
        assert!(matches!(state.confirm(),Outcome::Roster(ref h) if h.map==maps[24]));
        let condition_first = state.first;
        panel.scroll(&mut state, first_point, -1).unwrap();
        assert_eq!(state.first, condition_first);
        let map_first = state.map_first;
        panel
            .activate(
                &mut state,
                Action::MapScroll { part: 0 },
                first_point,
                &mut |_| Ok(3),
            )
            .unwrap();
        assert_eq!(state.map_first, map_first.saturating_sub(1));
        let slider = panel.map_slider().unwrap();
        let track = ui::slider_track(slider, true);
        let point = [(track[0] + track[2]) * 0.5, track[3]];
        panel
            .activate(
                &mut state,
                Action::MapScroll { part: 2 },
                point,
                &mut |_| Ok(3),
            )
            .unwrap();
        assert_eq!(state.map_first, panel.map_limit(&state).unwrap());
        assert_eq!(state.first, condition_first);
        // Controlled long condition list proves its independent scroll state.
        let actual_rows = state.rows.clone();
        let index = state.rows[0];
        state.rows.resize(panel.capacity(false).unwrap() + 4, index);
        let condition_point = panel.viewport(false).unwrap();
        let map_first = state.map_first;
        panel
            .scroll(
                &mut state,
                [condition_point[0] + 2., condition_point[1] + 2.],
                1,
            )
            .unwrap();
        assert_eq!(state.first, condition_first + 1);
        assert_eq!(state.map_first, map_first);
        state.rows = actual_rows;
        state.first = 0;
        state.set_maps(vec![], None).unwrap();
        assert_eq!(state.confirm(), Outcome::None);
        assert!(map_highlights(&state).is_empty());
        let ok = panel.bounds("OK_BUTTON").unwrap();
        let ok_point = [(ok[0] + ok[2]) * 0.5, (ok[1] + ok[3]) * 0.5];
        assert_eq!(panel.hit(&state, ok_point).unwrap(), None);
        state.name_focused = true;
        assert_eq!(
            panel
                .keyboard_activate(&mut state, Action::Ok, &mut |_| Ok(3))
                .unwrap(),
            Outcome::None
        );
        assert!(
            state.name_focused,
            "empty-map refusal must not steal name focus"
        );
        let empty_scene = panel.surfaces(&state, None, false, None).unwrap();
        assert!(
            !empty_scene.is_empty(),
            "empty catalog still renders title/list/Back"
        );
        assert!(!matches!(
            panel.hit(&state, first_point).unwrap(),
            Some(Action::MapRow(_))
        ));
        state.set_maps(maps, Some(0)).unwrap();
        let b = panel.bounds("MOD01_PLUS").unwrap();
        assert_eq!(
            panel
                .hit(&state, [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.])
                .unwrap(),
            Some(Action::Plus)
        );
        assert_eq!(moved(0, -1, 5), 0);
        assert_eq!(moved(0, 100, 5), 5);
        #[cfg(feature = "capture")]
        {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            let scene = panel
                .draw(&state, &renderer, None, false, None, 255)
                .unwrap();
            crate::capture_test::capture_standalone(
                &renderer,
                &scene,
                "frontend/skirmish-setup.png",
            );
            // Component captures: synthetic trusted fixture names, actual supplied
            // panel/fonts/colors/renderer. No map startup or compatibility claim.
            panel
                .keyboard_activate(&mut state, Action::MapRow(24), &mut |_| Ok(3))
                .unwrap();
            let selected_scene = panel
                .draw(
                    &state,
                    &renderer,
                    None,
                    false,
                    Some(Action::MapRow(24)),
                    255,
                )
                .unwrap();
            crate::capture_test::capture_standalone(
                &renderer,
                &selected_scene,
                "frontend/skirmish-map-selected.png",
            );
            state.set_maps(vec![], None).unwrap();
            let empty_scene = panel
                .draw(&state, &renderer, None, false, None, 255)
                .unwrap();
            crate::capture_test::capture_standalone(
                &renderer,
                &empty_scene,
                "frontend/skirmish-map-empty.png",
            );
        }
    }
}

#[cfg(test)]
mod map_catalog_state_tests {
    use super::*;
    #[test]
    fn programmatic_session_name_is_independent_of_the_typing_limit() {
        let mut state = state();
        state.set_session_name(&[b'x'; 31]);
        assert_eq!(state.name, [b'x'; 31]);
        state.name_focused = true;
        state.text("more");
        assert_eq!(state.name.len(), 31);
        state.backspace();
        assert_eq!(state.name.len(), 30);
        state.set_session_name(b"Game night");
        assert_eq!(state.name, b"Game night");
    }
    #[test]
    fn session_name_entry_keeps_code_page_bytes_and_sixteen_byte_limit() {
        let mut state = state();
        state.name.clear();
        state.text("ignored");
        assert!(state.name.is_empty());
        state.name_focused = true;
        state.text("Café東京 €’\n");
        assert_eq!(state.name, b"Caf\xe9 \x80\x92");
        state.text(&"ü".repeat(20));
        assert_eq!(state.name.len(), 16);
        assert_eq!(&state.name[7..], &[0xfc; 9]);
        state.backspace();
        assert_eq!(state.name.len(), 15);
        state.text("é");
        assert_eq!(state.name[15], 0xe9);
    }
    #[test]
    fn seventeen_character_default_survives_open_and_confirm() {
        let mut pe = vec![0u8; 0x200 + 7 * 24];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        pe[0x40..0x44].copy_from_slice(b"PE\0\0");
        pe[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
        pe[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        pe[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
        pe[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        pe[0x74..0x78].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        pe[0x88..0x8c].copy_from_slice(&(7u32 * 24).to_le_bytes());
        pe[0x8c..0x90].copy_from_slice(&0x200u32.to_le_bytes());
        let options = Options::from_rules(vec![Default::default(); 7]).unwrap();
        let mut catalog = Catalog::default();
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 300001,
                    directory: b"net1".to_vec(),
                    labels: Labels::Literal {
                        title: b"Scenario".to_vec(),
                        description: vec![],
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
        let name = vec![b'i'; 17];
        let mut state = State::open(
            catalog,
            &name,
            Some(b"empty.lua".to_vec()),
            &options,
            |_| Ok(6),
        )
        .unwrap();
        assert_eq!(state.name, name);
        state.name_focused = true;
        state.text("ignored");
        assert_eq!(state.name, name);
        let Outcome::Roster(handoff) = state.confirm() else {
            panic!("expected handoff")
        };
        assert_eq!(handoff.session_name, name);
    }
    fn state() -> State {
        State {
            visible: true,
            catalog: Catalog::default(),
            rows: vec![],
            selected: None,
            kind: 0,
            modifier: Modifier::default(),
            name: b"Player".to_vec(),
            map: None,
            maps: vec![],
            map_labels: vec![],
            map_selected: None,
            map_first: 0,
            hub_maps: false,
            name_focused: false,
            first: 7,
            description_first: 9,
        }
    }
    #[test]
    fn network_host_section_headers_match_skirmish_draw_output() {
        // A synthetic Profit option followed by six empty rows.
        let mut rules = vec![openmt2001::skirmish::Rule::default(); 7];
        rules[0] = openmt2001::skirmish::Rule {
            kind: 3,
            label: 1884,
            minimum: 100,
            maximum: 10000,
            step: 100,
            initial: 1000,
        };
        let options = Options::from_rules(rules).unwrap();
        let mut panel = SetupPanel::inert(options);
        panel.fonts = (0..4)
            .map(|_| Typeface {
                pages: vec![Surface::solid(); 2],
                tab: ui::synthetic_text_font(5, 8),
            })
            .collect();
        panel.generic = vec![Surface::solid(); 300];
        panel.strings = vec![vec![]; 2300];
        panel.strings[0] = (0..95).collect();
        for (id, text) in [
            (1880, "Gathering Tag"),
            (1879, "Steepness!"),
            (1883, "Chapter Particulars!"),
            (1884, "Takings"),
        ] {
            panel.strings[id] = openmt2001::level_text::ascii(text);
        }
        for (i, name) in ["LABEL1", "LABEL2", "LABEL4", "LABEL7"]
            .into_iter()
            .enumerate()
        {
            panel.regions.push(Region {
                name: format!("NETWORK_HOST_{name}"),
                part: 0,
                bounds: [300., 80. + i as f32 * 40., 600., 100. + i as f32 * 40.],
            });
        }
        for name in [
            "BACKING2",
            "INFO7",
            "SESS_LIST",
            "SESS_TITLE_AREA",
            "SESS_INFO_TITLE",
            "TITLE_AREA",
            "INFO1",
            "INFO4",
            "EASY_CUP",
            "MEDIUM_CUP",
            "HARD_CUP",
            "TOGGLE1",
            "TOGGLE2",
            "TOGGLE3",
            "EASY_LABEL",
            "MEDIUM_LABEL",
            "HARD_LABEL",
            "MOD01_MINUS",
            "MOD01_PLUS",
            "OK_BUTTON",
            "BACK_BUTTON",
        ] {
            panel.regions.push(Region {
                name: format!("NETWORK_HOST_{name}"),
                part: 0,
                bounds: [20., 20., 200., 240.],
            });
        }
        let input = panel
            .regions
            .iter_mut()
            .find(|r| r.name == "NETWORK_HOST_INFO1")
            .unwrap();
        input.bounds = [20.75, 120.75, 200.75, 138.75];
        let mut state = state();
        state.name = b"ref".to_vec();
        state.modifier.select(&panel.options, 3);
        let offline = panel.surfaces(&state, None, false, None).unwrap();
        panel.network_mode();
        assert_eq!(panel.headings, [1683, 1692]);
        let network = panel.surfaces(&state, None, false, None).unwrap();
        // Inert title strings isolate the mode change from section captions.
        assert_eq!(offline.len(), network.len());
        for (a, b) in offline.iter().zip(&network) {
            assert_eq!(a.vertices, b.vertices);
            assert_eq!(a.alpha, b.alpha);
        }
        // Font 3 is the session-name input. 4a3483 leaves it at style 0:
        // the fractional field clips its glyph top to 120.75 - 0.5,
        // instead of the W-centered origin at 125 - 0.5.
        let input_font = &network[network.len() - 4];
        assert_eq!(input_font.vertices.len(), 18);
        assert_eq!(&input_font.vertices[2][..2], &[26.5, 120.25]);
        let font = &network[network.len() - 8];
        for (name, id) in [
            ("LABEL1", 1880),
            ("LABEL2", 1879),
            ("LABEL4", 1884),
            ("LABEL7", 1883),
        ] {
            let mut expected = vec![Surface::solid(); 2];
            ui::section_header(
                &mut expected,
                &panel.fonts[0].tab,
                &panel.strings[id],
                panel.bounds(name).unwrap(),
            )
            .unwrap();
            assert!(!expected[0].vertices.is_empty());
            assert!(
                font.vertices
                    .windows(expected[0].vertices.len())
                    .any(|v| v == expected[0].vertices)
            );
        }
    }
    #[test]
    fn host_map_replacement_retains_identity_defaults_atomically_and_never_fabricates() {
        let mut s = state();
        let a = b"empty.lua".to_vec();
        let b = b"apartments2.lua".to_vec();
        let c = b"goodsparsemap.lua".to_vec();
        s.set_maps(vec![a.clone(), b.clone()], Some(1)).unwrap();
        assert_eq!((s.map_selected, s.map.clone()), (Some(1), Some(b.clone())));
        s.set_maps(vec![b.clone(), a.clone()], Some(1)).unwrap();
        assert_eq!((s.map_selected, s.map.clone()), (Some(0), Some(b.clone())));
        s.set_maps(vec![a.clone(), c.clone()], Some(1)).unwrap();
        assert_eq!(s.map, Some(c));
        s.set_maps(vec![a.clone(), b.clone()], None).unwrap();
        assert_eq!(s.map, Some(a.clone()));
        let before = (s.maps.clone(), s.map_selected, s.map.clone(), s.map_first);
        assert!(s.set_maps(vec![b.clone()], Some(1)).is_err());
        assert_eq!(
            (s.maps.clone(), s.map_selected, s.map.clone(), s.map_first),
            before
        );
        assert!(s.set_maps(vec![vec![]], None).is_err());
        assert_eq!(
            (s.maps.clone(), s.map_selected, s.map.clone(), s.map_first),
            before
        );
        s.select_map(99);
        assert_eq!(s.map, Some(a));
        s.set_maps(vec![], None).unwrap();
        assert!(s.maps.is_empty() && s.map_selected.is_none() && s.map.is_none());
        assert_eq!(s.confirm(), Outcome::None);
        assert_eq!((s.first, s.description_first), (7, 9));
        s.set_map(Some(b.clone()));
        assert_eq!(s.maps, vec![b]);
        assert_eq!(s.map_selected, Some(0));
        s.set_map(None);
        assert!(s.maps.is_empty() && s.map.is_none());
        s.set_map(Some(vec![]));
        assert!(s.maps.is_empty() && s.map.is_none());
    }
    fn open_synthetic_setup() -> (Options, State) {
        let options = Options::from_rules(vec![Default::default(); 7]).unwrap();
        let mut catalog = Catalog::default();
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 300001,
                    directory: b"net1".to_vec(),
                    labels: Labels::Literal {
                        title: b"Scenario".to_vec(),
                        description: vec![],
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
        let state = State::open(catalog, b"Player", None, &options, |_| Ok(6)).unwrap();
        (options, state)
    }
    #[test]
    fn hub_owned_catalog_without_multiplayer_folder_confirms_with_empty_lua() {
        let scripts = tempfile::tempdir().unwrap();
        std::fs::create_dir(scripts.path().join("MAPS")).unwrap();
        let maps = openmt2001::skirmish_maps::Catalog::discover_for(
            scripts.path(),
            openmt2001::executable::release::Release::Unrecognized,
        )
        .unwrap();
        assert!(maps.hub_owned());
        assert!(maps.names().is_empty());
        let resolved = maps
            .resolve_launch(scripts.path(), openmt2001::skirmish_maps::NO_OVERLAY)
            .unwrap();
        assert_eq!(
            resolved.identity,
            openmt2001::skirmish_maps::MapIdentity::LegacyEmpty
        );
        assert!(resolved.bytes.is_empty());

        let (options, mut state) = open_synthetic_setup();
        assert_eq!(state.confirm(), Outcome::None);
        state.offer_maps(&maps).unwrap();
        assert!(state.hub_maps);
        assert!(state.maps.is_empty());
        assert_eq!(state.map_selected, None);
        let Outcome::Roster(handoff) = state
            .activate(Action::Ok, &options, &mut |_| Ok(6))
            .unwrap()
        else {
            panic!("expected hub-owned setup to confirm");
        };
        assert_eq!(
            handoff.map,
            openmt2001::skirmish_maps::NO_OVERLAY.as_bytes()
        );
    }
    #[test]
    fn catalog_with_multiplayer_folder_keeps_picker_selection_requirement() {
        let scripts = tempfile::tempdir().unwrap();
        let maps_dir = scripts.path().join("MAPS");
        let picker_dir = maps_dir.join("Multiplayer");
        std::fs::create_dir_all(&picker_dir).unwrap();

        // An empty picker folder is not hub-owned and cannot confirm without a selected map.
        let empty_picker = openmt2001::skirmish_maps::Catalog::discover_for(
            scripts.path(),
            openmt2001::executable::release::Release::Unrecognized,
        )
        .unwrap();
        assert!(!empty_picker.hub_owned());
        assert!(empty_picker.names().is_empty());
        let (options, mut state) = open_synthetic_setup();
        state.offer_maps(&empty_picker).unwrap();
        assert!(!state.hub_maps);
        assert_eq!(
            state
                .activate(Action::Ok, &options, &mut |_| Ok(6))
                .unwrap(),
            Outcome::None
        );

        // Adding an invented map pair makes that map selectable and confirmable.
        let body = b"-- invented skirmish map\n";
        std::fs::write(picker_dir.join("tiny.lua"), body).unwrap();
        std::fs::write(maps_dir.join("tiny.lua"), body).unwrap();
        let maps = openmt2001::skirmish_maps::Catalog::discover_for(
            scripts.path(),
            openmt2001::executable::release::Release::Unrecognized,
        )
        .unwrap();
        assert!(!maps.hub_owned());
        assert_eq!(maps.names(), ["tiny.lua"]);
        state.offer_maps(&maps).unwrap();
        assert!(!state.hub_maps);
        assert_eq!(state.maps, vec![b"tiny.lua".to_vec()]);
        assert_eq!(state.map_selected, Some(0));
        let Outcome::Roster(handoff) = state
            .activate(Action::Ok, &options, &mut |_| Ok(6))
            .unwrap()
        else {
            panic!("expected picker-backed setup with selected map to confirm");
        };
        assert_eq!(handoff.map, b"tiny.lua");

        // Clearing selection still refuses confirmation when picker-backed.
        state.map_selected = None;
        assert_eq!(
            state
                .activate(Action::Ok, &options, &mut |_| Ok(6))
                .unwrap(),
            Outcome::None
        );
    }
}

#[cfg(test)]
pub(crate) fn held_fixture() -> (SetupPanel, State) {
    // One synthetic Profit-style option followed by six empty rows.
    let mut rules = vec![openmt2001::skirmish::Rule::default(); 7];
    rules[0] = openmt2001::skirmish::Rule {
        kind: 3,
        label: 1884,
        minimum: 100,
        maximum: 10000,
        step: 100,
        initial: 1000,
    };
    let mut panel = SetupPanel::inert(Options::from_rules(rules).unwrap());
    panel.fonts = (0..4)
        .map(|_| Typeface {
            pages: vec![],
            tab: ui::synthetic_text_font(5, 8),
        })
        .collect();
    panel.strings = vec![vec![]; 2300];
    panel.strings[0] = (0..95).collect();
    for (name, bounds) in [
        ("OK_BUTTON", [500., 400., 550., 430.]),
        ("BACK_BUTTON", [560., 400., 610., 430.]),
        ("INFO1", [300., 60., 480., 80.]),
        ("TOGGLE1", [300., 100., 316., 116.]),
        ("TOGGLE2", [340., 100., 356., 116.]),
        ("TOGGLE3", [380., 100., 396., 116.]),
        ("MOD01_MINUS", [300., 140., 320., 160.]),
        ("MOD01_PLUS", [340., 140., 360., 160.]),
        ("SESS_LIST", [20., 80., 220., 400.]),
        ("SESS_TITLE_AREA", [20., 50., 220., 70.]),
        ("INFO7", [300., 200., 500., 260.]),
    ] {
        panel.regions.push(Region {
            name: format!("NETWORK_HOST_{name}"),
            part: 0,
            bounds,
        });
    }
    let mut catalog = Catalog::default();
    for i in 0..24 {
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 300000 + i,
                    directory: format!("net{i}").into_bytes(),
                    labels: Labels::Literal {
                        title: b"Level".to_vec(),
                        description: b"AA ".repeat(240),
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
    }
    let mut state = State::open(catalog, b"Player", None, &panel.options, |_| Ok(3)).unwrap();
    state
        .set_maps(
            (0..24)
                .map(|i| format!("map{i}.lua").into_bytes())
                .collect(),
            Some(0),
        )
        .unwrap();
    (panel, state)
}
#[cfg(test)]
mod held_setup_tests {
    use super::*;
    #[test]
    fn held_edits_rows_focus_and_all_arrows_match_original_phases() {
        for network in [false, true] {
            let (mut panel, mut state) = held_fixture();
            if network {
                panel.network_mode();
            }
            let mut input = Input::default();
            let mut sample = |state: &mut State, p, down, service| {
                input
                    .sample(&panel, state, p, down, service, &mut |_| Ok(3))
                    .unwrap()
            };
            sample(&mut state, Some([350., 150.]), true, false);
            assert_eq!(state.modifier.value(), 1100);
            for _ in 1..=10 {
                sample(&mut state, Some([350., 150.]), true, true);
            }
            assert_eq!(state.modifier.value(), 1100);
            sample(&mut state, Some([350., 150.]), true, true);
            assert_eq!(state.modifier.value(), 1200);
            sample(&mut state, None, false, false);
            assert_eq!(state.modifier.value(), 1200);
            sample(&mut state, Some([348., 108.]), true, false);
            sample(&mut state, None, false, false);
            assert_eq!(state.catalog.difficulty, 1);
            sample(&mut state, Some([320., 70.]), true, false);
            state.text("X");
            assert_eq!(state.name, b"PlayerX");
            sample(&mut state, None, false, false);
            for (p, row) in [([30., 86.], 0), ([30., 98.], 1)] {
                let before = state.selected;
                sample(&mut state, Some(p), true, false);
                assert_eq!(state.selected, before);
                sample(&mut state, None, false, false);
                assert_eq!(state.selected, before, "click without held service");
                sample(&mut state, Some(p), true, false);
                sample(&mut state, Some(p), true, true);
                assert_eq!(state.selected, Some(row));
            }
            for (p, row) in [([30., 322.], 0), ([30., 334.], 1)] {
                let before = state.map_selected;
                sample(&mut state, Some(p), true, false);
                assert_eq!(state.map_selected, before);
                sample(&mut state, None, false, false);
                assert_eq!(state.map_selected, before, "click without held service");
                sample(&mut state, Some(p), true, false);
                sample(&mut state, Some(p), true, true);
                assert_eq!(state.map_selected, Some(row));
            }
            sample(&mut state, None, false, false);
            // Every enabled condition/description/map arrow uses the same counter.
            for action in [
                Action::Scroll {
                    description: false,
                    part: 1,
                },
                Action::Scroll {
                    description: true,
                    part: 1,
                },
                Action::MapScroll { part: 1 },
            ] {
                let b = match action {
                    Action::Scroll { description, .. } => panel.slider(description).unwrap(),
                    _ => panel.map_slider().unwrap(),
                };
                let b = ui::slider_arrows(b, true)[1];
                let p = Some([(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5]);
                let first = |s: &State| match action {
                    Action::Scroll {
                        description: false, ..
                    } => s.first,
                    Action::Scroll {
                        description: true, ..
                    } => s.description_first,
                    _ => s.map_first,
                };
                let before = first(&state);
                sample(&mut state, p, true, false);
                assert_eq!(first(&state), before + 1);
                for _ in 1..=10 {
                    sample(&mut state, p, true, true);
                }
                assert_eq!(first(&state), before + 1);
                sample(&mut state, p, true, true);
                assert_eq!(first(&state), before + 2);
                sample(&mut state, None, false, false);
                assert_eq!(first(&state), before + 2);
            }
        }
    }
}

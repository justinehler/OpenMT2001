//! Nightly voting widget (57e770), distinct from the statistics history graph.
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::Path};

// The panel state is library code (#99).
pub use openmt2001::market_share_panel::{Row, Snapshot, State};

const PANEL: &str = "gamedata2/brand_new_panels/voting_panel.tm";
const VIEW: [f32; 16] = [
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
];

pub struct Assets {
    base: Vec<Surface>,
    regions: Vec<(String, [f32; 4])>,
    generic: Vec<Surface>,
    fonts: Vec<Vec<Surface>>,
    tabs: Vec<Vec<u8>>,
    strings: Vec<Vec<u8>>,
    colors: Vec<u32>,
    tokens: Vec<usize>,
    body: u32,
    /// 43b5f0: bounds of every vertex of the model's last frame. 0x43c8e0
    /// lets the open panel capture the pointer only inside this rectangle.
    frame: [f32; 4],
}
impl Assets {
    pub fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        executable: &[u8],
    ) -> Result<Self, String> {
        let image = PeImage::parse(executable)?;
        Self::load_with_image(index, archive, installer, strings, &image)
    }

    pub fn load_with_image(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &PeImage<'_>,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let entry = index
                .find(name)
                .ok_or_else(|| format!("Missing voting asset {name}"))?;
            archive
                .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                .ok_or("Voting asset range".into())
        };
        let mesh = CachedMesh::parse(payload(PANEL)?)?;
        let frame = mesh.frames.checked_sub(1).ok_or("Empty voting model")?;
        let regions = openmt2001::ui_mesh::regions(&mesh, frame)?;
        let frame_bounds = openmt2001::ui_mesh::parent_bounds(&mesh, frame)?;
        // The border is visible artwork. Other named parts are reverse-facing
        // placement geometry, replaced by the runtime fills and controls.
        let border = regions
            .iter()
            .find(|r| r.name == "VOTING_BORDER01")
            .ok_or("Voting border absent")?
            .part;
        let base = ui::panel_frame_base(index, archive, PANEL, &[border], frame)?.0;
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let set = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let fonts = (0..4)
            .map(|i| {
                set.textures[i * 2..i * 2 + 2]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect()
            })
            .collect();
        let tabs = [
            "cust640p.tab",
            "tahoma12bldnoantip.tab",
            "tahoma11noantip.tab",
            "tahoma10bldnoantip.tab",
        ]
        .iter()
        .map(|name| {
            fs::read(installer.content_join("Standard/fonts").content_join(name))
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
        let characters = image
            .game_data()?
            .get(openmt2001::game_data::front_end::CHARACTER_RECORDS)
            .map_err(|error| error.to_string())?;
        let body = image
            .game_data()?
            .get(openmt2001::game_data::front_end::PANEL_COLORS)
            .map_err(|error| error.to_string())?
            .body();
        Ok(Self {
            base,
            regions: regions.into_iter().map(|r| (r.name, r.bounds)).collect(),
            generic,
            fonts,
            tabs,
            strings: crate::tooltip::localized_strings(installer, strings)?,
            colors: characters.rows.map(|row| row.color).to_vec(),
            tokens: characters.rows.map(|row| row.token as usize).to_vec(),
            body,
            frame: frame_bounds,
        })
    }
    fn region(&self, name: &str) -> Result<[f32; 4], String> {
        self.regions
            .iter()
            .find(|r| r.0 == name)
            .map(|r| r.1)
            .ok_or_else(|| format!("Missing voting region {name}"))
    }
    pub fn button_at(&self, point: [f32; 2]) -> bool {
        self.region("VOTING_OK_BUTTON").is_ok_and(|b| {
            point[0] >= b[0] && point[0] <= b[2] && point[1] >= b[1] && point[1] <= b[3]
        })
    }
    /// 0x43c8e0 hit-tests the open panel by its frame bounds (0x4342c0: strict
    /// horizontal edges, inclusive vertical edges); its confirm child lies
    /// inside. Nothing outside the frame is captured and nothing pauses.
    pub fn captures(&self, point: [f32; 2]) -> bool {
        openmt2001::ui_mesh::parent_hit(self.frame, point, [0., 0.]) || self.button_at(point)
    }
    fn encode(&self, raw: &[u8]) -> Result<Vec<u8>, String> {
        let alphabet = self.strings.first().ok_or("Voting alphabet absent")?;
        encode_raw(raw, alphabet)
    }
    fn name(&self, raw: &[u8]) -> Result<Vec<u8>, String> {
        ui::literal_text(
            &self.tabs[3],
            self.strings.first().ok_or("Voting alphabet absent")?,
            raw,
        )
    }
    fn text(
        &self,
        surfaces: &mut Vec<Surface>,
        font: usize,
        text: &[u8],
        bounds: [f32; 4],
    ) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }
        let mut pages = self.fonts[font].clone();
        ui::text_widget_style4(&mut pages, &self.tabs[font], text, bounds, u32::MAX)?;
        surfaces.extend(pages);
        Ok(())
    }
    fn icon(
        &self,
        surfaces: &mut Vec<Surface>,
        index: usize,
        bounds: [f32; 4],
        color: u32,
    ) -> Result<(), String> {
        let mut icon = self
            .generic
            .get(index)
            .ok_or("Voting image absent")?
            .clone();
        let [l, t, r, b] = bounds;
        icon.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [color; 4],
        );
        surfaces.push(icon);
        Ok(())
    }
    pub fn prepare(
        &self,
        renderer: &Renderer,
        snapshot: &Snapshot,
        button_image: usize,
    ) -> Result<PreparedScene, String> {
        let mut backing = Surface::solid();
        backing.rect(
            self.region("VOTING_TITLE_AREA")?,
            [0xff909090, 0xff909090, 0x80909090, 0x80909090],
        );
        backing.rect(self.region("VOTING_MAIN_BACKING")?, [self.body; 4]);
        backing.rect(self.region("VOTING_TITLE_LABEL")?, [0xff1f2f70; 4]);
        let mut surfaces = vec![backing];
        surfaces.extend(self.base.clone());
        let graph = self.region("VOTING_GRAPH_AREA")?;
        let mut bars = Surface::solid();
        bars.line(
            [graph[0] + 25., graph[1]],
            [graph[0] + 25., graph[3]],
            0xff00ff00,
        );
        bars.line(
            [graph[0] + 25., graph[3]],
            [graph[2] - 25., graph[3]],
            0xff00ff00,
        );
        for (slot, row) in snapshot.rows.iter().enumerate() {
            let Some(row) = row else { continue };
            let color = *self
                .colors
                .get(row.character)
                .ok_or("Voting character outside palette")?;
            let token = *self
                .tokens
                .get(row.character)
                .ok_or("Voting token outside palette")?;
            self.icon(
                &mut surfaces,
                token,
                self.region(&format!("VOTING_TOKEN{}", slot + 1))?,
                u32::MAX,
            )?;
            let rosette = self.region(&format!("VOTING_ROSETTE{}", slot + 1))?;
            let top = bar_top(graph, row.percentage);
            bars.rect([rosette[0], top, rosette[2], graph[3]], [color; 4]);
            self.text(
                &mut surfaces,
                0,
                &self.encode(row.percentage_text()?.as_bytes())?,
                [rosette[0], top - 20., rosette[2], top],
            )?;
            if snapshot.objective != 2 {
                // Generic image table cell68b2a8 is ordinal288.
                self.icon(&mut surfaces, 288, rosette, color)?;
                self.text(
                    &mut surfaces,
                    1,
                    &self.encode(row.progress_text().as_bytes())?,
                    [rosette[0], rosette[1] - 4., rosette[2], rosette[3] - 4.],
                )?;
            }
        }
        surfaces.insert(1, bars);
        let mut notice = self
            .strings
            .get(snapshot.notice as usize)
            .ok_or("Voting notice language absent")?
            .clone();
        if let Some(slot) = snapshot.candidate {
            let row = snapshot
                .rows
                .get(slot)
                .and_then(Option::as_ref)
                .ok_or("Voting candidate row absent")?;
            let placeholder = self.encode(b"%s")?;
            let at = notice
                .windows(2)
                .position(|s| s == placeholder)
                .ok_or("Voting name placeholder absent")?;
            notice.splice(at..at + 2, self.name(&row.name)?);
        }
        self.text(
            &mut surfaces,
            3,
            &notice,
            self.region("VOTING_TITLE_LABEL")?,
        )?;
        self.text(
            &mut surfaces,
            1,
            self.strings
                .get(0x603)
                .ok_or("Voting title language absent")?,
            self.region("VOTING_TITLE_AREA")?,
        )?;
        let button = self.region("VOTING_OK_BUTTON")?;
        self.icon(&mut surfaces, button_image, button, u32::MAX)?;
        self.text(
            &mut surfaces,
            2,
            self.strings
                .get(0x59b)
                .ok_or("Voting button language absent")?,
            button,
        )?;
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
            VIEW,
            None,
        )
    }
}
fn encode_raw(raw: &[u8], alphabet: &[u8]) -> Result<Vec<u8>, String> {
    raw.iter()
        .map(|b| {
            b.checked_sub(32)
                .and_then(|i| alphabet.get(usize::from(i)))
                .copied()
                .ok_or("Voting glyph absent".into())
        })
        .collect()
}
fn bar_top(graph: [f32; 4], percentage: f32) -> f32 {
    // 42c4b0 keeps the percentage/scale/span operations in x87 until FST.
    (f64::from(graph[3])
        - f64::from(percentage) * f64::from(0.01_f32) * (f64::from(graph[3]) - f64::from(graph[1])))
        as f32
}

#[derive(Default)]
pub struct View {
    pub prepared: Option<PreparedScene>,
    snapshot: Option<Snapshot>,
    pressed: bool,
    hovered: bool,
    armed: bool,
    down: bool,
    dirty: bool,
    captured: bool,
}
impl View {
    /// Whether the pointer was inside the open panel's frame at the last
    /// pointer update. Only then does the panel own the pointer; the rest of
    /// the interface and the city keep working around it.
    pub fn captures_pointer(&self) -> bool {
        self.captured
    }
    /// A left press the panel took is still waiting for its release.
    pub fn holds_press(&self) -> bool {
        self.down || self.armed
    }
    /// A press made outside the panel supersedes a confirm click that a
    /// right-button override left armed.
    pub fn abandon_press(&mut self) {
        self.armed = false;
    }
    pub fn leave_pointer(&mut self) {
        self.dirty |= self.pressed || self.hovered;
        self.pressed = false;
        self.hovered = false;
        self.down = false;
        self.captured = false;
    }
    pub fn update(
        &mut self,
        assets: &Assets,
        renderer: &Renderer,
        snapshot: Option<&Snapshot>,
    ) -> Result<(), String> {
        if self.snapshot.as_ref() != snapshot || self.dirty {
            self.prepared = snapshot
                .map(|s| assets.prepare(renderer, s, self.button_image()))
                .transpose()?;
            self.snapshot = snapshot.cloned();
            self.dirty = false;
            if snapshot.is_none() {
                self.pressed = false;
                self.hovered = false;
                self.armed = false;
                self.down = false;
                self.captured = false;
            }
        }
        Ok(())
    }
    /// 0x42c000 installs a distinct backing for each pointer phase.
    pub fn button_image(&self) -> usize {
        if self.hovered && self.pressed {
            81
        } else if self.hovered {
            80
        } else {
            79
        }
    }
    pub fn move_pointer(&mut self, assets: &Assets, point: Option<[f32; 2]>) {
        let hovered = point.is_some_and(|p| assets.button_at(p));
        self.dirty |= hovered != self.hovered;
        self.hovered = hovered;
        self.captured = point.is_some_and(|p| assets.captures(p));
    }
    pub fn pointer(&mut self, assets: &Assets, point: Option<[f32; 2]>, down: bool) -> bool {
        self.move_pointer(assets, point);
        let hit = self.hovered;
        let was_down = std::mem::replace(&mut self.down, down);
        if down {
            if !was_down {
                self.pressed = hit;
                self.armed = hit;
                self.dirty = true;
            }
            false
        } else {
            self.dirty |= self.pressed;
            self.pressed = false;
            std::mem::take(&mut self.armed) && hit
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn city_press_click_market_share_uses_ok_without_activating_on_press() {
        let assets = super::Assets {
            base: vec![],
            regions: vec![("VOTING_OK_BUTTON".into(), [10., 10., 20., 20.])],
            generic: vec![],
            fonts: vec![],
            tabs: vec![],
            strings: vec![],
            colors: vec![],
            tokens: vec![],
            body: 0,
            frame: [0., 0., 100., 100.],
        };
        assert!(assets.button_at([15., 15.]));
        assert!(!assets.button_at([30., 30.]));
        let mut view = super::View::default();
        assert!(!view.pointer(&assets, Some([15., 15.]), true));
        assert!(
            !view.pointer(&assets, Some([30., 30.]), false),
            "drag off cancels"
        );
        assert!(!view.pointer(&assets, Some([15., 15.]), true));
        assert!(view.pointer(&assets, Some([15., 15.]), false));
    }

    fn frame_assets() -> super::Assets {
        let mut assets = super::Assets::mouse_admission_test_fixture();
        assets.frame = [100., 50., 300., 250.];
        assets
    }
    #[test]
    fn open_panel_captures_the_pointer_only_inside_its_frame() {
        let assets = frame_assets();
        assert!(assets.captures([200., 150.]));
        // The confirm child counts even where it pokes past the frame.
        assert!(assets.captures([15., 15.]));
        assert!(!assets.captures([400., 150.]));
        assert!(!assets.captures([200., 300.]));
        let mut view = super::View::default();
        assert!(!view.captures_pointer());
        view.move_pointer(&assets, Some([200., 150.]));
        assert!(view.captures_pointer());
        view.move_pointer(&assets, Some([400., 150.]));
        assert!(!view.captures_pointer());
        view.move_pointer(&assets, Some([200., 150.]));
        view.leave_pointer();
        assert!(!view.captures_pointer(), "a held right button releases it");
        view.move_pointer(&assets, None);
        assert!(!view.captures_pointer());
    }
    #[test]
    fn a_press_taken_inside_the_frame_stays_held_until_its_release() {
        let assets = frame_assets();
        let mut view = super::View::default();
        assert!(!view.holds_press());
        // A press in the frame but off the confirm button is swallowed and
        // never activates, and its release is routed back here.
        assert!(!view.pointer(&assets, Some([200., 150.]), true));
        assert!(view.holds_press());
        assert!(!view.pointer(&assets, Some([200., 150.]), false));
        assert!(!view.holds_press());
        // A press on the button is waiting for its release, even off the frame.
        assert!(!view.pointer(&assets, Some([15., 15.]), true));
        assert!(view.holds_press());
        assert!(!view.pointer(&assets, Some([400., 150.]), false));
        assert!(!view.holds_press());
    }

    use super::*;
    use openmt2001::{
        player_manager::Player,
        player_share::{self, Call, CallbackEffect, Controls},
    };

    fn players(incomes: &[i32]) -> Vec<Option<Player>> {
        incomes
            .iter()
            .enumerate()
            .map(|(slot, income)| {
                let mut bytes = vec![0; 0x220];
                bytes[0x10] = 1;
                bytes[0x150..0x154].copy_from_slice(&(slot as u32).to_le_bytes());
                bytes[0x158..0x15d].copy_from_slice(b"Alice");
                bytes[0x1ac..0x1b0].copy_from_slice(&income.to_le_bytes());
                bytes[0x14c..0x150].copy_from_slice(&(slot as u32 + 1).to_le_bytes());
                Some(Player {
                    reference: 0x1000 + slot as u32 * 0x1000,
                    bytes,
                    auxiliaries: Vec::new(),
                })
            })
            .collect()
    }
    fn nightly(state: &mut State, objective: i32, players: &mut [Option<Player>]) -> bool {
        let mut result_proceeded = false;
        player_share::apply_with_state_callback(
            Controls {
                manager_kind: objective,
                manager_value: 10.,
                day: 10,
                player_count: players.len(),
                network_enabled: false,
                network_override: false,
                current_slot: 0,
            },
            None,
            [0.; 6],
            players,
            |call, _, _, players| {
                match call {
                    Call::Refresh
                    | Call::ProfileSelect { .. }
                    | Call::Kind1ProfileSelect { .. }
                    | Call::PlayerShare { .. } => {
                        let records: Vec<_> = players
                            .iter()
                            .map(|p| {
                                p.as_ref()
                                    .map_or_else(|| vec![0; 0x220], |p| p.bytes.clone())
                            })
                            .collect();
                        state.apply(call, objective, &records)?;
                    }
                    Call::CommandProducer { slot } => {
                        // The real callback order must populate the candidate and
                        // every share before the elimination outcome is produced.
                        let snapshot = state.snapshot.as_ref().unwrap();
                        assert_eq!(snapshot.candidate, Some(slot as usize));
                        assert!(
                            snapshot
                                .rows
                                .iter()
                                .take(players.len())
                                .all(Option::is_some)
                        );
                        result_proceeded = true;
                    }
                    _ => (),
                }
                Ok(CallbackEffect::default())
            },
        )
        .unwrap();
        result_proceeded
    }
    #[test]
    fn peer_names_all_bytes_and_lengths_draw_in_voting_notice() {
        use crate::ui::peer_text_test as peer;
        let mut assets = Assets {
            base: vec![],
            regions: vec![],
            generic: vec![],
            fonts: vec![vec![Surface::solid(); 2]; 4],
            tabs: vec![ui::synthetic_text_font(5, 8); 4],
            strings: vec![peer::alphabet()],
            colors: vec![],
            tokens: vec![],
            body: 0,
            frame: [0.; 4],
        };
        for map in [peer::alphabet(), (0..95).collect()] {
            assets.strings[0] = map;
            for name in peer::cases() {
                let _ = peer::received_snapshot(&name, 2);
                assets
                    .text(
                        &mut vec![],
                        3,
                        &assets.name(&name).unwrap(),
                        [0., 0., 200., 80.],
                    )
                    .unwrap();
            }
        }
    }

    #[test]
    fn mayor_callbacks_present_names_shares_and_incremented_rosettes() {
        let mut state = State::default();
        let mut players = players(&[75, 25]);
        assert!(!nightly(&mut state, 1, &mut players));
        let snapshot = state.snapshot.as_ref().unwrap();
        assert_eq!(snapshot.candidate, Some(0));
        assert_eq!(snapshot.notice, 0x604);
        let row = snapshot.rows[0].as_ref().unwrap();
        assert_eq!(row.name, b"Alice");
        assert_eq!(row.character, 0);
        assert_eq!(row.percentage, 75.);
        assert_eq!(row.progress, 2);
        assert_eq!(row.percentage_text().unwrap(), "75.00%");
        assert_eq!(row.progress_text(), "2");
        assert_eq!(snapshot.rows[1].as_ref().unwrap().percentage, 25.);
        assert_eq!(snapshot.rows[1].as_ref().unwrap().progress, 2);
        assert!(snapshot.rows[2..].iter().all(Option::is_none));
    }
    #[test]
    fn weakest_link_callbacks_present_before_the_elimination_outcome() {
        let mut state = State::default();
        assert!(nightly(&mut state, 2, &mut players(&[25, 75])));
        let snapshot = state.snapshot.as_ref().unwrap();
        assert_eq!(snapshot.candidate, Some(0));
        assert_eq!(snapshot.notice, 0x605);
        assert_eq!(snapshot.rows[0].as_ref().unwrap().percentage, 25.);
    }
    #[test]
    fn tied_night_clears_previous_candidate_and_keeps_native_notice() {
        for (kind, notice) in [(1, 0x606), (2, 0x607)] {
            let mut state = State::default();
            nightly(&mut state, kind, &mut players(&[25, 75]));
            assert!(state.snapshot.as_ref().unwrap().candidate.is_some());
            let mut tied = players(&[50, 50, 0]);
            tied[2].as_mut().unwrap().bytes[0x10] = 0;
            assert!(!nightly(&mut state, kind, &mut tied));
            let snapshot = state.snapshot.as_ref().unwrap();
            assert_eq!(snapshot.candidate, None);
            assert_eq!(snapshot.notice, notice);
            assert_eq!(snapshot.rows[0].as_ref().unwrap().percentage, 50.);
            assert_eq!(snapshot.rows[1].as_ref().unwrap().percentage, 50.);
            assert!(snapshot.rows[2].is_none());
        }
    }
    #[test]
    fn display_lasts_750_interface_ticks_or_until_dismissal() {
        let mut state = State::default();
        nightly(&mut state, 1, &mut players(&[75, 25]));
        for _ in 0..749 {
            state.interface_tick();
        }
        assert!(state.snapshot.is_some());
        state.interface_tick();
        assert!(state.snapshot.is_none());
        nightly(&mut state, 1, &mut players(&[75, 25]));
        state.dismiss();
        assert!(state.snapshot.is_none());
    }
    #[test]
    fn literal_names_and_numbers_use_the_language_character_map() {
        let mut alphabet = (0..=255).collect::<Vec<u8>>();
        alphabet[usize::from(b'A' - 32)] = 7;
        assert_eq!(
            encode_raw(b"Alice 75.000000%", &alphabet).unwrap(),
            [vec![7], b"lice 75.000000%".iter().map(|b| b - 32).collect()].concat()
        );
        assert!(encode_raw(b"\x01", &alphabet).is_err());
    }
    #[test]
    fn bar_endpoints_and_signed_count_follow_original_format() {
        assert_eq!(bar_top([0., 20., 100., 220.], 0.), 220.);
        assert_eq!(bar_top([0., 20., 100., 220.], 50.), 120.);
        assert!((bar_top([0., 20., 100., 220.], 100.) - 20.).abs() < 0.00001);
        let row = Row {
            name: Vec::new(),
            character: 0,
            percentage: 12.345,
            progress: u32::MAX,
        };
        assert_eq!(row.percentage_text().unwrap(), "12.35%");
        assert_eq!(row.progress_text(), "-1");
    }
}

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    pub fn mouse_admission_test_fixture() -> Self {
        let mut assets = Self::routing_test_fixture();
        assets.regions = vec![("VOTING_OK_BUTTON".into(), [10., 10., 20., 20.])];
        assets.frame = [0., 0., 100., 100.];
        assets
    }
    pub fn routing_test_fixture() -> Self {
        Self {
            base: Default::default(),
            regions: Default::default(),
            generic: Default::default(),
            fonts: Default::default(),
            tabs: Default::default(),
            strings: Default::default(),
            colors: Default::default(),
            tokens: Default::default(),
            body: Default::default(),
            frame: Default::default(),
        }
    }
}

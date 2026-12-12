//! Player comparison panel drawing and input (original 426ba0/427210/425900).
//! The state lives in `openmt2001::comparison`.
pub use openmt2001::comparison::{Data, Presentation, Runtime, Snapshot, State, order};
use openmt2001::content_path::ContentPath as _;

/// Test helper: build the live comparison data and check it against the world.
#[cfg(any(test, feature = "test-support"))]
pub fn verify_runtime(
    world: &openmt2001::level_startup::World,
    players: &[[u8; 440]],
    image: &openmt2001::pe::PeImage<'_>,
    scenario: &str,
    difficulty: usize,
) -> Data {
    let data = Data::from_runtime(world, players, image, 0x591318).unwrap();
    assert_eq!(
        data.rows.len(),
        players.iter().filter(|p| p[0xc] != 0).count()
    );
    for (slot, values) in &data.rows {
        assert_eq!(
            values[0].to_bits(),
            world.ledgers.players[*slot].cash.to_bits()
        );
    }
    assert_eq!(data.objective, world.objective.kind);
    if let Ok(prefix) = std::env::var("OPENMT2001_FRESH_COMPARISON_ORACLE") {
        let mut bytes = b"MTCFRESH".to_vec();
        bytes.extend((players.len() as u32).to_le_bytes());
        bytes.extend(world.clock.hour().to_le_bytes());
        for p in players {
            bytes.extend(p);
        }
        for c in &world.categories {
            bytes.extend(c);
        }
        for b in &world.buildings {
            bytes.extend(b);
        }
        for b in &world.ledgers.businesses {
            bytes.extend(b);
        }
        bytes.extend((data.rows.len() as u32).to_le_bytes());
        for (slot, values) in &data.rows {
            bytes.extend((*slot as u32).to_le_bytes());
            for v in values {
                bytes.extend(v.to_le_bytes());
            }
        }
        std::fs::write(format!("{prefix}-{scenario}-{difficulty}.bin"), bytes).unwrap();
    }
    data
}

pub struct View {
    pub data: Data,
    pub state: State,
    pub prepared: Option<openmt2001::render::PreparedScene>,
    hover: Option<usize>,
    pressed: Option<usize>,
    dirty: bool,
    transition: crate::ui::PanelTransition,
    up: [[bool; 6]; 9],
    live: bool,
    presentation: Presentation,
    presentation_mode: usize,
    chat_pressed: Option<usize>,
    chat_hover: Option<usize>,
    networked: bool,
    pointer_suspended: bool,
    /// Original 427210 under interface mode 3 (City View): the panel is held
    /// open and its open/close toggle (row 8) is hidden.
    city_view: bool,
    /// City View opened a closed panel; leaving City View closes it again.
    opened_for_city_view: bool,
    selector_time: Option<((u32, u32), bool)>,
    selector_colour: u32,
}
impl View {
    pub fn new(data: Data) -> Self {
        Self {
            presentation: Presentation::new(&data.values(State::new(data.objective).mode)),
            presentation_mode: State::new(data.objective).mode,
            state: State::new(data.objective),
            data,
            prepared: None,
            hover: None,
            pressed: None,
            dirty: true,
            transition: Default::default(),
            up: [[true; 6]; 9],
            live: false,
            chat_pressed: None,
            chat_hover: None,
            networked: false,
            pointer_suspended: false,
            city_view: false,
            opened_for_city_view: false,
            selector_time: None,
            selector_colour: 0xffffffff,
        }
    }
    /// Original 427210 polls 4b52f0 every frame. In mode 3 it opens a closed
    /// panel and hides the toggle; in any other mode the toggle is shown and
    /// a panel that City View opened is closed again.
    pub fn set_city_view(&mut self, city_view: bool) {
        let open = self.state.open;
        if city_view {
            if !self.state.open {
                self.state.open = true;
                self.opened_for_city_view = true;
            }
        } else if std::mem::take(&mut self.opened_for_city_view) {
            self.state.open = false;
        }
        self.dirty |= open != self.state.open;
        if self.city_view != city_view {
            self.city_view = city_view;
            if city_view && matches!(self.hover, Some(0)) {
                self.hover = None;
            }
            if city_view && matches!(self.pressed, Some(0)) {
                self.pressed = None;
            }
            self.dirty = true;
        }
    }
    /// 4b495b draws the HUD before 4b4980 disables CPU lighting. 4f0870
    /// changes the projection and fog, but retains the current city palette.
    pub fn set_environment(
        &mut self,
        assets: &Assets,
        time: Option<(u32, u32)>,
        lit: bool,
    ) -> Result<(), String> {
        let key = time.map(|time| (time, lit));
        if key != self.selector_time {
            let colour = match key {
                Some(((phase, counter), true)) => {
                    selector_colour(&assets.suncolors.sample(phase, counter)?)?
                }
                _ => 0xffffffff,
            };
            self.dirty |= colour != self.selector_colour;
            self.selector_colour = colour;
            self.selector_time = key;
        }
        Ok(())
    }
    pub fn advance_animation(&mut self) {
        self.dirty |= self.transition.advance(self.state.open);
        if self.transition.frame() != 9 {
            self.hover = self.hover.filter(|&button| button == 0);
            self.pressed = self.pressed.filter(|&button| button == 0);
        }
    }
    pub fn model_frame(&self) -> usize {
        self.transition.frame()
    }
    pub fn toggle_visible(&self) -> bool {
        !self.city_view
    }
    /// Keep fresh data and enabled metrics; retain only valid user choices.
    pub fn retain_ui_from(&mut self, old: &Self) {
        self.state.open = old.state.open;
        self.transition = old.transition;
        self.city_view = old.city_view;
        self.opened_for_city_view = old.opened_for_city_view;
        if self.state.enabled.get(old.state.mode) == Some(&true) {
            self.state.mode = old.state.mode;
        }
        self.up = old.up;
        self.live = old.live;
        if self.live {
            self.data = old.data.clone();
            self.presentation = old.presentation.clone();
            self.presentation_mode = old.presentation_mode;
        } else {
            self.presentation = Presentation::new(&self.data.values(self.state.mode));
            self.presentation_mode = self.state.mode;
        }
        // Keep the same enabled child armed across a data/scene replacement.
        self.pressed = old.pressed.filter(|&button| self.button_enabled(button));
        self.hover = old.hover.filter(|&button| self.button_enabled(button));
        self.dirty = true;
        // Replacing the scene keeps the ranked portrait child armed;
        // 0x427210 resolves its current player only at release.
        self.chat_pressed = old.chat_pressed;
        self.chat_hover = old.chat_hover;
        self.networked = old.networked;
        self.pointer_suspended = old.pointer_suspended;
        self.prepared = None;
    }
    pub fn apply_live(&mut self, snapshot: &Snapshot) {
        self.dirty |= self.presentation.cash_warnings != snapshot.presentation.cash_warnings;
        self.presentation.cash_warnings = snapshot.presentation.cash_warnings;
        // A poll sent before a mode click can arrive after it. Wait for the
        // worker's selected-mode acknowledgement before accepting its rows.
        if snapshot.mode == self.state.mode {
            self.dirty |= self.data != snapshot.data
                || self.up != snapshot.up
                || self.presentation != snapshot.presentation;
            self.data = snapshot.data.clone();
            self.up = snapshot.up;
            self.presentation = snapshot.presentation.clone();
            self.presentation_mode = snapshot.mode;
            self.live = true;
        }
    }
    pub fn contains(&self, point: [i32; 2]) -> bool {
        let [x, y] = point.map(|v| v as f32 * 0.5);
        (4. ..=if self.state.open { 190.4 } else { 30.4 }).contains(&x)
            && (302. ..=472.4).contains(&y)
    }
    fn button_enabled(&self, button: usize) -> bool {
        match button {
            0 => self.toggle_visible(),
            1 | 2 => self.state.open && self.transition.frame() == 9,
            _ => false,
        }
    }
    pub fn pressed(&self) -> bool {
        self.pressed.is_some() || (self.networked && self.chat_pressed.is_some())
    }
    pub fn set_networked(&mut self, networked: bool) {
        if self.networked != networked {
            self.networked = networked;
            self.chat_hover = None;
            self.chat_pressed = None;
            self.dirty = true;
        }
    }
    /// Normal/held/hover image slots installed by 0x425c70. The child
    /// belongs to a rank slot; its current occupant supplies the image.
    pub fn portrait_feedback(&self) -> Option<(usize, usize)> {
        let slot = self
            .chat_hover
            .filter(|_| self.networked && !self.pointer_suspended)?;
        let rows = self.data.values(self.state.mode);
        let amounts: Vec<_> = rows.iter().map(|r| r.1).collect();
        let row = *order(&amounts).get(slot)?;
        Some((
            rows[row].0,
            if self.chat_pressed == Some(slot) {
                1
            } else {
                2
            },
        ))
    }
    pub fn pointer(&mut self, assets: &Assets, point: Option<[i32; 2]>) {
        self.pointer_enabled(assets, point, None);
    }
    pub fn pointer_enabled(
        &mut self,
        assets: &Assets,
        point: Option<[i32; 2]>,
        enabled_controls: Option<&[u32]>,
    ) {
        self.dirty |= std::mem::take(&mut self.pointer_suspended);
        let portrait = point
            .filter(|_| self.networked)
            .and_then(|p| assets.player_slot_at(self, p));
        self.dirty |= portrait != self.chat_hover;
        self.chat_hover = portrait;
        let enabled =
            |button: usize| enabled_controls.is_none_or(|ids| ids.contains(&(76 + button as u32)));
        let hover = point
            .and_then(|p| assets.button_at_frame(self.transition.frame(), p))
            .filter(|&button| (button != 0 || self.toggle_visible()) && enabled(button));
        if hover != self.hover {
            self.hover = hover;
            self.dirty = true;
        }
        if self.pressed.is_some_and(|button| !enabled(button)) {
            self.pressed = None;
            self.dirty = true;
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn input_feedback_test_value(&self) -> (Option<usize>, Option<usize>) {
        (self.hover, self.pressed.filter(|_| !self.pointer_suspended))
    }
    pub fn enabled_cursor_hover(
        &self,
        assets: &Assets,
        point: Option<[i32; 2]>,
        enabled_controls: Option<&[u32]>,
    ) -> bool {
        point
            .and_then(|p| assets.button_at_frame(self.transition.frame(), p))
            .is_some_and(|button| {
                (button != 0 || self.toggle_visible())
                    && enabled_controls.is_none_or(|ids| ids.contains(&(76 + button as u32)))
            })
    }
    pub fn click_target(&self, assets: &Assets, point: Option<[i32; 2]>) -> Option<usize> {
        let point = point?;
        assets
            .button_at_frame(self.transition.frame(), point)
            .filter(|&button| button != 0 || self.toggle_visible())
            .or_else(|| {
                self.state
                    .open
                    .then(|| assets.player_at(self, point))
                    .flatten()
                    .map(|player| player + 3)
            })
    }
    /// 427210 uses the same open/close caption IDs as Main (41fae0).
    pub fn toggle_tooltip_at(&self, assets: &Assets, point: [i32; 2]) -> Option<u32> {
        (self.toggle_visible() && assets.button_at_frame(self.transition.frame(), point) == Some(0))
            .then_some(if self.state.open { 2 } else { 1 })
    }
    pub fn chat_mouse(
        &mut self,
        assets: &Assets,
        point: Option<[i32; 2]>,
        down: bool,
    ) -> Option<usize> {
        let slot = point.and_then(|p| assets.player_slot_at(self, p));
        self.chat_hover = slot.filter(|_| self.networked);
        self.dirty = true;
        if down {
            self.chat_pressed = slot;
            None
        } else {
            self.chat_pressed.take().filter(|p| Some(*p) == slot)?;
            point.and_then(|p| assets.player_at(self, p))
        }
    }
    pub fn mouse(&mut self, down: bool) -> Option<usize> {
        let mut activated = None;
        if down {
            self.pressed = self.hover;
        } else if let Some(button) = self.pressed.take()
            && self.hover == Some(button)
        {
            activated = Some(button);
            match button {
                0 => self.state.open = !self.state.open,
                1 => self.state.cycle(false),
                2 => self.state.cycle(true),
                _ => {}
            }
        }
        self.dirty = true;
        activated
    }
    /// Phase 3 removes feedback without clearing the child's release latch.
    pub fn leave_pointer(&mut self) {
        self.chat_hover = None;
        self.hover = None;
        self.pointer_suspended = true;
        self.dirty = true;
    }
    pub fn cancel_press(&mut self) {
        self.chat_pressed = None;
        self.chat_hover = None;
        self.pressed = None;
        self.hover = None;
        self.dirty = true;
    }
    pub fn prepare(
        &mut self,
        assets: &Assets,
        renderer: &openmt2001::render::Renderer,
        players: &[[u8; 440]],
    ) -> Result<(), String> {
        if !self.live && self.presentation_mode != self.state.mode {
            self.presentation.select(&self.data.values(self.state.mode));
            self.presentation_mode = self.state.mode;
            self.dirty = true;
        }
        if self.dirty || self.prepared.is_none() {
            self.prepared = Some(assets.prepare(
                renderer,
                &self.state,
                players,
                &self.data.values(self.state.mode),
                &self.up[self.state.mode],
                &self.presentation,
                self.hover,
                self.pressed.filter(|_| !self.pointer_suspended),
                self.toggle_visible(),
                self.selector_colour,
                self.transition.frame(),
                self.portrait_feedback(),
            )?);
            self.dirty = false;
        }
        Ok(())
    }
}
/// Original426ca0: side gradient is always visible; body fills appear at
/// completed opening frame9, before dynamic player rows and widgets.
fn background_palette(frame: usize, body: u32) -> Vec<(&'static str, [u32; 4])> {
    let mut result = vec![(
        "P_STATS_LEFT_VERT",
        [0xff909090, 0x7f909090, 0x7f909090, 0xff909090],
    )];
    if frame == 9 {
        result.extend([
            ("P_STATS_MODE_BACKING1", [body; 4]),
            ("P_STATS_STATS_BACKING", [body; 4]),
        ]);
    }
    result
}
// The original mesh pass (43c4e0) includes the bar rings and selector
// backing. Reverse-facing regions remain layout-only, culled by the loader.
fn panel_frame(
    index: &openmt2001::archive::ArchiveIndex,
    archive: &[u8],
    frame: usize,
) -> Result<(Vec<crate::ui::Surface>, Vec<[f32; 4]>), String> {
    let parts: Vec<_> = (0..68).collect();
    crate::ui::panel_frame_base(
        index,
        archive,
        "gamedata2/brand_new_panels/stats_panel.tm",
        &parts,
        frame,
    )
}

fn add_background(
    surfaces: &mut Vec<crate::ui::Surface>,
    bounds: &[[f32; 4]],
    frame: usize,
    body: u32,
) -> Result<(), String> {
    let mut side = crate::ui::Surface::solid();
    let mut backing = crate::ui::Surface::solid();
    for ((_, colors), region) in background_palette(frame, body).into_iter().zip([54, 4, 5]) {
        let rect = *bounds.get(region).ok_or("comparison background region")?;
        if region == 54 {
            side.rect(rect, colors);
        } else {
            backing.rect(rect, colors);
        }
    }
    if frame == 9 {
        // 426ca0 submits the translucent fills behind the mesh artwork;
        // the opaque selector backing and all six rings precede row fills.
        surfaces.insert(0, backing);
    }
    surfaces.push(side);
    Ok(())
}

/// 4918eb gives panel descriptors an X rotation of 180 degrees. 4f24d0
/// flips the basis Z row, then 4f2390/4f2580 shade the mesh's +Z normals.
fn selector_colour(light: &openmt2001::lighting::SceneLight) -> Result<u32, String> {
    let palette = openmt2001::lighting::Palette::new(
        light.diffuse,
        light.ambient,
        light.diffuse,
        0,
        light.scale,
    );
    Ok(palette.shade_static(
        [0., 0., 1.],
        [light.direction[0], -light.direction[1], -light.direction[2]],
    )?[0])
}

pub struct Assets {
    base: [Vec<crate::ui::Surface>; 2],
    regions: [Vec<[f32; 4]>; 2],
    transition_frames: Vec<(Vec<crate::ui::Surface>, Vec<[f32; 4]>)>,
    generic: Vec<crate::ui::Surface>,
    fonts: Vec<crate::ui::Surface>,
    tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
    chat_art: crate::chat_panel::Art,
    colors: [u32; 10],
    icons: [usize; 10],
    chat_portraits: [[usize; 3]; 10],
    suncolors: openmt2001::lighting::SunColors,
}
impl Assets {
    pub fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn verify_fresh(
        &self,
        data: Data,
        players: &[[u8; 440]],
        scene: &openmt2001::render_scene::Scene,
        scenario: &str,
    ) {
        assert!(scene.saved_players.is_empty());
        let mut view = View::new(data);
        let initial = view.state.mode;
        #[cfg(feature = "capture")]
        if let Ok(prefix) = std::env::var("OPENMT2001_FRESH_COMPARISON_CAPTURE") {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer =
                pollster::block_on(openmt2001::render::Renderer::new(descriptor)).unwrap();
            for _ in 0..9 {
                view.prepare(self, &renderer, players).unwrap();
                if view.state.mode == initial || view.state.mode == 0 {
                    crate::capture_test::capture(
                        &renderer,
                        view.prepared.as_ref(),
                        scene,
                        &format!("{prefix}-{scenario}-{}.png", view.state.mode),
                    );
                }
                view.state.cycle(true);
                view.dirty = true;
            }
            view.state.open = false;
            view.transition = crate::ui::PanelTransition::settled(false);
            view.dirty = true;
            view.prepare(self, &renderer, players).unwrap();
        }
        let _ = (&mut view, initial, players, scenario);
    }
    pub fn load(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        installer: &std::path::Path,
        strings: &[&[u8]],
        exe: &[u8],
    ) -> Result<Self, String> {
        let image = openmt2001::pe::PeImage::parse(exe)?;
        Self::load_with_image(index, archive, installer, strings, &image)
    }
    pub fn load_with_image(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        installer: &std::path::Path,
        strings: &[&[u8]],
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        use crate::ui::Surface;
        let (mut closed, closed_regions) = panel_frame(index, archive, 0)?;
        let (mut open, open_regions) = panel_frame(index, archive, 9)?;
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index.find(name).ok_or("missing comparison asset")?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("comparison asset range".into())
        };
        let generic = openmt2001::texture::TextureSet::parse(payload(
            "gamedata2/GenericTextures640/textures.gtd",
        )?)
        .map_err(|e| e.to_string())?
        .textures
        .iter()
        .map(Surface::from_cached_texture)
        .collect();
        let fonts =
            openmt2001::texture::TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
                .map_err(|e| e.to_string())?
                .textures[6..8]
                .iter()
                .map(Surface::from_cached_texture)
                .collect();
        let body = image
            .game_data()?
            .get(openmt2001::game_data::front_end::PANEL_COLORS)
            .map_err(|error| error.to_string())?
            .body();
        add_background(&mut closed, &closed_regions, 0, body)?;
        add_background(&mut open, &open_regions, 9, body)?;
        let transition_frames = (1..9)
            .map(|frame| {
                let (mut surfaces, regions) = panel_frame(index, archive, frame)?;
                add_background(&mut surfaces, &regions, frame, body)?;
                Ok((surfaces, regions))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let characters = image
            .game_data()?
            .get(openmt2001::game_data::front_end::CHARACTER_RECORDS)
            .map_err(|error| error.to_string())?;
        let colors = characters.rows.map(|row| row.color);
        let icons = characters.rows.map(|row| row.buttons[0] as usize);
        // 419fa0 installs the 541b00 portrait table in normal/held/hover
        // image slots; the table itself stores normal/hover/held.
        let chat_portraits = characters
            .rows
            .map(|row| [0, 2, 1].map(|state| row.buttons[state] as usize));
        Ok(Self {
            base: [closed, open],
            regions: [closed_regions, open_regions],
            transition_frames,
            generic,
            fonts,
            tab: std::fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
                .map_err(|e| e.to_string())?,
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            chat_art: crate::chat_panel::Art::load(index, archive, body)?,
            colors,
            icons,
            chat_portraits,
            suncolors: openmt2001::lighting::SunColors::parse(
                &std::fs::read(installer.content_join("Standard/SUNCOLS.tga"))
                    .map_err(|e| e.to_string())?,
            )?,
        })
    }
    fn model_regions(&self, frame: usize) -> &[[f32; 4]] {
        if (1..9).contains(&frame)
            && let Some((_, regions)) = self.transition_frames.get(frame - 1)
        {
            regions
        } else {
            &self.regions[usize::from(frame == 9)]
        }
    }
    fn model_surfaces(&self, frame: usize) -> &[crate::ui::Surface] {
        if (1..9).contains(&frame)
            && let Some((surfaces, _)) = self.transition_frames.get(frame - 1)
        {
            surfaces
        } else {
            &self.base[usize::from(frame == 9)]
        }
    }
    pub fn chat_layout(&self) -> &crate::chat_panel::Layout {
        &self.chat_art.layout
    }
    pub fn player_at(&self, view: &View, point: [i32; 2]) -> Option<usize> {
        let slot = self.player_slot_at(view, point)?;
        let values = view.data.values(view.state.mode);
        let amounts: Vec<_> = values.iter().map(|r| r.1).collect();
        Some(values[order(&amounts)[slot]].0)
    }
    fn player_slot_at(&self, view: &View, point: [i32; 2]) -> Option<usize> {
        let [x, y] = point.map(|v| v as f32 * 0.5);
        (0..view.data.rows.len()).find(|&slot| {
            let [l, t, r, b] = self.model_regions(view.model_frame())[59 + slot];
            x >= l && x <= r && y >= t && y <= b
        })
    }
    fn chat_glyphs(&self, text: &[u8]) -> Result<Vec<u8>, String> {
        // 41a510's editor and chat history both draw through 4e7690.
        crate::ui::literal_text(
            &self.tab,
            self.strings.first().ok_or("Missing chat language map")?,
            text,
        )
    }
    pub fn chat_text_width(&self, text: &[u8]) -> Result<i32, String> {
        crate::ui::text_width(&self.tab, &self.chat_glyphs(text)?, 1.)
    }
    pub fn prepare_chat(
        &self,
        renderer: &openmt2001::render::Renderer,
        chat: &openmt2001::network::chat::View,
        panel: &crate::chat_panel::Panel,
        counter: u32,
    ) -> Result<openmt2001::render::PreparedScene, String> {
        let surfaces = self.chat_surfaces(chat, panel, counter)?;
        renderer.prepare(
            &surfaces
                .iter()
                .map(crate::ui::Surface::draw)
                .collect::<Vec<_>>(),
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
    fn chat_surfaces(
        &self,
        chat: &openmt2001::network::chat::View,
        panel: &crate::chat_panel::Panel,
        counter: u32,
    ) -> Result<Vec<crate::ui::Surface>, String> {
        use crate::ui::{self, Surface};
        let mut fonts = self.fonts.clone();
        let mut shapes = Surface::solid();
        let mut surfaces = Vec::new();
        // 452250/452370 draws oldest first, at the normal font size. The
        // newest origin is always (200, 460); long lines reach the screen edge.
        let first_y = 470. - 10. * chat.lines.len() as f32;
        for (row, line) in chat.lines.iter().enumerate() {
            let color = line.color(&self.colors);
            ui::text(
                &mut fonts,
                &self.tab,
                &self.chat_glyphs(&line.text)?,
                [200., first_y + 10. * row as f32, 640., 480.],
                false,
                color,
            )?;
        }
        if panel.open {
            let layout = &self.chat_art.layout;
            surfaces.extend(self.chat_art.base.clone());
            shapes.rect(layout.backing, [self.chat_art.body; 4]);
            shapes.rect(
                layout.title,
                [0xff909090, 0xff909090, 0x80909090, 0x80909090],
            );
            shapes.rect(layout.to, [0xff1f2f75; 4]);
            shapes.rect(layout.input, [0xff1f2f75; 4]);
            ui::text_widget_style4(
                &mut fonts,
                &self.tab,
                self.strings.get(1481).map_or(&[][..], Vec::as_slice),
                layout.title,
                0xffffffff,
            )?;
            ui::text_widget_style3(
                &mut fonts,
                &self.tab,
                self.strings.get(1482).map_or(&[][..], Vec::as_slice),
                layout.to,
                0xffffffff,
            )?;
            use crate::chat_panel::Target;
            for (&bounds, row) in layout.icons.iter().zip(panel.recipient_rows(chat)) {
                let token = chat.snapshot.rows[row].player.token;
                let state = panel.image_state(Target::Recipient(row), layout, chat);
                if let Ok(token) = usize::try_from(token)
                    && let Some(states) = self.chat_portraits.get(token)
                    && let Some(texture) = self.generic.get(states[state])
                {
                    let mut icon = texture.clone();
                    let [l, t, r, b] = bounds;
                    icon.quad(
                        [[l, t], [l, b], [r, b], [r, t]],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                        [0xffffffff; 4],
                    );
                    surfaces.push(icon);
                }
            }
            for (target, id, bounds, textures) in [
                (Target::All, 1483, layout.all, [82, 84, 83]),
                (Target::Cancel, 1761, layout.close, [85, 87, 86]),
            ] {
                let state = panel.image_state(target, layout, chat);
                let mut button = self
                    .generic
                    .get(textures[state])
                    .ok_or("Missing Chat action texture")?
                    .clone();
                let [l, t, r, b] = bounds;
                button.quad(
                    [[l, t], [l, b], [r, b], [r, t]],
                    [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                    [0xffffffff; 4],
                );
                surfaces.push(button);
                ui::text_widget_style4(
                    &mut fonts,
                    &self.tab,
                    self.strings.get(id).map(Vec::as_slice).unwrap_or(&[]),
                    bounds,
                    0xffffffff,
                )?;
            }
            ui::text_entry(
                &mut fonts,
                &mut shapes,
                &self.tab,
                &self.chat_glyphs(&panel.input)?,
                layout.input,
                false,
                true,
                counter,
            )?;
        }
        surfaces.insert(0, shapes);
        surfaces.extend(fonts);
        Ok(surfaces)
    }
    pub fn button_at(&self, state: &State, point: [i32; 2]) -> Option<usize> {
        self.button_at_frame(if state.open { 9 } else { 0 }, point)
    }
    fn button_at_frame(&self, frame: usize, point: [i32; 2]) -> Option<usize> {
        let [x, y] = point.map(|v| v as f32 * 0.5);
        [57, 65, 66]
            .into_iter()
            .enumerate()
            .filter(|(button, _)| frame == 9 || *button == 0)
            .find_map(|(button, region)| {
                let [l, t, r, b] = self.model_regions(frame)[region];
                (x >= l && x <= r && y >= t && y <= b).then_some(button)
            })
    }
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &self,
        renderer: &openmt2001::render::Renderer,
        state: &State,
        players: &[[u8; 440]],
        rows: &[(usize, f32)],
        up: &[bool; 6],
        presentation: &Presentation,
        hover: Option<usize>,
        pressed: Option<usize>,
        toggle: bool,
        selector_colour: u32,
        frame: usize,
        portrait_feedback: Option<(usize, usize)>,
    ) -> Result<openmt2001::render::PreparedScene, String> {
        let mut surfaces = self.surfaces_at_frame(
            state,
            players,
            rows,
            up,
            presentation,
            hover,
            pressed,
            toggle,
            frame,
            portrait_feedback,
        )?;
        self.shade_selector(&mut surfaces, frame == 9, selector_colour);
        let draws: Vec<_> = surfaces.iter().map(crate::ui::Surface::draw).collect();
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
    fn shade_selector(&self, surfaces: &mut [crate::ui::Surface], open: bool, colour: u32) {
        if !open {
            return;
        }
        // Part 55 is the last visible mesh part, immediately before the
        // runtime side gradient. Its authored normals are all +Z. Keep the
        // texture and alpha intact and modulate its RGB, as 4f2580 does.
        let selector = self.base[1].len() - 2;
        let rgb = [16, 8, 0].map(|shift| ((colour >> shift) & 255) as f32 / 255.);
        for vertex in &mut surfaces[selector].vertices {
            vertex[3..6].copy_from_slice(&rgb);
        }
    }
    #[allow(clippy::too_many_arguments)]
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn surfaces(
        &self,
        state: &State,
        players: &[[u8; 440]],
        rows: &[(usize, f32)],
        up: &[bool; 6],
        presentation: &Presentation,
        hover: Option<usize>,
        pressed: Option<usize>,
        toggle: bool,
    ) -> Result<Vec<crate::ui::Surface>, String> {
        self.surfaces_at_frame(
            state,
            players,
            rows,
            up,
            presentation,
            hover,
            pressed,
            toggle,
            if state.open { 9 } else { 0 },
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn surfaces_at_frame(
        &self,
        state: &State,
        players: &[[u8; 440]],
        rows: &[(usize, f32)],
        up: &[bool; 6],
        presentation: &Presentation,
        hover: Option<usize>,
        pressed: Option<usize>,
        toggle: bool,
        frame: usize,
        portrait_feedback: Option<(usize, usize)>,
    ) -> Result<Vec<crate::ui::Surface>, String> {
        use crate::ui::{self, Surface};
        let bounds = self.model_regions(frame);
        let mut surfaces = self.model_surfaces(frame).to_vec();
        let mut solid = Surface::solid();
        let mut fonts = self.fonts.clone();
        let mut row_icons = Vec::new();
        let mut icon = |texture: usize, region: usize| -> Result<(), String> {
            let mut s = self
                .generic
                .get(texture)
                .ok_or("comparison texture index")?
                .clone();
            let [l, t, r, b] = bounds[region];
            s.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(s);
            Ok(())
        };
        if toggle {
            icon(
                88 + if pressed == Some(0) {
                    2
                } else if hover == Some(0) {
                    1
                } else {
                    0
                },
                57,
            )?;
            // Row 8's contour: the open/close glyph (425e10) hides with it.
            icon(if state.open { 71 } else { 72 }, 58)?;
        }
        if frame == 9 {
            icon(
                97 + if pressed == Some(1) {
                    2
                } else if hover == Some(1) {
                    1
                } else {
                    0
                },
                65,
            )?;
            icon(
                101 + if pressed == Some(2) {
                    2
                } else if hover == Some(2) {
                    1
                } else {
                    0
                },
                66,
            )?;
            // Original427154..4271cb, all registered consecutively at68ae28.
            icon([10, 142, 139, 141, 140, 277, 289, 299, 298][state.mode], 56)?;
            // 4269de..4269ff configures font 3, style 3: wrap at the
            // authored label width, with the font W height as line pitch.
            ui::text_widget_style3(
                &mut fonts,
                &self.tab,
                &self.strings[state.label() as usize],
                bounds[67],
                0xffffffff,
            )?;
        }
        let values: Vec<_> = rows.iter().map(|r| r.1).collect();
        let order = order(&values);
        for slot in 0..6 {
            let color = if let Some(&row) = order.get(slot) {
                let (player, _) = rows[row];
                let value = presentation.amounts[row].displayed;
                let p = players.get(player).ok_or("comparison player index")?;
                let character = u32::from_le_bytes(p[0x14c..0x150].try_into().unwrap()) as usize;
                let color = *self
                    .colors
                    .get(character)
                    .ok_or("comparison character index")?;
                let image = portrait_feedback
                    .filter(|&(target, _)| target == player)
                    .map_or(self.icons[character], |(_, phase)| {
                        self.chat_portraits[character][phase]
                    });
                icon(image, 59 + slot)?;
                if frame == 9 {
                    let mut text_bounds = bounds[13 + slot * 7];
                    let [l, t, _, b] = text_bounds;
                    // 426d30 draws the warning above the ordinary cash icon.
                    let warning = presentation.cash_warnings[player].then_some(
                        openmt2001::gameplay_values::panels::COMPARISON_CASH_WARNING_IMAGE,
                    );
                    for texture in std::iter::once(10).chain(warning) {
                        let mut cash = self.generic[texture].clone();
                        cash.quad(
                            [[l, t], [l, b], [l + 12., b], [l + 12., t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [0xffffffff; 4],
                        );
                        row_icons.push(cash);
                    }
                    text_bounds[0] += 13.;
                    let name = &p[0x154..];
                    let name = self.chat_glyphs(name)?;
                    ui::text_fit(&mut fonts, &self.tab, &name, text_bounds, false, 0xffffffff)?;
                    let integer =
                        openmt2001::x87::Sum::from_f32(value).map_or(0, |v| v.ftol_low_word());
                    let mut amount = Vec::new();
                    if matches!(state.mode, 0 | 3 | 4 | 5) {
                        if integer < 0 {
                            amount.push(b'-' - 32);
                        }
                        let left = self.strings[2244].first() == Some(&0x4c);
                        if left {
                            amount.extend_from_slice(&self.strings[2243]);
                        }
                        amount.extend(integer.wrapping_abs().to_string().bytes().map(|b| b - 32));
                        if !left {
                            amount.extend_from_slice(&self.strings[2243]);
                        }
                    } else {
                        amount.extend(integer.to_string().bytes().map(|b| b - 32));
                    }
                    // 426d30 uses the original up-image width for both arrows.
                    // Generic ordinals110/12 are globals68afe0/68ae58.
                    let mut arrow = self.generic[if up[row] { 110 } else { 12 }].clone();
                    let [_, top, right, bottom] = text_bounds;
                    text_bounds[2] -= self.generic[110].width as f32;
                    arrow.quad(
                        [
                            [text_bounds[2], top],
                            [text_bounds[2], bottom],
                            [right, bottom],
                            [right, top],
                        ],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                        [0xffffffff; 4],
                    );
                    row_icons.push(arrow);
                    let target = rows[row].1;
                    let amount_color = if matches!(state.mode, 0 | 3 | 4 | 5)
                        && (target.is_nan() || target < 0.)
                    {
                        openmt2001::gameplay_values::panels::TEXT_PALETTE.colors[6]
                    } else {
                        0xffffffff
                    };
                    ui::text_fit(
                        &mut fonts,
                        &self.tab,
                        &amount,
                        text_bounds,
                        true,
                        amount_color,
                    )?;
                    let mut bar = bounds[17 + slot * 7];
                    let fraction = presentation.bars[slot];
                    bar[2] = bar[0] + (bar[2] - bar[0]) * fraction;
                    let border = bounds[12 + slot * 7];
                    let width = f64::from(border[2] - border[0]).trunc();
                    let alpha = |x: f32| {
                        (((f64::from(border[2]) - f64::from(x)) * 128. / width + 127.).trunc()
                            as u32)
                            .wrapping_shl(24)
                            .wrapping_add(color)
                    };
                    solid.rect(
                        bar,
                        [alpha(bar[0]), alpha(bar[0]), alpha(bar[2]), alpha(bar[2])],
                    );
                }
                color
            } else {
                0x3f3f3f
            };
            if frame == 9 {
                for part in 13..=16 {
                    let b = bounds[part + slot * 7];
                    let border = bounds[12 + slot * 7];
                    let width = f64::from(border[2] - border[0]).trunc();
                    let right = (((f64::from(border[2]) - f64::from(b[2])) * 128. / width + 127.)
                        .trunc() as u32)
                        .wrapping_shl(24)
                        .wrapping_add(color);
                    // 426fa8..426faa adds to the packed 541af0 colour,
                    // including its alpha byte; OR would force opaque rows.
                    let left = color.wrapping_sub(0x01000000);
                    solid.rect(b, [left, left, right, right]);
                }
            }
        }
        surfaces.push(solid);
        surfaces.extend(row_icons);
        surfaces.extend(fonts);
        Ok(surfaces)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn city_press_click_comparison_toggle_arrows_and_six_portraits() {
        use super::*;
        use crate::chat_panel;
        let rect = |i: usize| [i as f32 * 20., 310., i as f32 * 20. + 10., 320.];
        let mut regions = vec![[0.; 4]; 67];
        for (i, index) in [57, 65, 66, 59, 60, 61, 62, 63, 64].into_iter().enumerate() {
            regions[index] = rect(i);
        }
        let mut tga = vec![0; 18 + 384 * 177 * 4];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&384u16.to_le_bytes());
        tga[14..16].copy_from_slice(&177u16.to_le_bytes());
        tga[16] = 32;
        tga[17] = 8;
        tga[18 + (177 - 97) * 384 * 4] = 64;
        tga[18 + (177 - 97) * 384 * 4 + 4] = 192;
        let assets = Assets {
            base: Default::default(),
            regions: [regions.clone(), regions],
            transition_frames: Vec::new(),
            generic: vec![],
            fonts: vec![],
            tab: vec![],
            strings: vec![],
            colors: [0; 10],
            icons: [0; 10],
            suncolors: openmt2001::lighting::SunColors::parse(&tga).unwrap(),
            chat_portraits: [[0; 3]; 10],
            chat_art: chat_panel::Art {
                base: vec![],
                body: 0,
                layout: chat_panel::Layout {
                    title: [0.; 4],
                    backing: [0.; 4],
                    to: [0.; 4],
                    input: [0.; 4],
                    all: [0.; 4],
                    close: [0.; 4],
                    icons: [[0.; 4]; 5],
                },
            },
        };
        let mut view = View::new(Data {
            objective: 0,
            rows: (0..6).map(|i| (i, [i as f32; 9])).collect(),
        });
        view.state.open = false;
        view.transition = crate::ui::PanelTransition::settled(false);
        let point = |i: usize| Some([i as i32 * 40 + 10, 630]);
        assert_eq!(view.click_target(&assets, point(0)), Some(0));
        assert_eq!(view.click_target(&assets, point(1)), None, "closed arrow");
        assert_eq!(
            view.click_target(&assets, point(3)),
            None,
            "closed portrait"
        );
        view.state.open = true;
        view.transition = crate::ui::PanelTransition::settled(true);
        assert_eq!(view.click_target(&assets, point(1)), Some(1));
        assert_eq!(view.click_target(&assets, point(2)), Some(2));
        let mut players = (3..9)
            .map(|i| view.click_target(&assets, point(i)).unwrap())
            .collect::<Vec<_>>();
        players.sort_unstable();
        assert_eq!(players, (3..9).collect::<Vec<_>>());
        view.set_city_view(true);
        assert_eq!(
            view.click_target(&assets, point(0)),
            None,
            "City View hides toggle"
        );
        view.data.rows.clear();
        assert_eq!(
            view.click_target(&assets, point(3)),
            None,
            "missing portrait"
        );
        assert_eq!(
            view.click_target(&assets, Some([370, 900])),
            None,
            "background"
        );
        assert_eq!(view.click_target(&assets, None), None);
    }

    #[test]
    fn long_header_wraps_before_its_last_word_at_full_font_height() {
        use crate::ui::{self, Surface};
        let tab = ui::synthetic_text_font(6, 9);
        // 4269d9/4269e2: font3, style3, authored P_STATS label width.
        let bounds = [0., 0., 93.42059, 30.];
        let text = b"Midwinter's 9pm tolls".map(|b| b - 32);
        let mut pages = [Surface::solid(), Surface::solid()];
        ui::text_widget_style3(&mut pages, &tab, &text, bounds, 0xffffffff).unwrap();
        let vertices = &pages[0].vertices;
        let first = b"Midwinter's 9pm".len();
        assert_eq!(vertices.len(), (text.len() - 1) * 6);
        for (index, glyph) in vertices.as_chunks::<6>().0.iter().enumerate() {
            assert_eq!(glyph[0][1] - glyph[2][1], 9.);
            assert_eq!(glyph[1][0] - glyph[0][0], 6.);
            assert_eq!(glyph[2][1], 5.5 + if index < first { 0. } else { 9. });
        }
        assert_eq!(vertices[first * 6][0], 1.5);
    }

    #[test]
    fn live_snapshot_survives_scene_refresh_and_rejects_old_mode_poll() {
        let data = |value| super::Data {
            objective: 0,
            rows: vec![(0, [value; 9])],
        };
        let mut runtime = super::Runtime::new(data(100.));
        runtime.refresh(data(50.));
        let mut view = super::View::new(data(100.));
        view.apply_live(&runtime.snapshot);
        assert!(!view.up[0][0]);
        let mut refreshed = super::View::new(data(999.));
        refreshed.retain_ui_from(&view);
        assert_eq!(refreshed.data.values(0), vec![(0, 50.)]);
        assert!(!refreshed.up[0][0]);
        refreshed.state.cycle(true);
        refreshed.apply_live(&runtime.snapshot);
        assert_eq!(refreshed.state.mode, 1);
        assert_eq!(refreshed.data.values(0), vec![(0, 50.)]);
        runtime.select(1, data(12.)).unwrap();
        refreshed.apply_live(&runtime.snapshot);
        assert_eq!(refreshed.data.values(1), vec![(0, 12.)]);
        assert!(refreshed.up[1][0]);
    }

    #[test]
    #[ignore = "requires supplied original Comparison mesh and UI assets"]
    fn original_comparison_background_materials() {
        use crate::ui::{self, Surface};
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let dir = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = openmt2001::archive::ArchiveIndex::parse(&dir, archive.len() as u64).unwrap();
        let path = "gamedata2/brand_new_panels/stats_panel.tm";
        let entry = index.find(path).unwrap();
        let mesh = openmt2001::mesh::CachedMesh::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        let regions = openmt2001::ui_mesh::regions(&mesh, 9).unwrap();
        for (name, part) in [("P_STATS_MODE_BACKING1", 4), ("P_STATS_STATS_BACKING", 5)] {
            assert_eq!(regions.iter().find(|r| r.name == name).unwrap().part, part);
            assert_eq!(
                mesh.parts[part].indices.len(),
                12,
                "runtime fill covers a full placeholder quad"
            );
            assert!(
                mesh.texture_names[mesh.parts[part].texture as usize]
                    .eq_ignore_ascii_case("1NEW_MAYA_GREY_BORDER.TT")
            );
        }
        let sun = openmt2001::fixtures::path("SUNCOLS");
        let assets = super::Assets::load(
            &index,
            &archive,
            sun.parent().unwrap().parent().unwrap(),
            &[],
            &exe,
        )
        .unwrap();
        let body = u32::from_le_bytes(
            openmt2001::pe::PeImage::parse(&exe)
                .unwrap()
                .at(0x5362c0, 4)
                .unwrap()
                .try_into()
                .unwrap(),
        );
        // The selector and bar rings are opaque mesh textures, not extra
        // runtime rectangles or sampled screenshot colours.
        let positions = mesh.positions(9).unwrap();
        for (part, source_color, vertex_count) in [
            (55, [0, 23, 111, 255], 6),
            (12, [146, 144, 144, 255], 24),
            (19, [146, 144, 144, 255], 24),
            (26, [146, 144, 144, 255], 24),
            (33, [146, 144, 144, 255], 24),
            (40, [146, 144, 144, 255], 24),
            (47, [146, 144, 144, 255], 24),
        ] {
            let entry = index
                .find(mesh.texture_names[mesh.parts[part].texture as usize])
                .unwrap();
            let texture = openmt2001::texture::TextureSet::parse(
                &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .unwrap();
            assert!(
                texture.textures[0]
                    .texels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| *pixel == source_color)
            );
            let actual = &assets.base[1][if part == 55 { 17 } else { 11 + (part - 12) / 7 }];
            assert_eq!(actual.vertices.len(), vertex_count);
            assert!(actual.alpha.iter().all(|alpha| *alpha == 255));
            // #693 preserves the cached record; #297 changes vertex lighting.
            assert_eq!(actual.pixels.as_slice(), texture.textures[0].texels);
            let expected: Vec<_> = mesh.parts[part]
                .vertex_indices()
                .map(|i| [positions[i][0], -positions[i][1]])
                .collect();
            assert_eq!(
                actual
                    .vertices
                    .iter()
                    .map(|v| [v[0], v[1]])
                    .collect::<Vec<_>>(),
                expected
            );
        }
        // #297: 4b495b/4f0870 retain city lighting for the selector. At 9am
        // the original palette gives blue 206/255, rather than flat white.
        let light = assets.suncolors.sample(9, 0).unwrap();
        let tint = super::selector_colour(&light).unwrap();
        assert_eq!(tint & 255, 206);
        assert_eq!((111. * (tint & 255) as f32 / 255.).round() as u8, 90);
        let label = assets.regions[1][67];
        assert!(((label[2] - label[0]) - 93.42059).abs() < 0.0001);
        let w_height = 4 + usize::from(b'W' - 32) * 44 + 36;
        assert_eq!(
            i32::from_le_bytes(assets.tab[w_height..w_height + 4].try_into().unwrap()),
            9
        );
        let language = openmt2001::packed_language::PackedLanguage::load(
            &openmt2001::fixtures::path("LANGUAGE").join("tycoon"),
        )
        .unwrap();
        let text = language.row(1535).unwrap();
        let (offsets, copy) = openmt2001::prompt_queue::wrap_with_gap(
            &assets.tab,
            text,
            (label[2] - label[0]).trunc() as i32,
            -1,
        )
        .unwrap();
        let rows: Vec<_> = offsets
            .windows(2)
            .map(|r| &copy[r[0]..r[1].saturating_sub(1).min(copy.len())])
            .collect();
        // The player's own title breaks before its last word.
        let last_space = text.iter().rposition(|&glyph| glyph == 0).unwrap();
        assert_eq!(rows, [&text[..last_space], &text[last_space + 1..]]);
        for vertex in mesh.parts[55].vertex_indices() {
            let normal = std::array::from_fn::<_, 3, _>(|axis| {
                f32::from_le_bytes(
                    mesh.normal_bytes[vertex * 12 + axis * 4..vertex * 12 + axis * 4 + 4]
                        .try_into()
                        .unwrap(),
                )
            });
            assert_eq!(normal, [0., 0., 1.], "selector faces share the HUD normal");
        }
        assert_eq!(assets.base[1].len(), 19);
        for (state, frame) in [(0, 0), (1, 9)] {
            let parts: Vec<_> = (0..68).collect();
            let (border, _) = ui::panel_frame_base(&index, &archive, path, &parts, frame).unwrap();
            let submitted = &assets.base[state];
            let offset = usize::from(frame == 9);
            assert_eq!(submitted.len(), border.len() + offset + 1);
            for (actual, original) in submitted[offset..offset + border.len()].iter().zip(&border) {
                assert_eq!(
                    actual.vertices, original.vertices,
                    "retained border geometry/order"
                );
                assert_eq!(actual.pixels, original.pixels, "retained border material");
                assert_eq!(actual.alpha, original.alpha, "retained border opacity");
            }
            let named = openmt2001::ui_mesh::regions(&mesh, frame).unwrap();
            let mut side = Surface::solid();
            let mut backing = Surface::solid();
            for (name, colors) in super::background_palette(frame, body) {
                let bounds = named.iter().find(|r| r.name == name).unwrap().bounds;
                if name == "P_STATS_LEFT_VERT" {
                    side.rect(bounds, colors);
                } else {
                    backing.rect(bounds, colors);
                }
            }
            let actual_side = submitted.last().unwrap();
            assert_eq!(actual_side.vertices, side.vertices);
            assert_eq!(
                actual_side.alpha, side.alpha,
                "intentional gray side gradient retained"
            );
            if frame == 9 {
                let actual = &submitted[0];
                assert_eq!(
                    actual.vertices, backing.vertices,
                    "navy body precedes every border"
                );
                assert_eq!(actual.alpha, [187; 12]);
                assert_eq!(actual.pixels, [255; 4]);
                assert_eq!(actual.draw().mode, openmt2001::render::SurfaceMode::Overlay);
            }
        }
    }
    #[test]
    #[ignore = "private original comparison draw fixture"]
    fn matches_native_background_palette() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_STATS_STYLE")).unwrap();
        assert_eq!(&bytes[..8], b"MTSTATCL");
        let mut at = 8;
        fn word(bytes: &[u8], at: &mut usize) -> u32 {
            let v = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v
        }
        for _ in 0..word(&bytes, &mut at) {
            let frame = word(&bytes, &mut at) as usize;
            let actual = super::background_palette(frame, 0xbb000a28);
            assert_eq!(word(&bytes, &mut at) as usize, actual.len());
            for (name, colors) in actual {
                let length = word(&bytes, &mut at) as usize;
                assert_eq!(name.as_bytes(), &bytes[at..at + length]);
                at += length;
                assert_eq!(colors, std::array::from_fn(|_| word(&bytes, &mut at)));
            }
        }
        assert_eq!(at, bytes.len());
    }

    use super::*;
    #[test]
    #[ignore = "requires original saved city and UI assets"]
    fn comparison_saved_panel_flow() {
        use openmt2001::{
            archive::ArchiveIndex,
            pe::PeImage,
            render::Renderer,
            render_scene::{OriginalAssets, Request, Source, assemble},
        };
        let read = |name| std::fs::read(openmt2001::fixtures::path(name)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build = read("OPENMT2001_BUILD_FILE");
        let image = PeImage::parse(&exe).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let exe_path = openmt2001::fixtures::path("EXE");
        let language = exe_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let off = std::fs::read(language.join("tycoon.off")).unwrap();
        let bin = std::fs::read(language.join("tycoon.bin")).unwrap();
        let mut offset = 0;
        let strings: Vec<_> = off
            .as_chunks::<2>()
            .0
            .iter()
            .map(|n| {
                let len = u16::from_le_bytes(*n) as usize;
                let text = &bin[offset..offset + len];
                offset += len;
                text
            })
            .collect();
        let sun = openmt2001::fixtures::path("SUNCOLS");
        let assets = Assets::load(
            &index,
            &archive,
            sun.parent().unwrap().parent().unwrap(),
            &strings,
            &exe,
        )
        .unwrap();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(target_os = "windows") {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        for (i, name) in ["OPENMT2001_SAVE_ONE", "OPENMT2001_SAVE_TWO"]
            .iter()
            .enumerate()
        {
            let bytes = read(name);
            let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
            let data = Data::from_save(&save, &image, save.clock().unwrap().hour()).unwrap();
            let mut view = View::new(data);
            view.set_environment(&assets, Some((9, 0)), true).unwrap();
            let players: Vec<_> = save.players().unwrap().iter().map(|p| *p.bytes).collect();
            let scene = assemble(Request {
                build_file: &build,
                source: Source::Save(&bytes),
                original: Some(OriginalAssets {
                    executable: &exe,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: None,
                phase: None,
                camera: Some(
                    crate::navigation::Navigation::load(&index, &archive, &exe)
                        .unwrap()
                        .camera,
                ),
                width: crate::frame_target::LOGICAL_SIZE[0],
                height: crate::frame_target::LOGICAL_SIZE[1],
                animated: false,
            })
            .unwrap();
            for mode in 0..9 {
                view.state.mode = mode;
                view.dirty = true;
                view.prepare(&assets, &renderer, &players).unwrap();
                #[cfg(feature = "capture")]
                if let Ok(prefix) = std::env::var("OPENMT2001_COMPARISON_CAPTURE") {
                    crate::capture_test::capture(
                        &renderer,
                        view.prepared.as_ref(),
                        &scene,
                        &format!("{prefix}-{i}-{mode}.png"),
                    );
                }
            }
            let _ = (&scene, i);
            let initial = view.state.mode;
            view.pointer(&assets, Some([350, 630]));
            view.mouse(true);
            view.pointer(&assets, Some([400, 630]));
            view.mouse(false);
            assert_eq!(view.state.mode, initial);
            view.pointer(&assets, Some([350, 630]));
            view.mouse(true);
            view.mouse(false);
            assert_ne!(view.state.mode, initial);
            view.pointer(&assets, Some([30, 630]));
            view.mouse(true);
            view.mouse(false);
            assert!(!view.state.open);
            assert!(!view.contains([200, 700]));
            assert!(view.contains([30, 700]));
            view.prepare(&assets, &renderer, &players).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_COMPARISON_CAPTURE") {
                crate::capture_test::capture(
                    &renderer,
                    view.prepared.as_ref(),
                    &scene,
                    &format!("{prefix}-{i}-closed.png"),
                );
            }
            view.mouse(true);
            view.cancel_press();
            view.mouse(false);
            assert!(!view.state.open);
        }
    }
}

#[cfg(test)]
mod refresh_ui_tests {
    use super::*;
    #[test]
    fn press_refresh_release_activates_existing_comparison_buttons() {
        for button in 0..3 {
            let mut old = View::new(Data {
                objective: 0,
                rows: vec![(0, [1.; 9])],
            });
            old.state.open = true;
            old.hover = Some(button);
            assert_eq!(old.mouse(true), None);
            let mut new = View::new(old.data.clone());
            new.retain_ui_from(&old);
            assert_eq!(new.mouse(false), Some(button));
            assert_eq!(new.mouse(false), None);
        }
    }

    #[test]
    fn press_refresh_release_cancels_hidden_comparison_toggle() {
        let mut old = View::new(Data {
            objective: 0,
            rows: vec![(0, [1.; 9])],
        });
        old.hover = Some(0);
        old.mouse(true);
        old.city_view = true;
        let mut new = View::new(old.data.clone());
        new.retain_ui_from(&old);
        new.city_view = false;
        new.hover = Some(0);
        assert_eq!(new.mouse(false), None);
    }

    #[test]
    fn selected_metric_survives_new_objective_and_values() {
        let mut old = View::new(Data {
            objective: 0,
            rows: vec![(0, [1.; 9])],
        });
        old.state.mode = 4;
        old.state.open = false;
        old.transition = crate::ui::PanelTransition::settled(false);
        old.pressed = Some(2);
        old.hover = Some(2);
        let mut new = View::new(Data {
            objective: 1,
            rows: vec![(1, [42.; 9])],
        });
        assert_eq!(new.state.mode, 6);
        new.retain_ui_from(&old);
        assert_eq!(new.state.mode, 4);
        assert!(!new.state.open);
        assert_eq!(new.data.objective, 1);
        assert_eq!(new.data.values(4), vec![(1, 42.)]);
        assert!(!new.state.enabled[7]);
        // Closed panels have no cycle buttons to retain.
        assert!(new.pressed.is_none() && new.hover.is_none());
        assert!(new.prepared.is_none() && new.dirty);
        old.state.mode = 7;
        old.state.open = true;
        let mut fallback = View::new(new.data.clone());
        fallback.retain_ui_from(&old);
        assert!(fallback.state.open);
        assert_eq!(fallback.state.mode, 6);
        old.state.mode = usize::MAX;
        fallback.retain_ui_from(&old);
        assert_eq!(fallback.state.mode, 6);
    }
}

#[cfg(test)]
#[path = "comparison_draw_tests.rs"]
mod draw_tests;

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    pub fn mouse_admission_test_fixture() -> Self {
        let mut assets = Self::routing_test_fixture();
        let mut regions = vec![[0.; 4]; 67];
        for (i, index) in [57, 65, 66, 59, 60, 61, 62, 63, 64].into_iter().enumerate() {
            regions[index] = [10. + i as f32 * 19., 310., 20. + i as f32 * 19., 320.];
        }
        assets.regions = [regions.clone(), regions];
        assets
    }
    pub fn routing_test_fixture() -> Self {
        Self {
            base: std::array::from_fn(|_| Default::default()),
            regions: std::array::from_fn(|_| Default::default()),
            transition_frames: Vec::new(),
            generic: Default::default(),
            fonts: Default::default(),
            tab: Default::default(),
            strings: Default::default(),
            chat_art: crate::chat_panel::Art {
                base: vec![],
                body: 0,
                layout: crate::chat_panel::Layout {
                    title: [0.; 4],
                    backing: [0.; 4],
                    to: [0.; 4],
                    input: [0.; 4],
                    all: [0.; 4],
                    close: [0.; 4],
                    icons: [[0.; 4]; 5],
                },
            },
            colors: std::array::from_fn(|_| Default::default()),
            icons: std::array::from_fn(|_| Default::default()),
            chat_portraits: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            suncolors: {
                let mut bytes = vec![0; 18 + 384 * 192 * 4];
                bytes[2] = 2;
                bytes[16] = 32;
                bytes[17] = 8;
                bytes[18 + (192 - 97) * 384 * 4] = 64;
                bytes[18 + (192 - 97) * 384 * 4 + 4] = 192;
                bytes[12..14].copy_from_slice(&384u16.to_le_bytes());
                bytes[14..16].copy_from_slice(&192u16.to_le_bytes());
                openmt2001::lighting::SunColors::parse(&bytes).unwrap()
            },
        }
    }
}

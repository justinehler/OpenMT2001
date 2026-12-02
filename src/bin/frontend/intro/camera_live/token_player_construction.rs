//! Token/player setup. Script callbacks receive this exact retained owner.
use super::super::super::{property_child::Caption, visual_construction::ImageRef};
use super::typed_panel::{InputControl, RetainedText};
use super::*;
pub struct Resources<'a> {
    pub regions: [&'a str; values::TOKEN_PLAYER_REGIONS],
    pub captions: [u32; 5],
    pub space: Vec<u8>,
    pub empty: Vec<u8>,
    pub arrow_images: [[ImageRef; 4]; 2],
    pub action_captions: [u32; 2],
    pub initial_name: Vec<u8>,
    pub height_sample: Vec<u8>,
}
pub struct RuntimeResources {
    pub title: u32,
    pub empty_slot: Vec<u8>,
    pub height_sample: Vec<u8>,
    pub difficulty_captions: [u32; 3],
}
#[derive(Clone)]
pub struct Player {
    pub character: i32,
    pub kind: i32,
    pub name: Vec<u8>,
}
#[derive(Default)]
pub struct PlayerWrite {
    pub character: Option<i32>,
    pub kind: Option<i32>,
    pub name: Option<Vec<u8>>,
}
#[derive(Clone)]
pub struct Level {
    pub handle: u64,
    pub custom: bool,
    pub title: Caption,
}
pub trait Host {
    fn player(&mut self, row: usize) -> Result<Player, String>;
    fn write_player(&mut self, row: usize, value: PlayerWrite) -> Result<(), String>;
    fn profile_name(&mut self) -> Result<Vec<u8>, String>;
    fn human_name(&mut self, row: usize) -> Result<Vec<u8>, String>;
    fn character_name(&mut self, character: i32) -> Result<Vec<u8>, String>;
    fn character_information(&mut self, character: i32) -> Result<(Caption, Caption), String>;
    fn level(&mut self) -> Result<Option<Level>, String>;
    fn load_script(
        &mut self,
        level: &Level,
        required: bool,
        screen: &mut TokenPlayer,
        fonts: &mut Fonts,
        resources: &RuntimeResources,
    ) -> Result<bool, String>;
    fn selected_character(&mut self) -> Result<i32, String>;
    fn set_selected_character(&mut self, value: i32) -> Result<(), String>;
    fn mode(&mut self) -> Result<u32, String>;
    fn apply_difficulty(&mut self, index: usize) -> Result<(), String>;
    fn difficulty(&mut self) -> Result<u32, String>;
    fn media_search(&mut self) -> Result<bool, String>;
    fn find_media(&mut self) -> Result<(), String>;
    fn start_city(&mut self) -> Result<(), String>;
    fn reset_players(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn autostart(&mut self) -> Result<bool, String>;
    fn pointer(&mut self) -> Result<[f32; 2], String>;
}
pub struct TokenPlayer {
    pub owner: PanelOwner,
    pub bounds: [[f32; 4]; values::TOKEN_PLAYER_REGIONS],
    pub embedded: [RetainedText; values::TOKEN_PLAYER_TEXTS],
    pub actions: Vec<Box<Action>>,
    pub inputs: Vec<Box<InputControl>>,
    pub modes: [i32; values::TOKEN_PLAYER_SLOTS],
    pub toggles: [i32; values::TOKEN_PLAYER_SLOTS],
    pub saved_characters: [i32; values::TOKEN_PLAYER_SLOTS],
    pub phase: u32,
    pub selected_slot: u32,
    pub started: u8,
    layout_started: bool,
}
impl TokenPlayer {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        let at = registration::entries(Group::Secondary)
            .into_iter()
            .find(|e| e.id == PanelId::Frontend(10))
            .ok_or("Token source identity absent")?
            .object;
        let mut modes = [0; values::TOKEN_PLAYER_SLOTS];
        let mut toggles = modes;
        let mut saved_characters = modes;
        for row in 0..values::TOKEN_PLAYER_SLOTS {
            modes[row] = b.cells.word(at + 0x2240 + row as u32 * 4)? as i32;
            toggles[row] = b.cells.word(at + 0x2258 + row as u32 * 4)? as i32;
            saved_characters[row] = b.cells.word(at + 0x227c + row as u32 * 4)? as i32;
        }
        let phase = b.cells.word(at + 0x22a4)?;
        let selected_slot = b.cells.word(at + 0x22a8)?;
        let started = b.cells.byte(at + 0x22ac)?;
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(10), values::TOKEN_PLAYER_SPAN, None)?,
            bounds: [[0.; 4]; values::TOKEN_PLAYER_REGIONS],
            embedded: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            actions: Vec::new(),
            inputs: Vec::new(),
            modes,
            toggles,
            saved_characters,
            phase,
            selected_slot,
            started,
            layout_started: false,
        })
    }
    fn layout(&mut self, b: &mut Builder, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        if self.layout_started {
            return Err("Token player layout cannot replay".into());
        }
        self.layout_started = true;
        for index in values::TOKEN_PLAYER_REGION_ORDER {
            self.bounds[index] = typed_panel::named(b, self.owner.id, r.regions[index])?;
        }
        for index in 0..values::TOKEN_PLAYER_TEXTS {
            let t = &mut self.embedded[index];
            t.text.style440650(
                values::TOKEN_PLAYER_NOTICE_STYLES[index],
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            t.text
                .extent440900(self.bounds[values::TOKEN_PLAYER_NOTICE_REGIONS[index]])?;
            t.text
                .set_font(f, values::TOKEN_PLAYER_NOTICE_FONTS[index])?;
            t.clear()?;
            t.text.line_mode = 1;
            match index {
                0 => t.text.literal441770_unaligned(f, &r.space, &mut t.x)?,
                1..=5 => t.identifier(f, r.captions[index - 1])?,
                _ => t.text.literal441770_unaligned(f, &r.empty, &mut t.x)?,
            }
            if index == 5 {
                for text in &mut self.embedded[4..6] {
                    text.text.colors[..text.text.group.count as usize]
                        .fill(values::SESSION_CAPTION_COLOR);
                }
            }
            if index == 8 {
                self.embedded[index].text.gap = values::TOKEN_PLAYER_INFORMATION_GAP;
            }
        }
        for (index, &region) in values::TOKEN_PLAYER_ACTION_REGIONS.iter().enumerate() {
            self.owner.child(index as u32);
            self.actions.push(Box::new(Action::new(
                values::TOKEN_PLAYER_ACTION_RGB[index],
            )));
            let v = &mut self.actions.last_mut().unwrap().visual;
            v.initialize442600(self.bounds[region])?;
            let images = if index < 2 {
                r.arrow_images[index]
            } else {
                [ImageRef::Invalid; 4]
            };
            for (offset, image) in values::PANEL_VISUAL_STATE_IMAGE_FIELDS
                .into_iter()
                .zip(images)
            {
                v.images.insert(offset, image);
            }
            v.images.insert(0x348, images[0]);
            v.scalars.insert(0x13c, values::FRONTEND_ACTION_MODE);
            if index < 2 {
                v.caption_literal442a20(f, &r.empty)?;
            } else {
                v.caption_identifier442960(f, r.action_captions[index - 2])?;
            }
            v.caption.extent440900(self.bounds[region])?;
            v.caption.set_font(
                f,
                if index < 2 {
                    values::TOKEN_PLAYER_INPUT_FONT
                } else {
                    1
                },
            )?;
            v.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        for row in 0..values::TOKEN_PLAYER_SLOTS {
            let id = self.owner.input_child(row as u32);
            self.inputs.push(Box::new(InputControl::new(
                id,
                self.bounds[values::TOKEN_PLAYER_INPUT_REGIONS[row]],
            )));
        }
        for input in &mut self.inputs {
            input.set_text(f, &r.initial_name, &r.height_sample)?;
        }
        for input in &mut self.inputs {
            input.max_width = values::TOKEN_PLAYER_INPUT_WIDTH;
            input
                .text
                .text
                .set_font(f, values::TOKEN_PLAYER_INPUT_FONT)?;
        }
        for input in &mut self.inputs {
            input.max_length = values::TOKEN_PLAYER_INPUT_LIMIT;
        }
        for input in &mut self.inputs {
            input.node_disabled = 1;
        }
        self.owner.finish_layout(b)
    }
    pub fn set_character(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
        character: i32,
    ) -> Result<(), String> {
        if row >= values::TOKEN_PLAYER_SLOTS {
            return Err("Token player row outside retained domain".into());
        }
        h.write_player(
            row,
            PlayerWrite {
                character: Some(character),
                ..Default::default()
            },
        )?;
        let player = h.player(row)?;
        if player.kind == values::TOKEN_PLAYER_NO_PLAYER
            || character == values::TOKEN_PLAYER_NO_PLAYER
        {
            return Ok(());
        }
        let name = match player.kind {
            0 => {
                if self.inputs[row].focused {
                    return Ok(());
                }
                h.human_name(row)?
            }
            1 => h.character_name(character)?,
            _ => return Ok(()),
        };
        h.write_player(
            row,
            PlayerWrite {
                name: Some(name.clone()),
                ..Default::default()
            },
        )?;
        self.inputs[row].set_text(f, &name, &r.height_sample)
    }
    pub fn assign_player(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
        kind: i32,
        character: i32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if row >= values::TOKEN_PLAYER_SLOTS {
            return Err("Token assignment outside retained domain".into());
        }
        h.write_player(
            row,
            PlayerWrite {
                kind: Some(kind),
                ..Default::default()
            },
        )?;
        self.set_character(f, h, r, row, character)
    }
    fn candidate(&mut self, h: &mut impl Host, current: i32) -> Result<i32, String> {
        for step in 1..=values::TOKEN_PLAYER_CHARACTER_DOMAIN {
            let candidate = current
                .wrapping_add(values::TOKEN_PLAYER_CHARACTER_DOMAIN)
                .wrapping_add(step)
                % values::TOKEN_PLAYER_CHARACTER_DOMAIN;
            if candidate < 0 {
                return Err("Token character reaches before-table domain".into());
            }
            let mut used = false;
            for row in 0..values::TOKEN_PLAYER_SLOTS {
                if h.player(row)?.character == candidate {
                    used = true;
                    break;
                }
            }
            if !used {
                return Ok(candidate);
            }
        }
        Err("Token character search exhausted source domain".into())
    }
    fn resolve_tokens(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        let mut used = vec![false; values::TOKEN_PLAYER_CHARACTER_DOMAIN as usize];
        let first = h.player(0)?.character;
        *used
            .get_mut(
                usize::try_from(first)
                    .map_err(|_| "Token initial character reaches before-table domain")?,
            )
            .ok_or("Token initial character outside table")? = true;
        for row in 1..values::TOKEN_PLAYER_SLOTS {
            if h.player(row)?.kind != values::TOKEN_PLAYER_NO_PLAYER {
                self.set_character(f, h, r, row, self.saved_characters[row])?;
                let character = h.player(row)?.character;
                let index =
                    usize::try_from(character).map_err(|_| "Token saved character negative")?;
                if *used
                    .get(index)
                    .ok_or("Token saved character outside table")?
                {
                    let candidate = self.candidate(h, character)?;
                    self.set_character(f, h, r, row, candidate)?;
                }
                let character = h.player(row)?.character;
                *used
                    .get_mut(character as usize)
                    .ok_or("Token resolved character outside table")? = true;
            }
        }
        Ok(())
    }
    fn refresh_names(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        for row in 0..values::TOKEN_PLAYER_SLOTS {
            let player = h.player(row)?;
            let name = match player.kind {
                values::TOKEN_PLAYER_NO_PLAYER => {
                    self.modes[row] = 2;
                    r.empty_slot.clone()
                }
                0 => {
                    self.modes[row] = 0;
                    let name = h.profile_name()?;
                    h.write_player(
                        row,
                        PlayerWrite {
                            name: Some(name.clone()),
                            ..Default::default()
                        },
                    )?;
                    name
                }
                1 => {
                    self.modes[row] = 1;
                    let name = h.character_name(player.character)?;
                    h.write_player(
                        row,
                        PlayerWrite {
                            name: Some(name.clone()),
                            ..Default::default()
                        },
                    )?;
                    name
                }
                _ => continue,
            };
            self.inputs[row].set_text(f, &name, &r.height_sample)?;
        }
        Ok(())
    }
    fn show_character(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        row: usize,
    ) -> Result<(), String> {
        if row >= values::TOKEN_PLAYER_SLOTS {
            return Err("Token information row outside retained domain".into());
        }
        self.selected_slot = row as u32;
        let character = h.player(row)?.character;
        let (title, body) = h.character_information(character)?;
        self.embedded[3].clear()?;
        self.embedded[3].append_caption(f, &title)?;
        self.embedded[8].clear()?;
        self.embedded[8].append_caption(f, &body)
    }
    fn submit(&mut self, h: &mut impl Host, g: &mut PointerGroup) -> Result<(), String> {
        if h.media_search()? {
            h.find_media()?;
        }
        for row in 0..values::TOKEN_PLAYER_SLOTS {
            let player = h.player(row)?;
            if player.kind != values::TOKEN_PLAYER_NO_PLAYER
                && player.character == values::TOKEN_PLAYER_NO_PLAYER
            {
                return Ok(());
            }
            let name = self.inputs[row].buffer.clone();
            h.write_player(
                row,
                PlayerWrite {
                    name: Some(name.clone()),
                    ..Default::default()
                },
            )?;
            if name.first().copied().unwrap_or(0) == 0 {
                return Ok(());
            }
        }
        self.hide(g)?;
        h.start_city()
    }
    fn open(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        g: &mut PointerGroup,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        self.started = 0;
        self.selected_slot = 0;
        for row in (0..values::TOKEN_PLAYER_SLOTS).rev() {
            self.modes[row] = 1;
            self.toggles[row] = 1;
        }
        self.modes[0] = 0;
        self.toggles[0] = 1;
        for row in 0..values::TOKEN_PLAYER_SLOTS {
            h.write_player(
                row,
                PlayerWrite {
                    character: Some(values::TOKEN_PLAYER_NO_PLAYER),
                    kind: Some(values::TOKEN_PLAYER_NO_PLAYER),
                    ..Default::default()
                },
            )?;
        }
        self.embedded[0].clear()?;
        self.embedded[0].identifier(f, r.title)?;
        for row in 0..values::TOKEN_PLAYER_SLOTS {
            h.write_player(
                row,
                PlayerWrite {
                    kind: Some(values::TOKEN_PLAYER_NO_PLAYER),
                    ..Default::default()
                },
            )?;
        }
        let level = h.level()?;
        if let Some(level) = &level {
            if !level.custom {
                h.load_script(level, true, self, f, r)?;
                h.write_player(
                    0,
                    PlayerWrite {
                        kind: Some(0),
                        ..Default::default()
                    },
                )?;
                let character = h.selected_character()?;
                self.set_character(f, h, r, 0, character)?;
            } else if !h.load_script(level, false, self, f, r)? {
                h.write_player(
                    0,
                    PlayerWrite {
                        kind: Some(0),
                        ..Default::default()
                    },
                )?;
                self.set_character(f, h, r, 0, 0)?;
            }
        }
        self.resolve_tokens(f, h, r)?;
        self.refresh_names(f, h, r)?;
        self.selected_slot = 0;
        if h.player(0)?.kind != values::TOKEN_PLAYER_NO_PLAYER {
            self.show_character(f, h, 0)?;
        }
        if h.mode()? == 2 {
            h.apply_difficulty(0)?;
        }
        if level.is_some_and(|l| l.custom) {
            self.submit(h, g)?;
        }
        Ok(())
    }
    pub fn show(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        g: &mut PointerGroup,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.open(f, h, g, r)?;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            self.owner.finish_hide(g);
        }
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        g: &mut PointerGroup,
        r: &RuntimeResources,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            1 => self.phase = self.phase.wrapping_add(1),
            4 => {
                let pointer = h.pointer()?;
                for row in 0..values::TOKEN_PLAYER_SLOTS {
                    let b = self.embedded[row + 9].text.bounds;
                    if pointer[0] >= b[0]
                        && pointer[0] <= b[2]
                        && pointer[1] >= b[1]
                        && pointer[1] <= b[3]
                        && h.player(row)?.kind != values::TOKEN_PLAYER_NO_PLAYER
                    {
                        self.show_character(f, h, row)?;
                    }
                }
            }
            11 => {
                if h.autostart()? {
                    self.hide(g)?;
                    h.start_city()?;
                }
                let level = h.level()?.ok_or("Token status requires current level")?;
                self.embedded[6].clear()?;
                self.embedded[6].append_caption(f, &level.title)?;
                self.embedded[7].clear()?;
                if let Some(&caption) = r.difficulty_captions.get(h.difficulty()? as usize) {
                    self.embedded[7].identifier(f, caption)?;
                }
            }
            22 => {
                if (key as usize) < values::TOKEN_PLAYER_SLOTS {
                    let row = key as usize;
                    h.write_player(
                        row,
                        PlayerWrite {
                            name: Some(self.inputs[row].buffer.clone()),
                            ..Default::default()
                        },
                    )?;
                } else if key as usize == values::TOKEN_PLAYER_SLOTS {
                    return Err("Token chat event has no born seventh input owner".into());
                }
            }
            12 => match key {
                0 | 1 => {
                    let old = h.player(0)?.character;
                    let step = if key == 0 {
                        values::TOKEN_PLAYER_LEFT_STEP
                    } else {
                        1
                    };
                    let character = old.wrapping_add(step) % values::TOKEN_PLAYER_CHARACTER_DOMAIN;
                    self.set_character(f, h, r, 0, character)?;
                    self.resolve_tokens(f, h, r)?;
                    let value = h.player(0)?.character;
                    h.set_selected_character(value)?;
                    self.selected_slot = 0;
                    if h.player(0)?.kind != values::TOKEN_PLAYER_NO_PLAYER {
                        self.show_character(f, h, 0)?;
                    }
                }
                2 => {
                    h.reset_players()?;
                    self.hide(g)?;
                    let custom = h
                        .level()?
                        .ok_or("Token back route requires current level")?
                        .custom;
                    let mode = h.mode()?;
                    let target = if custom {
                        values::TOKEN_PLAYER_BACK_PANELS[0]
                    } else {
                        match mode {
                            2 => values::TOKEN_PLAYER_BACK_PANELS[1],
                            1 => values::TOKEN_PLAYER_BACK_PANELS[2],
                            0 => values::TOKEN_PLAYER_BACK_PANELS[3],
                            _ => values::TOKEN_PLAYER_BACK_PANELS[4],
                        }
                    };
                    h.present(PanelId::Frontend(target))?;
                }
                3 => self.submit(h, g)?,
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
}
impl Secondary {
    pub fn token_player(&self) -> Option<&TokenPlayer> {
        self.token_player.as_ref()
    }
    pub fn construct_token_player(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(10)?;
        let result = (|| {
            self.token_player = Some(TokenPlayer::begin(&mut self.builder)?);
            let p = self.token_player.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_token_player(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .token_player
            .as_mut()
            .ok_or("Token player absent")?
            .show(f, h, &mut self.group, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_token_player(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .token_player
            .as_mut()
            .ok_or("Token player absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_token_player(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.token_player
            .as_mut()
            .ok_or("Token player absent")?
            .reset()
    }
    pub fn token_player_event(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .token_player
            .as_mut()
            .ok_or("Token player absent")?
            .event(f, h, &mut self.group, r, code, key);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn token_assign_player(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
        kind: i32,
        character: i32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .token_player
            .as_mut()
            .ok_or("Token player absent")?
            .assign_player(f, h, r, row, kind, character);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "token_player_construction_tests.rs"]
mod tests;

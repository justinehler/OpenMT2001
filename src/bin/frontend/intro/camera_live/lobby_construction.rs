//! Participant lobby. Global player/network owners remain required peers;
//! UI state and every constructed Text/action/input stay in this owner.
use super::super::super::{
    property_child::Caption, ui_graph::WidgetId, visual_construction::ImageRef,
};
use super::typed_panel::{InputControl, RetainedText};
use super::*;
pub struct Resources<'a> {
    pub regions: [&'a str; values::LOBBY_REGIONS],
    pub captions: [u32; 7],
    pub empty: Vec<u8>,
    pub arrow_images: [[ImageRef; 4]; 2],
    pub action_captions: [u32; 2],
}
pub struct RuntimeResources {
    pub placeholder: Vec<u8>,
    pub height_sample: Vec<u8>,
    pub status_ids: [u32; 3],
    pub tick_title: u32,
}
#[derive(Clone)]
pub struct Player {
    pub character: i32,
    pub kind: i32,
    pub name: Vec<u8>,
    pub peer: i32,
    pub difficulty: i32,
}
#[derive(Default)]
pub struct PlayerWrite {
    pub character: Option<i32>,
    pub kind: Option<i32>,
    pub name: Option<Vec<u8>>,
    pub peer: Option<i32>,
}
pub enum Command {
    Cycle {
        row: usize,
        step: i32,
    },
    Join {
        row: usize,
        local: usize,
    },
    Single {
        row: usize,
        player: Player,
        state: i32,
        ready: i32,
    },
    All {
        players: Vec<Player>,
        states: [i32; values::LOBBY_SLOTS],
        ready: [i32; values::LOBBY_SLOTS],
    },
    Launch {
        clock: u32,
        seed: i32,
        options: u32,
    },
}
pub trait Host {
    fn networked(&mut self) -> Result<bool, String>;
    fn is_host(&mut self) -> Result<bool, String>;
    fn local(&mut self) -> Result<usize, String>;
    fn network_type(&mut self) -> Result<u32, String>;
    fn autostart(&mut self) -> Result<bool, String>;
    fn clear_messages(&mut self) -> Result<(), String>;
    fn message(&mut self, text: &[u8], row: usize) -> Result<(), String>;
    fn player(&mut self, row: usize) -> Result<Player, String>;
    fn write_player(&mut self, row: usize, value: PlayerWrite) -> Result<(), String>;
    fn copy_player(&mut self, to: usize, from: usize) -> Result<(), String>;
    fn clear_player(&mut self, row: usize) -> Result<(), String>;
    fn profile_name(&mut self) -> Result<Vec<u8>, String>;
    fn character_name(&mut self, character: i32) -> Result<Vec<u8>, String>;
    fn computer_name(&mut self, row: usize) -> Result<Vec<u8>, String>;
    fn send(&mut self, command: Command) -> Result<(), String>;
    fn roster_peer(&mut self, row: usize, peer: i32) -> Result<(), String>;
    fn session(&mut self, lower: u16, upper: u16) -> Result<(), String>;
    fn scenario_title(&mut self) -> Result<Caption, String>;
    fn scenario_goal(&mut self, fonts: &mut Fonts) -> Result<Caption, String>;
    fn start_city(&mut self) -> Result<(), String>;
    fn modal_visible(&mut self) -> Result<bool, String>;
    fn release_modal(&mut self) -> Result<(), String>;
    fn flush_keyboard(&mut self) -> Result<(), String>;
    fn release_other_key(&mut self, id: WidgetId, fonts: &mut Fonts) -> Result<(), String>;
    fn reset_players(&mut self) -> Result<(), String>;
    fn destroy_network(&mut self) -> Result<(), String>;
    fn disable_timer(&mut self) -> Result<(), String>;
    fn hide_network_menu(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn terminate_network(&mut self) -> Result<(), String>;
    fn search_media(&mut self) -> Result<bool, String>;
    fn find_media(&mut self) -> Result<(), String>;
    fn launch_clock(&mut self) -> Result<u32, String>;
    fn set_launch_clock(&mut self, value: u32) -> Result<(), String>;
    fn set_launch_ready(&mut self) -> Result<(), String>;
    fn launch_seed_options(&mut self) -> Result<(i32, u32), String>;
    fn full_session_mask(&mut self) -> Result<(), String>;
}
pub struct Lobby {
    pub owner: PanelOwner,
    pub bounds: [[f32; 4]; values::LOBBY_REGIONS],
    pub embedded: [RetainedText; values::LOBBY_TEXTS],
    pub actions: Vec<Box<Action>>,
    pub inputs: Vec<Box<InputControl>>,
    pub states: [Option<i32>; values::LOBBY_SLOTS],
    pub ready: [Option<i32>; values::LOBBY_SLOTS],
    pub ticks: u32,
    pub flag2264: Option<u8>,
    started: bool,
}
impl Lobby {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let address = registration::entries(Group::Secondary)
            .into_iter()
            .find(|e| e.id == PanelId::Frontend(3))
            .ok_or("Lobby source identity absent")?
            .object;
        let mut states = [None; values::LOBBY_SLOTS];
        let mut ready = [None; values::LOBBY_SLOTS];
        for row in 0..values::LOBBY_SLOTS {
            states[row] = Some(builder.cells.word(address + 0x2224 + row as u32 * 4)? as i32);
            ready[row] = Some(builder.cells.word(address + 0x223c + row as u32 * 4)? as i32);
        }
        let ticks = builder.cells.word(address + 0x2260)?;
        let flag2264 = Some(builder.cells.byte(address + 0x2264)?);
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Frontend(3), values::LOBBY_SPAN, None)?,
            bounds: [[0.; 4]; values::LOBBY_REGIONS],
            embedded: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            actions: Vec::new(),
            inputs: Vec::new(),
            states,
            ready,
            ticks,
            flag2264,
            started: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Lobby layout cannot replay".into());
        }
        self.started = true;
        for &index in &values::LOBBY_REGION_ORDER {
            self.bounds[index] = typed_panel::named(builder, self.owner.id, r.regions[index])?;
        }
        for index in 0..values::LOBBY_NOTICE_REGIONS.len() {
            let t = &mut self.embedded[index];
            t.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            t.text
                .extent440900(self.bounds[values::LOBBY_NOTICE_REGIONS[index]])?;
            t.text.set_font(fonts, values::LOBBY_NOTICE_FONTS[index])?;
            t.clear()?;
            t.text.line_mode = 1;
            if index < r.captions.len() {
                t.identifier(fonts, r.captions[index])?;
            } else {
                t.text.literal441770_unaligned(fonts, &r.empty, &mut t.x)?;
            }
            if index == r.captions.len() - 1 {
                for target in values::LOBBY_COLOR_TEXTS {
                    let t = &mut self.embedded[target].text;
                    t.colors[..t.group.count as usize].fill(values::SESSION_CAPTION_COLOR);
                }
            }
        }
        for (index, &region) in values::LOBBY_ACTION_REGIONS.iter().enumerate() {
            self.owner.child(index as u32);
            self.actions
                .push(Box::new(Action::new(if index < values::LOBBY_READY_END {
                    [0; 3]
                } else {
                    values::LOBBY_ACTION_RGB[index - values::LOBBY_READY_END]
                })));
            let v = &mut self.actions.last_mut().unwrap().visual;
            v.initialize442600(self.bounds[region])?;
            let images = if index < values::LOBBY_ARROW_END {
                r.arrow_images[index % 2]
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
            if index < values::LOBBY_READY_END {
                v.caption_literal442a20(fonts, &r.empty)?;
            } else {
                v.caption_identifier442960(
                    fonts,
                    r.action_captions[index - values::LOBBY_READY_END],
                )?;
            }
            v.caption.extent440900(self.bounds[region])?;
            v.caption.set_font(
                fonts,
                if index < values::LOBBY_READY_END {
                    values::LOBBY_NAME_FONT
                } else {
                    values::LOBBY_CHAT_FONT
                },
            )?;
            v.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        for row in 0..values::LOBBY_SLOTS {
            let id = self.owner.input_child(row as u32);
            self.inputs.push(Box::new(InputControl::new(
                id,
                self.bounds[values::LOBBY_INPUT_REGIONS[row]],
            )));
            self.inputs.last_mut().unwrap().enabled = 1;
        }
        for input in &mut self.inputs {
            input.max_width = values::LOBBY_INPUT_WIDTH;
            input.text.text.set_font(fonts, values::LOBBY_NAME_FONT)?;
        }
        for input in &mut self.inputs {
            input.max_length = values::LOBBY_INPUT_LIMIT;
        }
        let row = values::LOBBY_SLOTS;
        let id = self.owner.input_child(row as u32);
        self.inputs.push(Box::new(InputControl::new(
            id,
            self.bounds[values::LOBBY_INPUT_REGIONS[row]],
        )));
        let input = self.inputs.last_mut().unwrap();
        input.max_width = values::LOBBY_CHAT_WIDTH;
        input.max_length = values::LOBBY_CHAT_LIMIT;
        input.enabled = 1;
        input.text.text.set_font(fonts, values::LOBBY_CHAT_FONT)?;
        self.owner.finish_layout(builder)
    }
    fn client(host: &mut impl Host) -> Result<bool, String> {
        Ok(host.networked()? && !host.is_host()?)
    }
    fn local(host: &mut impl Host) -> Result<usize, String> {
        let row = host.local()?;
        if row >= values::LOBBY_SLOTS {
            return Err("Lobby local slot outside retained domain".into());
        }
        Ok(row)
    }
    fn state(&self, row: usize) -> Result<i32, String> {
        self.states
            .get(row)
            .copied()
            .flatten()
            .ok_or("Lobby slot state unwritten".into())
    }
    fn readiness(&self, row: usize) -> Result<i32, String> {
        self.ready
            .get(row)
            .copied()
            .flatten()
            .ok_or("Lobby ready word unwritten".into())
    }
    fn release_key(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        if let Some(old) = group.key_target {
            if let Some(input) = self.inputs.iter_mut().find(|i| i.id == old) {
                host.flush_keyboard()?;
                input.release(fonts)?;
            } else {
                host.release_other_key(old, fonts)?;
            }
        }
        group.key_target = None;
        Ok(())
    }
    fn focus(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
        row: usize,
    ) -> Result<(), String> {
        self.inputs[row].focus();
        self.release_key(fonts, host, group)?;
        group.key_target = Some(self.inputs[row].id);
        self.inputs[row].focus();
        host.flush_keyboard()?;
        self.inputs[row].refresh(fonts)
    }
    fn initialize_slots(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        self.flag2264 = Some(0);
        host.clear_messages()?;
        for input in self.inputs.iter_mut().take(values::LOBBY_SLOTS) {
            input.set_text(fonts, &r.placeholder, &r.height_sample)?;
        }
        for row in (0..values::LOBBY_SLOTS).rev() {
            self.states[row] = Some(values::LOBBY_OPEN);
            self.ready[row] = Some(0);
        }
        for row in 0..values::LOBBY_SLOTS {
            host.write_player(
                row,
                PlayerWrite {
                    character: Some(values::LOBBY_NO_PLAYER),
                    kind: Some(values::LOBBY_NO_PLAYER),
                    name: Some(r.placeholder.clone()),
                    peer: Some(0),
                },
            )?;
        }
        self.actions[values::LOBBY_LAUNCH]
            .visual
            .scalars
            .insert(0x1c, u32::from(!Self::client(host)?));
        self.focus(fonts, host, group, values::LOBBY_SLOTS)?;
        self.actions[values::LOBBY_LAUNCH].set_disabled(true);
        Ok(())
    }
    pub fn show(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.initialize_slots(fonts, host, group, r)?;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.owner.begin_hide()? {
            if !host.autostart()? {
                self.initialize_slots(fonts, host, group, r)?;
            }
            if host.modal_visible()? {
                host.release_modal()?;
            }
            self.release_key(fonts, host, group)?;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    fn refresh_controls(&mut self, host: &mut impl Host) -> Result<(), String> {
        for row in (0..values::LOBBY_SLOTS).rev() {
            let shown = self.state(row)? != values::LOBBY_COMPUTER;
            self.actions[values::LOBBY_SLOT_END + row]
                .visual
                .scalars
                .insert(0x1c, u32::from(shown));
        }
        let local = Self::local(host)?;
        self.actions[values::LOBBY_SLOT_END + local].set_disabled(false);
        for action in self.actions.iter_mut().take(values::LOBBY_ARROW_END) {
            action.visual.scalars.insert(0x1c, 0);
        }
        if !Self::client(host)? {
            self.ready[local] = Some(1);
            for row in (0..values::LOBBY_SLOTS).rev() {
                if self.state(row)? == values::LOBBY_COMPUTER {
                    self.actions[row * 2].visual.scalars.insert(0x1c, 1);
                    self.actions[row * 2 + 1].visual.scalars.insert(0x1c, 1);
                }
            }
        }
        self.actions[local * 2].visual.scalars.insert(0x1c, 1);
        self.actions[local * 2 + 1].visual.scalars.insert(0x1c, 1);
        if Self::client(host)? && self.readiness(local)? != 0 {
            self.actions[local * 2].visual.scalars.insert(0x1c, 0);
            self.actions[local * 2 + 1].visual.scalars.insert(0x1c, 0);
        }
        Ok(())
    }
    fn status(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<bool, String> {
        let mut active = 0;
        let mut valid = true;
        for row in 0..values::LOBBY_SLOTS {
            let state = self.state(row)?;
            if state == values::LOBBY_COMPUTER {
                active += 1;
            }
            if state == values::LOBBY_HUMAN {
                if self.readiness(row)? != 1 {
                    self.actions[values::LOBBY_LAUNCH].set_disabled(true);
                    self.embedded[9].clear()?;
                    self.embedded[9].identifier(fonts, r.status_ids[0])?;
                    valid = false;
                    return Ok(valid);
                }
                active += 1;
            }
        }
        self.embedded[9].clear()?;
        if Self::client(host)? {
            self.embedded[9].identifier(fonts, r.status_ids[1])?;
        } else {
            self.actions[values::LOBBY_LAUNCH].set_disabled(active <= 1);
            self.embedded[9].identifier(fonts, r.status_ids[if active > 1 { 2 } else { 0 }])?;
        }
        Ok(valid)
    }
    fn character(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
        character: i32,
    ) -> Result<(), String> {
        host.write_player(
            row,
            PlayerWrite {
                character: Some(character),
                ..Default::default()
            },
        )?;
        let player = host.player(row)?;
        if player.kind == values::LOBBY_NO_PLAYER || character == values::LOBBY_NO_PLAYER {
            return Ok(());
        }
        let name = match player.kind {
            values::LOBBY_HUMAN => {
                if self.inputs[row].focused {
                    return Ok(());
                }
                host.profile_name()?
            }
            values::LOBBY_COMPUTER => host.character_name(character)?,
            _ => return Ok(()),
        };
        host.write_player(
            row,
            PlayerWrite {
                name: Some(name.clone()),
                ..Default::default()
            },
        )?;
        self.inputs[row].set_text(fonts, &name, &r.height_sample)
    }
    fn unused_character(
        &mut self,
        host: &mut impl Host,
        current: i32,
        step: i32,
    ) -> Result<i32, String> {
        let mut offset = values::LOBBY_CHARACTERS;
        for _ in 0..values::LOBBY_CHARACTERS {
            offset = offset.wrapping_add(step);
            let candidate = current.wrapping_add(offset) % values::LOBBY_CHARACTERS;
            if candidate < 0 {
                return Err("Lobby character reaches negative native table domain".into());
            }
            let mut used = false;
            for row in 0..values::LOBBY_SLOTS {
                if host.player(row)?.character == candidate {
                    used = true;
                    break;
                }
            }
            if !used {
                return Ok(candidate);
            }
        }
        Err("Lobby character search has no source-domain candidate".into())
    }
    fn duplicates(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        let mut used = vec![false; values::LOBBY_CHARACTERS as usize];
        let first = host.player(0)?.character;
        let slot = used
            .get_mut(
                usize::try_from(first)
                    .map_err(|_| "Lobby duplicate scan reaches before-table character")?,
            )
            .ok_or("Lobby duplicate character outside table")?;
        *slot = true;
        for row in 1..values::LOBBY_SLOTS {
            let player = host.player(row)?;
            if player.kind != values::LOBBY_NO_PLAYER {
                let character = usize::try_from(player.character)
                    .map_err(|_| "Lobby duplicate scan reaches before-table character")?;
                if *used
                    .get(character)
                    .ok_or("Lobby duplicate character outside table")?
                {
                    let candidate = self.unused_character(host, player.character, 1)?;
                    self.character(fonts, host, r, row, candidate)?;
                }
                let character = host.player(row)?.character;
                *used
                    .get_mut(character as usize)
                    .ok_or("Lobby duplicate character outside table")? = true;
            }
        }
        Ok(())
    }
    fn send(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
    ) -> Result<(), String> {
        if Self::client(host)? {
            let player = host.player(row)?;
            host.send(Command::Single {
                row,
                player,
                state: self.state(row)?,
                ready: self.readiness(row)?,
            })?;
        } else {
            self.duplicates(fonts, host, r)?;
            let mut players = Vec::new();
            let mut states = [0; values::LOBBY_SLOTS];
            let mut ready = [0; values::LOBBY_SLOTS];
            for row in 0..values::LOBBY_SLOTS {
                let player = host.player(row)?;
                host.roster_peer(row, player.peer)?;
                players.push(player);
                states[row] = self.state(row)?;
                ready[row] = self.readiness(row)?;
            }
            host.send(Command::All {
                players,
                states,
                ready,
            })?;
        }
        Ok(())
    }
    fn session(&mut self, host: &mut impl Host) -> Result<(), String> {
        if host.network_type()? == 0 {
            let mut lower = 0u16;
            let mut upper = values::LOBBY_SLOTS as u16;
            for row in 0..values::LOBBY_SLOTS {
                match self.state(row)? {
                    values::LOBBY_OPEN => {}
                    values::LOBBY_CLOSED => upper = upper.wrapping_sub(1),
                    _ => lower = lower.wrapping_add(1),
                }
            }
            host.session(lower, upper)?;
        }
        Ok(())
    }
    pub fn update(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
        peer: i32,
        name: Vec<u8>,
        character: i32,
        state: i32,
        ready: i32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if row >= values::LOBBY_SLOTS {
            return Err("Lobby update row outside retained domain".into());
        }
        let kind = match state {
            values::LOBBY_HUMAN => Some(values::LOBBY_HUMAN),
            values::LOBBY_COMPUTER => Some(values::LOBBY_COMPUTER),
            values::LOBBY_OPEN | values::LOBBY_CLOSED => Some(values::LOBBY_NO_PLAYER),
            _ => None,
        };
        host.write_player(
            row,
            PlayerWrite {
                kind,
                character: Some(character),
                peer: Some(peer),
                name: None,
            },
        )?;
        self.character(fonts, host, r, row, character)?;
        self.ready[row] = Some(ready);
        self.states[row] = Some(state);
        host.write_player(
            row,
            PlayerWrite {
                name: Some(name.clone()),
                ..Default::default()
            },
        )?;
        self.inputs[row].set_text(fonts, &name, &r.height_sample)?;
        let local = Self::local(host)?;
        for index in 0..values::LOBBY_SLOTS {
            self.inputs[index].node_disabled = u8::from(index != local);
        }
        if host.player(local)?.character == values::LOBBY_NO_PLAYER {
            let candidate = self.unused_character(host, values::LOBBY_NO_PLAYER, 1)?;
            self.character(fonts, host, r, local, candidate)?;
            let name = host.profile_name()?;
            host.write_player(
                local,
                PlayerWrite {
                    name: Some(name),
                    ..Default::default()
                },
            )?;
            self.send(fonts, host, r, local)?;
        }
        self.refresh_controls(host)?;
        if host.network_type()? == 0 && !Self::client(host)? {
            self.session(host)?;
        }
        self.status(fonts, host, r)?;
        Ok(())
    }
    pub fn event(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
        r: &RuntimeResources,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            1 => self.ticks = self.ticks.wrapping_add(1),
            11 => {
                self.status(fonts, host, r)?;
                if Self::client(host)? && host.autostart()? {
                    self.hide(fonts, host, group, r)?;
                    host.start_city()?;
                }
                self.embedded[0].clear()?;
                self.embedded[0].identifier(fonts, r.tick_title)?;
                let title = host.scenario_title()?;
                self.embedded[7].clear()?;
                self.embedded[7].append_caption(fonts, &title)?;
                let goal = host.scenario_goal(fonts)?;
                self.embedded[8].clear()?;
                self.embedded[8].append_caption(fonts, &goal)?;
            }
            22 => {
                let row = key as usize;
                if row < values::LOBBY_SLOTS {
                    host.write_player(
                        row,
                        PlayerWrite {
                            name: Some(self.inputs[row].buffer.clone()),
                            ..Default::default()
                        },
                    )?;
                    self.send(fonts, host, r, row)?;
                } else if row == values::LOBBY_SLOTS {
                    let local = Self::local(host)?;
                    host.message(&self.inputs[row].buffer, local)?;
                    self.inputs[row].set_text(fonts, b"", &r.height_sample)?;
                    self.focus(fonts, host, group, row)?;
                }
            }
            12 => {
                if (key as usize) < values::LOBBY_ARROW_END {
                    let row = key as usize / 2;
                    if self.readiness(row)? != 0 && Self::client(host)? {
                        return Ok(());
                    }
                    host.send(Command::Cycle {
                        row,
                        step: if key % 2 == 0 { -1 } else { 1 },
                    })?;
                } else if (key as usize) < values::LOBBY_SLOT_END {
                    if Self::client(host)? {
                        return Ok(());
                    }
                    let row = key as usize - values::LOBBY_ARROW_END;
                    let local = Self::local(host)?;
                    if local == row {
                        return Ok(());
                    }
                    match self.state(row)? {
                        values::LOBBY_CLOSED => {
                            self.states[row] = Some(values::LOBBY_OPEN);
                            host.write_player(
                                row,
                                PlayerWrite {
                                    character: Some(values::LOBBY_NO_PLAYER),
                                    kind: Some(values::LOBBY_NO_PLAYER),
                                    peer: Some(values::LOBBY_NO_PLAYER),
                                    name: None,
                                },
                            )?;
                            self.character(fonts, host, r, row, values::LOBBY_NO_PLAYER)?;
                            self.ready[row] = Some(0);
                            host.write_player(
                                row,
                                PlayerWrite {
                                    name: Some(r.placeholder.clone()),
                                    ..Default::default()
                                },
                            )?;
                            self.inputs[row].set_text(fonts, &r.placeholder, &r.height_sample)?;
                            self.refresh_controls(host)?;
                            if !Self::client(host)? {
                                self.session(host)?;
                            }
                            self.send(fonts, host, r, row)?;
                            host.write_player(
                                row,
                                PlayerWrite {
                                    kind: Some(values::LOBBY_NO_PLAYER),
                                    ..Default::default()
                                },
                            )?;
                            self.refresh_controls(host)?;
                            return Ok(());
                        }
                        values::LOBBY_HUMAN | values::LOBBY_OPEN => {
                            if self.state(row)? == values::LOBBY_HUMAN {
                                host.send(Command::Join { row, local })?;
                            }
                            let name = host.computer_name(row)?;
                            self.update(
                                fonts,
                                host,
                                r,
                                row,
                                values::LOBBY_NO_PLAYER,
                                name,
                                values::LOBBY_NO_PLAYER,
                                values::LOBBY_COMPUTER,
                                1,
                            )?;
                            let current = host.player(row)?.character;
                            let candidate = self.unused_character(host, current, 1)?;
                            self.character(fonts, host, r, row, candidate)?;
                            self.send(fonts, host, r, row)?;
                            self.refresh_controls(host)?;
                            return Ok(());
                        }
                        values::LOBBY_COMPUTER => {
                            let state = if host.network_type()? == 0 {
                                values::LOBBY_CLOSED
                            } else {
                                values::LOBBY_OPEN
                            };
                            self.update(
                                fonts,
                                host,
                                r,
                                row,
                                values::LOBBY_NO_PLAYER,
                                Vec::new(),
                                values::LOBBY_NO_PLAYER,
                                state,
                                0,
                            )?;
                            self.send(fonts, host, r, row)?;
                        }
                        _ => {}
                    }
                    self.refresh_controls(host)?;
                } else if (key as usize) < values::LOBBY_READY_END {
                    let local = Self::local(host)?;
                    if local == key as usize - values::LOBBY_SLOT_END {
                        self.ready[local] = Some(self.readiness(local)?.wrapping_add(1) & 1);
                        self.send(fonts, host, r, local)?;
                    }
                    self.refresh_controls(host)?;
                } else if key as usize == values::LOBBY_CANCEL {
                    if host.networked()? {
                        if !host.is_host()? {
                            host.reset_players()?;
                            if host.network_type()? != 0 {
                                return Ok(());
                            }
                            host.destroy_network()?;
                            host.disable_timer()?;
                            host.hide_network_menu()?;
                            host.present(PanelId::Frontend(values::LOBBY_CANCEL_PANELS[0]))?;
                            return Ok(());
                        }
                        host.terminate_network()?;
                        return Ok(());
                    }
                    self.hide(fonts, host, group, r)?;
                    host.present(PanelId::Frontend(values::LOBBY_CANCEL_PANELS[1]))?;
                } else if key as usize == values::LOBBY_LAUNCH {
                    if host.search_media()? {
                        host.find_media()?;
                    }
                    for row in 0..values::LOBBY_SLOTS {
                        let player = host.player(row)?;
                        if player.kind != values::LOBBY_NO_PLAYER
                            && player.character == values::LOBBY_NO_PLAYER
                        {
                            return Ok(());
                        }
                        host.write_player(
                            row,
                            PlayerWrite {
                                name: Some(self.inputs[row].buffer.clone()),
                                ..Default::default()
                            },
                        )?;
                        let player = host.player(row)?;
                        if player.kind != values::LOBBY_NO_PLAYER
                            && (player.name.first().copied().unwrap_or(0) == 0
                                || self.readiness(row)? != 1)
                        {
                            return Ok(());
                        }
                    }
                    if Self::client(host)? {
                        return Ok(());
                    }
                    for row in 0..values::LOBBY_SLOTS {
                        if host.player(row)?.kind == values::LOBBY_NO_PLAYER {
                            for from in row + 1..values::LOBBY_SLOTS {
                                if host.player(from)?.kind != values::LOBBY_NO_PLAYER {
                                    host.copy_player(row, from)?;
                                    host.clear_player(from)?;
                                    self.states[row] = self.states[from];
                                    self.states[from] = Some(values::LOBBY_OPEN);
                                    break;
                                }
                            }
                        }
                    }
                    self.send(fonts, host, r, 0)?;
                    host.set_launch_ready()?;
                    self.session(host)?;
                    let clock = host.launch_clock()?;
                    host.set_launch_clock(clock)?;
                    let (seed, options) = host.launch_seed_options()?;
                    if host.network_type()? == 0 {
                        host.full_session_mask()?;
                    }
                    host.send(Command::Launch {
                        clock,
                        seed,
                        options,
                    })?;
                    self.hide(fonts, host, group, r)?;
                    host.start_city()?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
impl Secondary {
    pub fn lobby(&self) -> Option<&Lobby> {
        self.lobby.as_ref()
    }
    pub fn construct_lobby(&mut self, fonts: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        self.admit(3)?;
        let result = (|| {
            self.lobby = Some(Lobby::begin(&mut self.builder)?);
            let lobby = self.lobby.as_mut().unwrap();
            lobby.layout(&mut self.builder, fonts, r)?;
            Self::register(&mut self.group, &mut lobby.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_lobby(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result =
            self.lobby
                .as_mut()
                .ok_or("Lobby absent")?
                .show(fonts, host, &mut self.group, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_lobby(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result =
            self.lobby
                .as_mut()
                .ok_or("Lobby absent")?
                .hide(fonts, host, &mut self.group, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn lobby_event(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self.lobby.as_mut().ok_or("Lobby absent")?.event(
            fonts,
            host,
            &mut self.group,
            r,
            code,
            key,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn lobby_update(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
        peer: i32,
        name: Vec<u8>,
        character: i32,
        state: i32,
        ready: i32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .lobby
            .as_mut()
            .ok_or("Lobby absent")?
            .update(fonts, host, r, row, peer, name, character, state, ready);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_lobby(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.lobby.as_mut().ok_or("Lobby absent")?.reset()
    }
}
#[cfg(test)]
#[path = "lobby_construction_tests.rs"]
mod tests;

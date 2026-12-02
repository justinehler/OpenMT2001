//! Chat construction owns its two embedded labels, seven Visuals and input.
use super::super::super::visual_construction::{ImageRef, Visual};
use super::{typed_panel::*, *};
pub struct Action {
    pub key: u32,
    pub visual: Visual,
    pub visible: bool,
}
pub struct Player {
    pub local: bool,
    /// Normal, pressed, disabled images from the caller's retained image table.
    pub images: [ImageRef; 3],
}
/// Real external side effects are required at show/hide, not successful stubs.
/// Input focus replaces the old keyboard target and flushes queued keys.
pub trait Host {
    fn disable_controls(&mut self) -> Result<(), String>;
    fn enable_control(&mut self, key: u32, children: bool) -> Result<(), String>;
    fn enable_all_controls(&mut self) -> Result<(), String>;
    fn suppress_hotkeys(&mut self, value: bool) -> Result<(), String>;
    fn focus_input(&mut self, id: WidgetId) -> Result<(), String>;
    fn flush_keyboard(&mut self) -> Result<(), String>;
    fn clear_keyboard_target(&mut self) -> Result<(), String>;
}
pub struct Chat {
    pub owner: PanelOwner,
    pub layout: Option<crate::chat_panel::Layout>,
    pub labels: [RetainedText; 2],
    pub actions: Vec<Box<Action>>,
    pub recipients: [bool; values::CHAT_RECIPIENTS],
    pub recipient_slots: [Option<usize>; values::CHAT_ICON_SLOTS],
    pub input: Option<Box<InputControl>>,
}
impl Chat {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::OtherPrimary(3), 0x80c, None)?,
            layout: None,
            labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            actions: Vec::new(),
            recipients: [false; values::CHAT_RECIPIENTS],
            recipient_slots: [None; values::CHAT_ICON_SLOTS],
            input: None,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        images: [[ImageRef; 3]; 2],
    ) -> Result<(), String> {
        if self.layout.is_some() {
            return Err("Chat layout cannot replay".into());
        }
        self.layout = Some(crate::chat_panel::Layout::resolve(|name| {
            named(builder, self.owner.id, name)
        })?);
        let layout = self.layout.as_ref().unwrap();
        for (index, bounds) in [layout.title, layout.to].into_iter().enumerate() {
            let label = &mut self.labels[index];
            label.text.style440650(
                if index == 0 {
                    values::PANEL_CENTER_STYLE
                } else {
                    values::PANEL_LEFT_STYLE
                },
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            label.text.extent440900(bounds)?;
            label.text.set_font(fonts, values::CHAT_FONT)?;
            label.clear()?;
            label.text.visible = 1;
            label.identifier(fonts, values::CHAT_LABEL_TEXT[index])?;
        }
        let bounds = std::iter::once(layout.all)
            .chain([layout.close])
            .chain(layout.icons)
            .collect::<Vec<_>>();
        for (index, (key, bounds)) in values::CHAT_ACTION_KEYS.into_iter().zip(bounds).enumerate() {
            self.owner.child(key);
            self.actions.push(Box::new(Action {
                key,
                visual: Visual::normal_fields(),
                visible: false,
            }));
            let action = self.actions.last_mut().unwrap();
            let v = &mut action.visual;
            v.initialize442600(bounds)?;
            let images = images.get(index).copied().unwrap_or([ImageRef::Invalid; 3]);
            for (offset, image) in [0x300, 0x304, 0x308, 0x30c, 0x310, 0x348].into_iter().zip([
                images[0],
                images[1],
                ImageRef::Invalid,
                images[2],
                ImageRef::Invalid,
                images[0],
            ]) {
                v.images.insert(offset, image);
            }
            v.scalars.insert(0x13c, 3);
            if let Some(id) = values::CHAT_ACTION_TEXT.get(index) {
                v.caption_identifier442960(fonts, *id)?;
            } else {
                v.caption_literal442a20(fonts, b"")?;
            }
            v.caption.extent440900(bounds)?;
            v.caption.set_font(fonts, values::CHAT_FONT)?;
            v.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            action.visible = true;
        }
        let id = self.owner.input_child(0);
        self.input = Some(Box::new(InputControl::new(
            id,
            self.layout.as_ref().unwrap().input,
        )));
        let input = self.input.as_mut().unwrap();
        input.max_width = values::CHAT_INPUT_WIDTH;
        input.max_length = values::CHAT_INPUT_LENGTH;
        input.enabled = 1;
        input.text.text.set_font(fonts, values::CHAT_FONT)?;
        self.owner.finish_layout(builder)
    }
    pub fn refresh_recipients(&mut self, players: &[Player]) -> Result<(), String> {
        if players.len() > self.recipients.len() {
            return Err("Chat player count outside source recipients".into());
        }
        for action in &mut self.actions[2..] {
            action.visible = false;
        }
        self.recipient_slots.fill(None);
        let mut slot = 0;
        for (index, player) in players.iter().enumerate().rev() {
            if self.recipients[index] && !player.local {
                let action = self
                    .actions
                    .get_mut(slot + 2)
                    .ok_or("Chat has too many nonlocal recipients")?;
                action.visible = true;
                for (offset, image) in [0x300, 0x304, 0x308, 0x30c, 0x310, 0x348].into_iter().zip([
                    player.images[0],
                    player.images[1],
                    ImageRef::Invalid,
                    player.images[2],
                    ImageRef::Invalid,
                    player.images[0],
                ]) {
                    action.visual.images.insert(offset, image);
                }
                self.recipient_slots[slot] = Some(index);
                slot += 1;
            }
        }
        Ok(())
    }
    pub fn show(
        &mut self,
        group: &mut PointerGroup,
        host: &mut impl Host,
        players: &[Player],
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.recipients.fill(false);
            self.refresh_recipients(players)?;
            host.disable_controls()?;
            for key in values::CHAT_ENABLED_CONTROLS {
                host.enable_control(key, false)?;
            }
            host.enable_control(values::CHAT_ENABLED_TREE, true)?;
            host.suppress_hotkeys(false)?;
            let input = self.input.as_mut().ok_or("Chat input absent")?;
            input.focus();
            host.focus_input(input.id)?;
            group.key_target = Some(input.id);
            input.refresh(fonts)?;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(
        &mut self,
        group: &mut PointerGroup,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.owner.begin_hide()? {
            host.enable_all_controls()?;
            host.suppress_hotkeys(true)?;
            host.flush_keyboard()?;
            self.input
                .as_mut()
                .ok_or("Chat input absent")?
                .release(fonts)?;
            host.clear_keyboard_target()?;
            group.key_target = None;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    /// Specialized clear-selection resets only input contents, retaining owners.
    pub fn reset(&mut self, fonts: &mut Fonts, height_sample: &[u8]) -> Result<(), String> {
        self.owner.require_registered()?;
        self.input
            .as_mut()
            .ok_or("Chat input absent")?
            .set_text(fonts, b"", height_sample)?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn action(
        &mut self,
        key: u32,
        group: &mut PointerGroup,
        host: &mut impl Host,
        fonts: &mut Fonts,
        players: &[Player],
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match key {
            0 => {
                self.recipients.fill(true);
                self.refresh_recipients(players)
            }
            2 => self.hide(group, host, fonts),
            3..=7 => {
                let index = self.recipient_slots[(key - 3) as usize]
                    .ok_or("Chat recipient action has no visible owner")?;
                self.recipients[index] = false;
                self.refresh_recipients(players)
            }
            _ => Ok(()),
        }
    }
}

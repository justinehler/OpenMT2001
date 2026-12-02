//! Shared modal subtype owns four embedded records and four reverse-created buttons.
//! All initial literals, skins and resource side effects are caller supplied.
use super::super::super::visual_construction::{ImageRef, Visual};
use super::{typed_panel::*, *};
pub trait Host {
    /// Setup's post-count Text write leaves the record's two-Text allocation.
    /// The actual containing storage must receive that write; it is not body gap.
    fn setup_gap_write(&mut self, record: usize, gap: i8) -> Result<(), String>;
    fn publish_buttons(&mut self, buttons: [WidgetId; 3]) -> Result<(), String>;
    /// Normalizes the retained image before each width/height query.
    fn button_dimensions(&mut self) -> Result<[i32; 2], String>;
    fn disable_controls(&mut self) -> Result<(), String>;
    fn enable_control_tree(&mut self, key: u32) -> Result<(), String>;
    fn restore_controls(&mut self) -> Result<(), String>;
    fn finish_auction_ui(&mut self) -> Result<(), String>;
    fn reply(&mut self, callback: u64, button: u32, context: u32) -> Result<(), String>;
    fn dismiss_context(&mut self, context: u32) -> Result<(), String>;
}
pub struct InitialText<'a> {
    pub title: &'a [u8],
    pub body: &'a [u8],
    pub button: &'a [u8],
}
pub struct Record {
    pub labels: [RetainedText; 2],
    pub text_count: usize,
    pub button_count: usize,
    pub active: bool,
    pub next: Option<usize>,
    pub callback: Option<u64>,
    pub context: u32,
    pub timeout: bool,
    pub remaining: i32,
    pub animated: bool,
    pub anchor: [f32; 2],
    pub progress: f32,
    pub portrait: Option<u32>,
    pub button_titles: [u32; 4],
}
pub struct Button {
    pub key: u32,
    pub visual: Visual,
    pub visible: bool,
    pub bounds: [f32; 4],
}
pub struct Prompt {
    pub owner: PanelOwner,
    pub records: [Record; 4],
    pub buttons: Vec<Box<Button>>,
    pub head: Option<usize>,
    pub created: Option<usize>,
    pub main: [f32; 4],
    pub body: [f32; 4],
    pub title: [f32; 4],
    pub portrait: [f32; 4],
    pub portrait_body: [f32; 4],
    pub button_size: [i32; 2],
    pub special_colors: bool,
    pub input_armed: bool,
    started: bool,
    failed: bool,
}
impl Prompt {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Self::begin_for(builder, PanelId::OtherPrimary(9))
    }
    pub(crate) fn begin_for(builder: &mut Builder, id: PanelId) -> Result<Self, String> {
        if !matches!(id, PanelId::OtherPrimary(9) | PanelId::Frontend(17)) {
            return Err("Shared Prompt requires its actual registration identity".into());
        }
        Ok(Self {
            owner: PanelOwner::bind(builder, id, values::PROMPT_OWNER_SPAN, None)?,
            records: std::array::from_fn(|_| Record {
                labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
                text_count: 0,
                button_count: 0,
                active: false,
                next: None,
                callback: None,
                context: 0,
                timeout: false,
                remaining: 0,
                animated: false,
                anchor: [0.; 2],
                progress: 0.,
                portrait: None,
                button_titles: [0; 4],
            }),
            buttons: Vec::new(),
            head: None,
            created: None,
            main: [0.; 4],
            body: [0.; 4],
            title: [0.; 4],
            portrait: [0.; 4],
            portrait_body: [0.; 4],
            button_size: [0; 2],
            special_colors: false,
            input_armed: false,
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        images: [ImageRef; 3],
        text: InitialText<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.started {
            return Err("Prompt layout cannot replay".into());
        }
        self.started = true;
        let result = self.layout_inner(builder, fonts, images, text, host);
        self.failed = result.is_err();
        result
    }
    fn layout_inner(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        images: [ImageRef; 3],
        text: InitialText<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.main = named(builder, self.owner.id, "PROMPT_MAIN_BACKING")?;
        self.body = self.main;
        self.body[3] = (self.body[3] * values::PROMPT_BODY_WEIGHT + self.body[1])
            * values::PROMPT_BODY_SCALE
            + values::PROMPT_BODY_INSET;
        self.title = named(builder, self.owner.id, "PROMPT_TITLE_AREA")?;
        for (index, record) in self.records.iter_mut().enumerate() {
            for (field, (bounds, bytes)) in [(self.title, text.title), (self.body, text.body)]
                .into_iter()
                .enumerate()
            {
                let label = &mut record.labels[field];
                label.text.style440650(
                    values::PANEL_CENTER_STYLE,
                    values::PROMPT_TEXT_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
                label.text.extent440900(bounds)?;
                label.text.set_font(fonts, values::PROMPT_FONTS[field])?;
                label.clear()?;
                label
                    .text
                    .literal441770_unaligned(fonts, bytes, &mut label.x)?;
                record.text_count += 1;
            }
            host.setup_gap_write(index, values::PROMPT_BODY_GAP)?;
        }
        for key in values::PROMPT_BUTTON_KEYS {
            self.owner.child(key);
            self.buttons.push(Box::new(Button {
                key,
                visual: Visual::normal_fields(),
                visible: false,
                bounds: [0.; 4],
            }));
            let v = &mut self.buttons.last_mut().unwrap().visual;
            v.initialize442600([0.; 4])?;
            for (offset, image) in [0x300, 0x304, 0x308, 0x30c, 0x310, 0x348].into_iter().zip([
                images[0],
                images[2],
                ImageRef::Invalid,
                images[1],
                ImageRef::Invalid,
                images[0],
            ]) {
                v.images.insert(offset, image);
            }
            v.scalars.insert(0x13c, values::PROMPT_BUTTON_MODE);
            v.caption_literal442a20(fonts, text.button)?;
            v.caption.set_font(fonts, values::PROMPT_BUTTON_FONT)?;
            v.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        let ids = std::array::from_fn(|i| {
            self.owner
                .panel
                .children
                .iter()
                .copied()
                .find(|id| matches!(id.kind, WidgetKind::PrimaryChild(key) | WidgetKind::FrontendChild(key) if key == i as u32))
                .unwrap()
        });
        host.publish_buttons(ids)?;
        self.button_size = host.button_dimensions()?;
        self.owner.panel.force_show = 1;
        self.owner.hit_mode = 0;
        self.portrait = named(builder, self.owner.id, "PROMPT_PORTRAIT")?;
        self.portrait_body = self.body;
        self.portrait_body[0] = self.portrait[2];
        self.owner.finish_layout(builder)
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Prompt failed; no replay".into());
        }
        self.owner.require_registered()
    }
    fn retain_result(&mut self, result: Result<(), String>) -> Result<(), String> {
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show(
        &mut self,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = self.show_inner(fonts, in_game, host);
        self.retain_result(result)
    }
    fn show_inner(
        &mut self,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if !self.owner.begin_show()? {
            return Ok(());
        }
        self.input_armed = false;
        if in_game {
            host.disable_controls()?;
            for key in values::PROMPT_ENABLED_CONTROLS {
                host.enable_control_tree(key)?;
            }
        }
        self.owner.panel.disabled1d = 0;
        self.owner.panel.promote34b = 1;
        self.owner.hit_mode = 0;
        let slot = self
            .records
            .iter()
            .position(|r| !r.active)
            .or(self.created)
            .ok_or("Prompt has no record")?;
        if !self.records[slot].active {
            let record = &mut self.records[slot];
            record.active = true;
            record.next = None;
            record.remaining = values::PROMPT_TIMEOUT;
            record.timeout = true;
            record.callback = None;
            record.context = 0;
            record.animated = false;
            record.anchor = [0.; 2];
            record.progress = 0.;
            record.portrait = None;
            record.labels[1].text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PROMPT_TEXT_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            record.labels[1].text.extent440900(self.body)?;
            record.labels[1].text.gap = values::PROMPT_BODY_GAP;
        }
        self.created = Some(slot);
        if let Some(mut tail) = self.head {
            let mut seen = BTreeSet::new();
            while let Some(next) = self.records[tail].next {
                if !seen.insert(tail) {
                    return Err("Prompt queue cycle".into());
                }
                tail = next;
            }
            if tail != slot {
                self.records[tail].next = Some(slot);
            }
        } else {
            self.head = Some(slot);
        }
        self.layout_buttons(fonts)?;
        host.finish_auction_ui()?;
        self.records[slot].labels[1]
            .text
            .set_font(fonts, values::PROMPT_FONTS[1])?;
        self.owner.finish_show();
        Ok(())
    }
    fn layout_buttons(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        let head = self.head.ok_or("Prompt head absent")?;
        let count = self.records[head].button_count;
        if count > self.buttons.len() {
            return Err("Prompt button count leaves retained owners".into());
        }
        let gap = (self.main[2] - self.main[0] - count as f32 * self.button_size[0] as f32)
            / (count + 1) as f32;
        let mut x = self.main[0] + gap;
        for button in &mut self.buttons {
            button.visible = false;
        }
        for key in 0..count {
            let button = self
                .buttons
                .iter_mut()
                .find(|b| b.key == key as u32)
                .unwrap();
            button.bounds = [
                x,
                self.body[3],
                x + self.button_size[0] as f32,
                self.body[3] + self.button_size[1] as f32,
            ];
            button.visual.caption.extent440900(button.bounds)?;
            button.visible = true;
            button
                .visual
                .caption_identifier442960(fonts, self.records[head].button_titles[key])?;
            x += self.button_size[0] as f32 + gap;
        }
        Ok(())
    }
    pub fn hide(
        &mut self,
        group: &mut PointerGroup,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = self.hide_inner(group, fonts, in_game, host);
        self.retain_result(result)
    }
    fn hide_inner(
        &mut self,
        group: &mut PointerGroup,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if !self.owner.begin_hide()? {
            return Ok(());
        }
        let head = self.head.ok_or("Prompt head absent")?;
        let context = self.records[head].context;
        if context != 0 {
            host.dismiss_context(context)?;
        }
        self.records[head].active = false;
        self.head = self.records[head]
            .next
            .take()
            .filter(|&i| self.records[i].active);
        if self.head.is_some() {
            self.owner.panel.requested = 1;
            self.layout_buttons(fonts)?;
            host.finish_auction_ui()?;
        }
        if in_game {
            host.restore_controls()?;
        }
        self.owner.finish_hide(group);
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.panel.requested = 0;
        for record in &mut self.records {
            record.button_count = 0;
            record.active = false;
            record.next = None;
        }
        self.created = None;
        self.head = None;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        action: u32,
        keys: [bool; 2],
        old_keys: [bool; 2],
        group: &mut PointerGroup,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = self.event_inner(code, action, keys, old_keys, group, fonts, in_game, host);
        self.retain_result(result)
    }
    fn respond(&mut self, key: u32, host: &mut impl Host) -> Result<(), String> {
        let record = &self.records[self.head.ok_or("Prompt head absent")?];
        if let Some(callback) = record.callback {
            host.reply(callback, key, record.context)?;
        }
        Ok(())
    }
    fn event_inner(
        &mut self,
        code: u32,
        action: u32,
        keys: [bool; 2],
        old_keys: [bool; 2],
        group: &mut PointerGroup,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if code == 12 {
            self.respond(action, host)?;
            if action < values::PROMPT_HIDE_ACTION_LIMIT {
                self.hide_inner(group, fonts, in_game, host)?;
            }
        } else if code == 1 {
            let record = &mut self.records[self.head.ok_or("Prompt head absent")?];
            if record.timeout {
                if record.remaining > 0 {
                    record.remaining -= 1;
                } else {
                    self.respond(0, host)?;
                    return self.hide_inner(group, fonts, in_game, host);
                }
            }
            let record = &mut self.records[self.head.unwrap()];
            if record.animated && record.progress < 1. {
                record.progress += values::PROMPT_ANIMATION_STEP;
            }
            if self.input_armed {
                for key in 0..keys.len() {
                    if keys[key] && !old_keys[key] {
                        self.respond(key as u32, host)?;
                        self.hide_inner(group, fonts, in_game, host)?;
                    }
                }
            } else {
                self.input_armed = true;
            }
        }
        Ok(())
    }
}
impl Primary {
    pub fn construct_prompt(
        &mut self,
        fonts: &mut Fonts,
        images: [ImageRef; 3],
        text: InitialText<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed
            || self.prompt.is_some()
            || self.group.as_ref().map(|g| g.links.len()) != Some(9)
        {
            return Err("Prompt requires preceding nine registrations".into());
        }
        let result = (|| {
            self.prompt = Some(Prompt::begin(&mut self.builder)?);
            self.prompt
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, fonts, images, text, host)?;
            let mut prompt = self.prompt.take().unwrap();
            let result = self.register_panel(&mut prompt.owner);
            self.prompt = Some(prompt);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }
    pub fn show_prompt(
        &mut self,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .prompt
            .as_mut()
            .ok_or("Prompt absent")?
            .show(fonts, in_game, host);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_prompt(
        &mut self,
        fonts: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.prompt.as_mut().ok_or("Prompt absent")?.hide(
            self.group.as_mut().ok_or("Primary absent")?,
            fonts,
            in_game,
            host,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}
#[cfg(test)]
#[path = "prompt_construction_tests.rs"]
mod tests;

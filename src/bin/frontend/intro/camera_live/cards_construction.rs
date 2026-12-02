//! Retained card layout. Game text and image resources come from the caller.
use super::super::super::visual_construction::{ImageRef, Visual};
use super::{typed_panel::*, *};

pub struct Action {
    pub key: u32,
    pub visual: Visual,
    pub visible: bool,
}
pub trait Host {
    /// Native initialization normalizes the first skin before querying its size.
    fn normalize_button_image(&mut self) -> Result<(), String>;
    fn measure_button_image(&mut self) -> Result<(), String>;
    fn play_card_sound(&mut self, negative: bool) -> Result<(), String>;
    /// Performs the receiver's action; false preserves the panel on rejection.
    fn choose(&mut self, key: u32) -> Result<bool, String>;
}
pub struct Cards {
    pub owner: PanelOwner,
    pub labels: [RetainedText; 2],
    pub actions: Vec<Box<Action>>,
    pub tint: u32,
    pub presentation_mode: u32,
    started: bool,
    failed: bool,
}
impl Cards {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::OtherPrimary(7), 0x708, None)?,
            labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            actions: Vec::new(),
            tint: 0,
            presentation_mode: 0,
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        skins: [[ImageRef; 3]; 3],
        initial_body: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.started {
            return Err("Cards layout cannot replay".into());
        }
        self.started = true;
        let result = self.layout_inner(builder, fonts, skins, initial_body, host);
        self.failed = result.is_err();
        result
    }
    fn layout_inner(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        skins: [[ImageRef; 3]; 3],
        initial_body: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        for (index, name) in ["CARD_TITLE_AREA", "CARD_MAIN_INFO"]
            .into_iter()
            .enumerate()
        {
            let bounds = named(builder, self.owner.id, name)?;
            let label = &mut self.labels[index];
            label.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            label.text.extent440900(bounds)?;
            label.text.set_font(fonts, values::CARD_FONTS[index])?;
            label.clear()?;
            if index == 0 {
                label.identifier(fonts, values::CARD_TITLE_TEXT)?;
            } else {
                label.text.gap = values::CARD_BODY_GAP;
                label
                    .text
                    .literal441770_unaligned(fonts, initial_body, &mut label.x)?;
            }
        }
        host.normalize_button_image()?;
        host.measure_button_image()?;
        for (index, name) in [
            "CARD_KEEP_BUTTON",
            "CARD_OK_BUTTON",
            "CARD_OK_BUTTON",
            "CARD_DISCARD_BUTTON",
        ]
        .into_iter()
        .enumerate()
        {
            let key = values::CARD_ACTION_KEYS[index];
            let bounds = named(builder, self.owner.id, name)?;
            self.owner.child(key);
            self.actions.push(Box::new(Action {
                key,
                visual: Visual::normal_fields(),
                visible: false,
            }));
            let action = self.actions.last_mut().unwrap();
            let v = &mut action.visual;
            v.initialize442600(bounds)?;
            let images = skins[values::CARD_SKIN_ORDER[index]];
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
            v.scalars.insert(0x13c, values::CARD_BUTTON_MODE);
            v.caption_identifier442960(fonts, values::CARD_ACTION_TEXT[index])?;
            v.caption.set_font(fonts, values::CARD_BUTTON_FONT)?;
            v.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            action.visible = true;
        }
        self.owner.hit_mode = values::CARD_HIT_MODE;
        self.owner.finish_layout(builder)
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Cards failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn show(&mut self, operation: i32, host: &mut impl Host) -> Result<(), String> {
        self.ready()?;
        if self.owner.begin_show()? {
            if let Err(e) = host.play_card_sound(operation > values::CARD_LAST_POSITIVE_OPERATION) {
                self.failed = true;
                return Err(e);
            }
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
    /// The specialized clear-selection slot is RET, not the layout constructor.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        key: u32,
        group: &mut PointerGroup,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        if code == 12 && values::CARD_ACTION_KEYS.contains(&key) {
            let accepted = if key == 0 {
                true
            } else {
                match host.choose(key) {
                    Ok(value) => value,
                    Err(e) => {
                        self.failed = true;
                        return Err(e);
                    }
                }
            };
            if accepted {
                self.hide(group)?;
            }
        }
        Ok(())
    }
}
impl Primary {
    /// Later layouts cannot skip unimplemented containing slots.
    pub fn construct_cards(
        &mut self,
        fonts: &mut Fonts,
        skins: [[ImageRef; 3]; 3],
        initial_body: &[u8],
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed
            || self.cards.is_some()
            || self.group.as_ref().map(|g| g.links.len()) != Some(7)
        {
            return Err("Cards requires the preceding seven registered owners".into());
        }
        let result = (|| {
            self.cards = Some(Cards::begin(&mut self.builder)?);
            let cards = self.cards.as_mut().unwrap();
            cards.layout(&mut self.builder, fonts, skins, initial_body, host)?;
            let mut cards = self.cards.take().unwrap();
            let result = self.register_panel(&mut cards.owner);
            self.cards = Some(cards);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn show_cards(&mut self, operation: i32, host: &mut impl Host) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .cards
            .as_mut()
            .ok_or("Cards absent")?
            .show(operation, host);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_cards(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.cards
            .as_mut()
            .ok_or("Cards absent")?
            .hide(self.group.as_mut().ok_or("Primary absent")?)
    }
    pub fn cards(&self) -> Option<&Cards> {
        self.cards.as_ref()
    }
}
#[cfg(test)]
#[path = "cards_construction_tests.rs"]
mod tests;

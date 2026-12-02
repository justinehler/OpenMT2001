//! Frontend hub with optional supplied build labels and retained action aliases.
use super::super::super::property_child::Caption;
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 7],
    pub fingerprints: Option<[Caption; 3]>,
}
pub struct RuntimeResources {
    pub music: [Vec<u8>; 7],
    pub intro: Vec<u8>,
}
pub trait Host {
    fn clear_attract_idle(&mut self) -> Result<(), String>;
    fn reset_music(&mut self) -> Result<(), String>;
    fn register_music(&mut self, name: &[u8], index: usize) -> Result<(), String>;
    fn start_music(&mut self, name: &[u8]) -> Result<(), String>;
    fn intro_pending(&mut self) -> Result<bool, String>;
    fn alternate_height(&mut self) -> Result<bool, String>;
    fn configure_orbit(&mut self, parameters: [f32; 6], mode: u32) -> Result<(), String>;
    fn clear_intro_pending(&mut self) -> Result<(), String>;
    fn camera_kind(&mut self, kind: i32) -> Result<(), String>;
    fn profile_caption(&mut self, fonts: &mut Fonts) -> Result<Caption, String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn attract_sequence(&mut self) -> Result<(), String>;
    fn confirm_exit(&mut self) -> Result<(), String>;
    fn release_prompt(&mut self) -> Result<(), String>;
    fn hide_prompt(&mut self) -> Result<(), String>;
    fn request_quit(&mut self) -> Result<(), String>;
    fn quit_frontend(&mut self) -> Result<(), String>;
}
pub struct FrontHub {
    pub owner: PanelOwner,
    pub fingerprints: Vec<Box<RetainedText>>,
    pub actions: Vec<Box<Action>>,
    pub slots: [Option<usize>; 7],
    pub idle_ticks: i32,
    pub ready: Option<u8>,
    started: bool,
}
impl FrontHub {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        let at = registration::entries(Group::Secondary)
            .into_iter()
            .find(|e| e.id == PanelId::Frontend(4))
            .ok_or("Hub source identity absent")?
            .object;
        let idle_ticks = b.cells.word(at + 0x3b0)? as i32;
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(4), values::FRONT_HUB_SPAN, None)?,
            fingerprints: Vec::new(),
            actions: Vec::new(),
            slots: [None; 7],
            idle_ticks,
            ready: None,
            started: false,
        })
    }
    fn layout(&mut self, b: &mut Builder, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        if self.started {
            return Err("Hub layout cannot replay".into());
        }
        self.started = true;
        if let Some(captions) = &r.fingerprints {
            for (index, caption) in captions.iter().enumerate() {
                self.owner.child(self.owner.panel.children.len() as u32);
                self.fingerprints.push(Box::new(RetainedText::new(
                    values::FRONT_HUB_FINGERPRINT_BOUNDS[index],
                )));
                let text = self.fingerprints.last_mut().unwrap();
                text.text
                    .extent440900(values::FRONT_HUB_FINGERPRINT_BOUNDS[index])?;
                text.text
                    .set_font(f, values::FRONT_HUB_FINGERPRINT_FONTS[index])?;
                text.append_caption(f, caption)?;
                text.text.style440650(
                    values::FRONT_HUB_FINGERPRINT_STYLE,
                    values::PANEL_KEEP_STYLE_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
            }
        }
        for (key, resource) in r.actions.iter().enumerate() {
            let bounds = typed_panel::named(b, self.owner.id, resource.region)?;
            self.owner.child(self.owner.panel.children.len() as u32);
            self.actions.push(Box::new(Action::new(resource.rgb)));
            self.slots[values::FRONT_HUB_SLOTS[key]] = Some(key);
            let a = self.actions.last_mut().unwrap();
            a.initialize(
                bounds,
                f,
                resource.identifier,
                values::FRONT_HUB_ACTION_FONT,
            )?;
            a.visual.caption.colors[..a.visual.caption.group.count as usize].fill(0);
        }
        self.ready = Some(1);
        self.owner.finish_layout(b)
    }
    pub fn show(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            h.clear_attract_idle()?;
            self.idle_ticks = 0;
            h.reset_music()?;
            for (index, name) in r.music.iter().enumerate() {
                h.register_music(name, index)?;
            }
            h.start_music(&r.intro)?;
            if h.intro_pending()? {
                let mut parameters = values::FRONT_HUB_ORBIT;
                if h.alternate_height()? {
                    parameters[1] = values::FRONT_HUB_ORBIT_HIGH;
                }
                h.configure_orbit(parameters, 1)?;
                h.clear_intro_pending()?;
            }
            h.camera_kind(values::FRONT_HUB_CAMERA_KIND)?;
            let caption = h.profile_caption(f)?;
            let slot = self.slots[1].ok_or("Hub profile action missing")?;
            let v = &mut self.actions[slot].visual;
            let x = v.caption_x.get_or_insert_with(Vec::new);
            v.caption.reset_unaligned(x)?;
            match caption {
                Caption::Empty => v.caption.literal441770_unaligned(f, b"", x)?,
                Caption::Id(id) => v.caption.identifier441220_unaligned(f, id, x)?,
                Caption::Bytes(bytes) => v.caption.literal441770_unaligned(f, &bytes, x)?,
                Caption::Glyphs(glyphs) => v.caption.append_glyphs_unaligned(f, &glyphs, x)?,
            };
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
        h: &mut impl Host,
        g: &mut PointerGroup,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            12 => {
                if let Some(&target) = values::FRONT_HUB_TARGETS.get(key as usize) {
                    self.hide(g)?;
                    h.present(PanelId::Frontend(target))?;
                } else if key as usize == values::FRONT_HUB_TARGETS.len() {
                    h.confirm_exit()?;
                }
            }
            1 => {
                self.idle_ticks = self.idle_ticks.wrapping_add(1);
                if self.idle_ticks >= values::FRONT_HUB_IDLE_LIMIT {
                    self.hide(g)?;
                    h.attract_sequence()?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn reply(
        &mut self,
        h: &mut impl Host,
        g: &mut PointerGroup,
        choice: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        h.release_prompt()?;
        if choice == 0 {
            h.hide_prompt()?;
            self.hide(g)?;
            h.request_quit()?;
            h.quit_frontend()?;
        }
        Ok(())
    }
}
impl Secondary {
    pub fn front_hub(&self) -> Option<&FrontHub> {
        self.front_hub.as_ref()
    }
    pub fn construct_front_hub(&mut self, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        self.admit(4)?;
        let result = (|| {
            self.front_hub = Some(FrontHub::begin(&mut self.builder)?);
            let p = self.front_hub.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_front_hub(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self.front_hub.as_mut().ok_or("Hub absent")?.show(f, h, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_front_hub(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .front_hub
            .as_mut()
            .ok_or("Hub absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_front_hub(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.front_hub.as_mut().ok_or("Hub absent")?.reset()
    }
    pub fn front_hub_event(
        &mut self,
        h: &mut impl Host,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result =
            self.front_hub
                .as_mut()
                .ok_or("Hub absent")?
                .event(h, &mut self.group, code, key);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn front_hub_reply(&mut self, h: &mut impl Host, choice: u32) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .front_hub
            .as_mut()
            .ok_or("Hub absent")?
            .reply(h, &mut self.group, choice);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "front_hub_construction_tests.rs"]
mod tests;

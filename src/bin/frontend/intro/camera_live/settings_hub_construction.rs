//! Settings hub. The same allocated actions and heading survive every entry.
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 7],
    pub title_region: &'a str,
    pub title_caption: u32,
}
pub trait Host {
    fn restricted(&mut self) -> Result<bool, String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn credits_sequence(&mut self) -> Result<(), String>;
    fn set_credits(&mut self) -> Result<(), String>;
    fn prepare_defaults(&mut self) -> Result<(), String>;
    fn apply_settings(&mut self) -> Result<(), String>;
}
pub struct SettingsHub {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub heading: Option<Box<RetainedText>>,
    pub heading_bounds: [f32; 4],
    pub heading_key: u32,
    started: bool,
}
impl SettingsHub {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(5), values::SETTINGS_HUB_SPAN, None)?,
            actions: Vec::new(),
            heading: None,
            heading_bounds: [0.; 4],
            heading_key: values::SETTINGS_HUB_TITLE_KEY,
            started: false,
        })
    }
    fn layout(&mut self, b: &mut Builder, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        if self.started {
            return Err("Settings hub layout cannot replay".into());
        }
        self.started = true;
        for (index, a) in r.actions.iter().enumerate() {
            let bounds = typed_panel::named(b, self.owner.id, a.region)?;
            self.owner.child(index as u32);
            self.actions.push(Box::new(Action::new(a.rgb)));
            let a_out = self.actions.last_mut().unwrap();
            a_out.initialize(bounds, f, a.identifier, values::SETTINGS_HUB_FONTS[index])?;
            a_out.visual.caption.colors[..a_out.visual.caption.group.count as usize].fill(0);
        }
        self.heading_bounds = typed_panel::named(b, self.owner.id, r.title_region)?;
        self.owner.child(self.owner.panel.children.len() as u32);
        self.heading = Some(Box::new(RetainedText::new(self.heading_bounds)));
        let title = self.heading.as_mut().unwrap();
        title.text.extent440900(self.heading_bounds)?;
        title.text.set_font(f, values::SETTINGS_HUB_TITLE_FONT)?;
        title.identifier(f, r.title_caption)?;
        title.text.colors[..title.text.group.count as usize].fill(0);
        title.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        self.owner.finish_layout(b)
    }
    pub fn show(&mut self, h: &mut impl Host) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.owner.panel.block34d = 1;
            let restricted = h.restricted()?;
            for index in values::SETTINGS_HUB_RESTRICTED {
                self.actions[index].set_disabled(restricted);
            }
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            self.owner.panel.block34d = 0;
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
        if code != 12 {
            return Ok(());
        }
        if let Some(&target) = values::SETTINGS_HUB_TARGETS.get(key as usize) {
            self.hide(g)?;
            h.present(PanelId::Frontend(target))?;
        } else {
            match key {
                4 => {
                    self.hide(g)?;
                    h.credits_sequence()?;
                    h.set_credits()?;
                }
                5 => {
                    self.hide(g)?;
                    let restricted = h.restricted()?;
                    h.present(PanelId::Frontend(
                        values::SETTINGS_HUB_BACK[usize::from(restricted)],
                    ))?;
                }
                6 => {
                    h.prepare_defaults()?;
                    h.apply_settings()?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}
impl Secondary {
    pub fn settings_hub(&self) -> Option<&SettingsHub> {
        self.settings_hub.as_ref()
    }
    pub fn construct_settings_hub(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(5)?;
        let result = (|| {
            self.settings_hub = Some(SettingsHub::begin(&mut self.builder)?);
            let p = self.settings_hub.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_settings_hub(&mut self, h: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .settings_hub
            .as_mut()
            .ok_or("Settings hub absent")?
            .show(h);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_settings_hub(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .settings_hub
            .as_mut()
            .ok_or("Settings hub absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_settings_hub(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.settings_hub
            .as_mut()
            .ok_or("Settings hub absent")?
            .reset()
    }
    pub fn settings_hub_event(
        &mut self,
        h: &mut impl Host,
        code: u32,
        key: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .settings_hub
            .as_mut()
            .ok_or("Settings hub absent")?
            .event(h, &mut self.group, code, key);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "settings_hub_construction_tests.rs"]
mod tests;

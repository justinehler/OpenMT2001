//! Escape menu (frontend registration slot zero), retaining its action aliases.
use super::*;
pub trait Host {
    fn mode(&mut self) -> Result<i32, String>;
    fn set_mode(&mut self, mode: i32) -> Result<(), String>;
    fn pause(&mut self, paused: bool) -> Result<(), String>;
    fn restore_options(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn confirm_quit(&mut self) -> Result<(), String>;
    fn release_prompt(&mut self) -> Result<(), String>;
    fn finish_city(&mut self) -> Result<(), String>;
}
pub struct Resume {
    pub owner: PanelOwner,
    /// Allocation order. The separate slot table preserves native aliases.
    pub actions: Vec<Box<Action>>,
    pub slots: [Option<usize>; 5],
    pub saved_mode: Option<i32>,
}
impl Resume {
    fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Frontend(0), values::RESUME_SPAN, None)?,
            actions: Vec::new(),
            slots: [None; 5],
            saved_mode: None,
        })
    }
    fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        resources: &[ActionResource<'_>; 4],
    ) -> Result<(), String> {
        if !self.actions.is_empty() {
            return Err("Escape layout cannot replay".into());
        }
        for (key, (resource, &slot)) in resources
            .iter()
            .zip(&values::RESUME_ACTION_SLOTS)
            .enumerate()
        {
            let bounds = typed_panel::named(builder, self.owner.id, resource.region)?;
            self.actions.push(Box::new(Action::new(resource.rgb)));
            self.owner.child(key as u32);
            self.slots[slot] = Some(key);
            self.actions.last_mut().unwrap().initialize(
                bounds,
                fonts,
                resource.identifier,
                values::RESUME_FONT,
            )?;
        }
        self.owner.finish_layout(builder)
    }
    pub fn show(
        &mut self,
        host: &mut impl Host,
        network: bool,
        save_blocked: bool,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            let save =
                self.slots[values::RESUME_ACTION_SLOTS[1]].ok_or("Escape save action absent")?;
            self.actions[save].set_disabled(save_blocked || network);
            if host.mode()? != values::RESUME_MENU_MODE {
                self.saved_mode = Some(host.mode()?);
                host.set_mode(values::RESUME_MENU_MODE)?;
                if !network {
                    host.pause(true)?;
                }
            }
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            self.owner.finish_hide(group);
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
        host: &mut impl Host,
        group: &mut PointerGroup,
        code: u32,
        action: u32,
        network: bool,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if code != values::RESUME_CLICK_EVENT {
            return Ok(());
        }
        match action {
            0 => {
                host.restore_options()?;
                host.set_mode(self.saved_mode.ok_or("Escape saved mode not established")?)?;
                if !network {
                    host.pause(false)?;
                }
                self.hide(group)?;
            }
            1 => {
                self.hide(group)?;
                host.present(PanelId::Frontend(12))?;
            }
            2 => {
                self.hide(group)?;
                host.present(PanelId::Frontend(5))?;
            }
            3 => host.confirm_quit()?,
            _ => {}
        }
        Ok(())
    }
    pub fn reply(
        &mut self,
        host: &mut impl Host,
        group: &mut PointerGroup,
        choice: i32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        host.release_prompt()?;
        if choice == 0 {
            self.hide(group)?;
            host.finish_city()?;
        }
        Ok(())
    }
}
impl Secondary {
    pub fn resume(&self) -> Option<&Resume> {
        self.resume.as_ref()
    }
    pub fn construct_resume(
        &mut self,
        fonts: &mut Fonts,
        resources: &[ActionResource<'_>; 4],
    ) -> Result<(), String> {
        self.admit(0)?;
        let result = (|| {
            self.resume = Some(Resume::begin(&mut self.builder)?);
            let resume = self.resume.as_mut().unwrap();
            resume.layout(&mut self.builder, fonts, resources)?;
            Self::register(&mut self.group, &mut resume.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_resume(
        &mut self,
        host: &mut impl Host,
        network: bool,
        save_blocked: bool,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result =
            self.resume
                .as_mut()
                .ok_or("Escape owner absent")?
                .show(host, network, save_blocked);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_resume(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .resume
            .as_mut()
            .ok_or("Escape owner absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_resume(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.resume.as_mut().ok_or("Escape owner absent")?.reset()
    }
    pub fn resume_event(
        &mut self,
        host: &mut impl Host,
        code: u32,
        action: u32,
        network: bool,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self.resume.as_mut().ok_or("Escape owner absent")?.event(
            host,
            &mut self.group,
            code,
            action,
            network,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn resume_reply(&mut self, host: &mut impl Host, choice: i32) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result =
            self.resume
                .as_mut()
                .ok_or("Escape owner absent")?
                .reply(host, &mut self.group, choice);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}

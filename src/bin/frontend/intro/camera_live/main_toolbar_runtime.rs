//! A's reset/open-state/event consumers, using its retained nodes and model.
use super::*;
use crate::intro::camera_live::{main_construction::Subtype, process_images::Images};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    Zero,
    Property,
    Business,
    Five,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControllerAction {
    Leave,
    Enter,
    Activate,
    Reset,
    Refresh,
    PublishSelection,
    Mode(u32),
    Info(u32),
    Primary,
    Rights,
    Offer(u32),
    Conversion(Option<u32>),
    Trade,
    Demolition,
    BeginConversion,
    Detail(u32),
}
/// Specialized controllers receive the SAME Main owner and its move-only layout. Implementations
/// must apply their effects synchronously; there are no successful defaults.
pub trait Host {
    fn controller(
        &mut self,
        main: &mut Main,
        controller: Controller,
        action: ControllerAction,
    ) -> Result<(), String>;
    fn show_group(&mut self, main: &mut Main, group: u32) -> Result<(), String>;
}
pub struct State {
    pub mode: u32,
    pub expanded: u8,
    pub transition_pending: u8,
    pub selection_cache: u32,
    pub mode_key: u32,
    pub info_key: u32,
    pub toggle_key: u32,
    pub title_key: u32,
    pub property_keys: [u32; 4],
    pub business_keys: [u32; 7],
    /// 43ba10 prepared extents remain typed, beside the actual descriptor.
    pub parent_bounds: [f32; 4],
    pub closed_bounds: Option<[f32; 4]>,
    pub open_bounds: Option<[f32; 4]>,
    caption_part: u32,
}
impl State {
    pub(super) fn take(c: &Cells) -> Result<Self, String> {
        let a = registration::PRIMARY
            .iter()
            .find(|e| e.id == PanelId::A)
            .unwrap()
            .object;
        let rect = |offset| -> Result<[f32; 4], String> {
            Ok([
                c.float(a + offset)?,
                c.float(a + offset + 4)?,
                c.float(a + offset + 8)?,
                c.float(a + offset + 12)?,
            ])
        };
        let has_region = c.word(a + 0x33c)? != u32::MAX;
        let mut property_keys = [0; 4];
        let mut business_keys = [0; 7];
        for (i, key) in property_keys.iter_mut().enumerate() {
            *key = c.word(0x560820 + i as u32 * 4)?;
        }
        for (i, key) in business_keys.iter_mut().enumerate() {
            *key = c.word(0x560930 + i as u32 * 4)?;
        }
        Ok(Self {
            mode: c.word(a + 0x39c)?,
            expanded: c.byte(a + 0x508)?,
            transition_pending: c.byte(a + 0x509)?,
            selection_cache: c.word(a + 0x4f4)?,
            mode_key: c.word(a + 0x4e8)?,
            info_key: c.word(a + 0x4ec)?,
            toggle_key: c.word(a + 0x4f0)?,
            title_key: c.word(a + 0x3ac)?,
            property_keys,
            business_keys,
            caption_part: c.word(a + 0x340)?,
            parent_bounds: rect(0x13c)?,
            closed_bounds: if has_region && c.word(a + 0x178)? as i32 > 1 {
                Some(rect(0x150)?)
            } else {
                None
            },
            open_bounds: if has_region { Some(rect(0x164)?) } else { None },
        })
    }
}
impl Main {
    pub(super) fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Main failed; no lifecycle replay".into());
        }
        self.owner.require_registered()
    }
    fn retain_result(&mut self, result: Result<(), String>) -> Result<(), String> {
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn current(&self) -> Option<Controller> {
        match self.state.mode {
            0 => Some(Controller::Zero),
            1 => Some(Controller::Property),
            2 => Some(Controller::Business),
            5 => Some(Controller::Five),
            _ => None,
        }
    }
    fn current_action(
        &mut self,
        host: &mut impl Host,
        action: ControllerAction,
    ) -> Result<(), String> {
        if let Some(controller) = self.current() {
            host.controller(self, controller, action)?;
        }
        Ok(())
    }
    fn select(&mut self, offset: u32, selected: u8) -> Result<(), String> {
        let id = self.layout.alias(offset)?;
        let Subtype::Visual(v) = &mut self.layout.retained_node_mut(id)?.subtype else {
            return Err("Main control is not the retained Visual".into());
        };
        if v.policy338 == 1 {
            v.selected336 = selected;
        }
        Ok(())
    }
    fn reset_modes(&mut self) -> Result<(), String> {
        for i in 0..values::MAIN_MODE_COUNT {
            let offset = 0x48c + i as u32 * 4;
            let id = self.layout.alias(offset)?;
            self.layout.retained_node_mut(id)?.shown = 0;
            self.select(offset, 0)?;
            let Subtype::Visual(v) = &mut self.layout.retained_node_mut(id)?.subtype else {
                return Err("Main mode Visual absent".into());
            };
            v.down335 = 0;
        }
        Ok(())
    }
    fn clear_notice(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        let id = self.layout.alias(0x3a0)?;
        let Subtype::Text(t) = &mut self.layout.retained_node_mut(id)?.subtype else {
            return Err("Main notice Text absent".into());
        };
        t.reset(fonts)
    }
    fn prepare(&mut self, p: &Primitives, count: u32) -> Result<(), String> {
        if self.owner.panel.independent != 0 {
            return Ok(());
        }
        let model = p.resources.model(PanelId::A)?;
        let last = count
            .checked_sub(1)
            .ok_or("Main frame preparation underflow")? as usize;
        if self.owner.panel.frame_count > 1 {
            if let Some(bounds) =
                model.region(self.owner.panel.main_region.unwrap_or(u32::MAX), 0)?
            {
                self.state.closed_bounds = Some(bounds);
            }
        }
        self.state.parent_bounds = model.parent(last)?;
        let root = self.layout.root();
        self.layout.retained_node_mut(root)?.bounds = self.state.parent_bounds;
        if let Some(bounds) =
            model.region(self.owner.panel.main_region.unwrap_or(u32::MAX), last)?
        {
            self.state.open_bounds = Some(bounds);
        }
        if let Some(bounds) = model.region(self.state.caption_part, last)? {
            self.owner.caption.bounds = bounds;
        }
        self.owner.panel.target = count as i32;
        self.owner.panel.seeking = 1;
        Ok(())
    }
    fn refresh_open(
        &mut self,
        p: &mut Primitives,
        images: &Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.state.transition_pending = 1;
        let open = self.state.expanded == 1;
        if open {
            self.prepare(p, values::MAIN_OPEN_FRAMES)?;
        } else {
            self.clear_notice(fonts)?;
            self.current_action(host, ControllerAction::Leave)?;
            for i in 0..values::MAIN_MODE_COUNT {
                self.select(0x48c + i as u32 * 4, 0)?;
            }
        }
        let image = images.id(if open {
            values::MAIN_OPEN_IMAGE
        } else {
            values::MAIN_CLOSED_IMAGE
        })?;
        let name = p.data().layout.names.overlay.clone();
        let frame = self
            .owner
            .panel
            .transition_end
            .checked_sub(1)
            .filter(|&v| v >= 0)
            .ok_or("Main region frame underflow")? as usize;
        let model = p
            .resources
            .models
            .get_mut(&PanelId::A)
            .ok_or("Actual Main model absent")?;
        let part = model.find(Some(&name))?;
        let mut bounds = [0., 0., 0., 0., 0.5];
        if let Some(rect) = model.region(part, frame)? {
            bounds[..4].copy_from_slice(&rect);
        }
        let id = self.layout.alias(0x488)?;
        let node = self.layout.retained_node_mut(id)?;
        node.bounds = bounds[..4].try_into().unwrap();
        node.depth = bounds[4];
        let Subtype::Visual(v) = &mut node.subtype else {
            return Err("Main overlay Visual absent".into());
        };
        v.current = Some(image);
        node.completion38 = 0;
        node.animation34 = if open { 2 } else { 1 };
        if !open {
            self.prepare(p, values::MAIN_CLOSED_FRAMES)?;
        }
        Ok(())
    }
    pub fn reset(
        &mut self,
        p: &mut Primitives,
        images: &Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            self.state.expanded = 1;
            self.state.transition_pending = 0;
            self.state.selection_cache = u32::MAX;
            self.refresh_open(p, images, fonts, host)?;
            self.clear_notice(fonts)?;
            self.current_action(host, ControllerAction::Leave)?;
            self.state.mode = 0;
            self.reset_modes()?;
            self.current_action(host, ControllerAction::Enter)?;
            if self.state.expanded == 0 {
                self.refresh_open(p, images, fonts, host)?;
            } else {
                self.current_action(host, ControllerAction::Activate)?;
            }
            for (controller, action) in [
                (Controller::Property, ControllerAction::Refresh),
                (Controller::Business, ControllerAction::Refresh),
                (Controller::Five, ControllerAction::Reset),
                (Controller::Zero, ControllerAction::Reset),
            ] {
                host.controller(self, controller, action)?;
            }
            self.owner.events.push(ConstructionEvent::Reset);
            Ok(())
        })();
        self.retain_result(result)
    }
    pub fn set_mode(
        &mut self,
        mode: u32,
        p: &mut Primitives,
        images: &Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            self.clear_notice(fonts)?;
            self.current_action(host, ControllerAction::Leave)?;
            self.state.mode = mode;
            self.reset_modes()?;
            self.current_action(host, ControllerAction::Enter)?;
            if self.state.expanded == 0 {
                self.refresh_open(p, images, fonts, host)?;
            } else {
                self.current_action(host, ControllerAction::Activate)?;
            }
            Ok(())
        })();
        self.retain_result(result)
    }
    pub fn prepare_expanded(
        &mut self,
        p: &mut Primitives,
        images: &Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        if self.state.expanded != 0 {
            return Ok(());
        }
        self.state.expanded = 1;
        let result = self.refresh_open(p, images, fonts, host);
        self.retain_result(result)
    }
    pub fn event(
        &mut self,
        code: u32,
        key: u32,
        detail: u32,
        p: &mut Primitives,
        images: &Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = self.event_inner(code, key, detail, p, images, fonts, host);
        self.retain_result(result)
    }
    fn event_inner(
        &mut self,
        code: u32,
        key: u32,
        detail: u32,
        p: &mut Primitives,
        images: &Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.owner.panel.frame == values::MAIN_OPEN_FRAME && self.state.transition_pending == 1 {
            self.state.transition_pending = 0;
            self.reset_modes()?;
            self.current_action(host, ControllerAction::Enter)?;
            if self.state.expanded != 0 {
                self.current_action(host, ControllerAction::Activate)?;
            }
        }
        if self.owner.panel.frame == 0 && self.state.transition_pending == 1 {
            self.state.transition_pending = 0;
        }
        if code == 11 {
            if self.state.expanded != 0 {
                self.current_action(host, ControllerAction::Activate)?;
            }
            return Ok(());
        }
        if code == 28 {
            if self.state.mode == 2 {
                let selection = (key == self.state.business_keys[3]).then_some(detail);
                host.controller(
                    self,
                    Controller::Business,
                    ControllerAction::Conversion(selection),
                )?;
            }
            return Ok(());
        }
        if code != 12 {
            return Ok(());
        }
        if key == self.state.toggle_key {
            self.state.expanded = u8::from(self.state.expanded == 0);
            self.refresh_open(p, images, fonts, host)?;
        }
        if key == self.state.title_key && matches!(self.state.mode, 1 | 2) {
            self.current_action(host, ControllerAction::PublishSelection)?;
        }
        let mode = key.wrapping_sub(self.state.mode_key);
        if key >= self.state.mode_key
            && key
                < self
                    .state
                    .mode_key
                    .wrapping_add(values::MAIN_MODE_COUNT as u32)
        {
            for i in 0..values::MAIN_MODE_COUNT {
                if i as u32 != mode {
                    self.select(0x48c + i as u32 * 4, 0)?;
                }
            }
            let id = self.layout.alias(0x48c + mode * 4)?;
            let Subtype::Visual(v) = &self.layout.node(id)?.subtype else {
                return Err("Main mode Visual absent".into());
            };
            if v.selected336 == 1 {
                if matches!(self.state.mode, 1 | 2 | 5) {
                    self.current_action(host, ControllerAction::Mode(mode))?;
                }
                let group = key
                    .wrapping_sub(self.state.mode_key)
                    .wrapping_add(values::MAIN_MODE_GROUP_BASE);
                host.show_group(self, group)?;
            }
        }
        let info = key.wrapping_sub(self.state.info_key);
        if key >= self.state.info_key
            && key
                < self
                    .state
                    .info_key
                    .wrapping_add(values::MAIN_INFO_COUNT as u32)
        {
            for i in 0..values::MAIN_INFO_COUNT {
                if i as u32 != info {
                    self.select(0x4a4 + i as u32 * 4, 0)?;
                }
            }
            if matches!(self.state.mode, 1 | 2) {
                self.current_action(host, ControllerAction::Info(info))?;
            }
            let group = key
                .wrapping_sub(self.state.info_key)
                .wrapping_add(values::MAIN_INFO_GROUP_BASE);
            host.show_group(self, group)?;
        }
        for i in 0..self.state.property_keys.len() {
            if key == self.state.property_keys[i] {
                let action = match i {
                    0 => ControllerAction::Primary,
                    1 => ControllerAction::Rights,
                    2 => ControllerAction::Offer(0),
                    _ => ControllerAction::Offer(1),
                };
                host.controller(self, Controller::Property, action)?;
                if let Some(group) = values::MAIN_PROPERTY_ACTION_GROUPS[i] {
                    host.show_group(self, group)?;
                }
                return Ok(());
            }
        }
        for i in values::MAIN_BUSINESS_ACTION_KEYS {
            if key == self.state.business_keys[i] {
                let action = match i {
                    1 => ControllerAction::Trade,
                    2 => ControllerAction::Demolition,
                    4 => ControllerAction::BeginConversion,
                    5 => ControllerAction::Detail(0),
                    _ => ControllerAction::Detail(1),
                };
                host.controller(self, Controller::Business, action)?;
                if let Some(group) = values::MAIN_BUSINESS_ACTION_GROUPS[i] {
                    host.show_group(self, group)?;
                }
                return Ok(());
            }
        }
        Ok(())
    }
}

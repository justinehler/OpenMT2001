//! Retained graphics options with two independent linked radio groups.
use super::super::{
    frontend_controls::{Scroll, ScrollEvents, ScrollResources},
    frontend_toggle::Toggle,
};
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub action: ActionResource<'a>,
    pub regions: [&'a str; 24],
    pub captions: [u32; 14],
    pub caption_color: u32,
    pub radio_images: [u32; 2],
    pub scroll: ScrollResources,
}
pub trait Host {
    fn clip_mode(&mut self) -> Result<i32, String>;
    fn set_clip_mode(&mut self, value: i32) -> Result<(), String>;
    fn detail_mode(&mut self) -> Result<i32, String>;
    fn set_detail_mode(&mut self, value: i32) -> Result<(), String>;
    fn gamma(&mut self) -> Result<u32, String>;
    fn set_gamma(&mut self, value: u32) -> Result<(), String>;
    fn click_sound(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
}
fn radio_changed(h: &mut impl Host, key: u32) -> Result<(), String> {
    for (index, &slot) in values::GRAPHICS_FIRST_RADIOS.iter().enumerate() {
        if key == values::GRAPHICS_RADIO_KEYS[slot] {
            h.set_clip_mode(index as i32)?;
        }
    }
    for (index, &slot) in values::GRAPHICS_SECOND_RADIOS.iter().enumerate() {
        if key == values::GRAPHICS_RADIO_KEYS[slot] {
            h.set_detail_mode(index as i32)?;
        }
    }
    Ok(())
}
struct SliderEvents<'a, H>(&'a mut H);
impl<H: Host> ScrollEvents for SliderEvents<'_, H> {
    fn changed(&mut self, key: u32, value: i32) -> Result<(), String> {
        if key == values::GRAPHICS_SLIDER_KEY {
            self.0.set_gamma(value as u32)?;
        }
        Ok(())
    }
}
struct TriggerEvents<'a, H> {
    before: &'a mut [Box<Toggle>],
    after: &'a mut [Box<Toggle>],
    host: &'a mut H,
}
impl<H: Host> super::super::frontend_toggle::Events for TriggerEvents<'_, H> {
    fn click_sound(&mut self) -> Result<(), String> {
        self.host.click_sound()
    }
    fn clear_peer(&mut self, id: WidgetId) -> Result<(), String> {
        self.before
            .iter_mut()
            .chain(self.after.iter_mut())
            .find(|t| t.id == id)
            .ok_or("Graphics radio peer absent")?
            .active = 0;
        Ok(())
    }
    fn message(&mut self, code: u32, key: u32, _: u32) -> Result<(), String> {
        if code == values::FRONTEND_TRIGGER_CHANGED {
            radio_changed(self.host, key)?;
        }
        Ok(())
    }
}
pub struct GraphicsSettings {
    pub owner: PanelOwner,
    pub back: Option<Box<Action>>,
    pub labels: Vec<Box<RetainedText>>,
    pub label_keys: Vec<u32>,
    pub radios: Vec<Box<Toggle>>,
    pub slider: Option<Box<Scroll>>,
    pub backings: [[f32; 4]; 3],
    pub title_bounds: [f32; 4],
    pub heading_bounds: [f32; 4],
    pub outer_bounds: [f32; 4],
    started: bool,
}
impl GraphicsSettings {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                b,
                PanelId::Frontend(8),
                values::GRAPHICS_SETTINGS_SPAN,
                None,
            )?,
            back: None,
            labels: Vec::new(),
            label_keys: Vec::new(),
            radios: Vec::new(),
            slider: None,
            backings: [[0.; 4]; 3],
            title_bounds: [0.; 4],
            heading_bounds: [0.; 4],
            outer_bounds: [0.; 4],
            started: false,
        })
    }
    fn label(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        r: &Resources<'_>,
        index: usize,
    ) -> Result<(), String> {
        let bounds = typed_panel::named(
            b,
            self.owner.id,
            r.regions[values::GRAPHICS_LABEL_REGIONS[index]],
        )?;
        self.owner.child(self.owner.panel.children.len() as u32);
        self.label_keys.push(values::GRAPHICS_LABEL_KEYS[index]);
        self.labels.push(Box::new(RetainedText::new(bounds)));
        let t = self.labels.last_mut().unwrap();
        t.text.extent440900(bounds)?;
        let heading = (2..=4).contains(&index);
        if heading {
            t.text.background_color = r.caption_color;
            t.text.background = 1;
        }
        if !heading && index != 12 {
            t.text.set_font(f, values::GRAPHICS_LABEL_FONTS[index])?;
        }
        t.identifier(f, r.captions[index])?;
        if heading || index == 12 {
            t.text.set_font(f, values::GRAPHICS_LABEL_FONTS[index])?;
        }
        if index < 12 {
            t.text.colors[..t.text.group.count as usize].fill(if heading {
                values::SESSION_CAPTION_COLOR
            } else {
                0
            });
        }
        t.text.style440650(
            values::GRAPHICS_LABEL_STYLES[index],
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        if index == 0 {
            self.title_bounds = bounds;
        }
        if index == 1 {
            self.heading_bounds = bounds;
        }
        Ok(())
    }
    fn radio(&mut self, b: &mut Builder, r: &Resources<'_>, index: usize) -> Result<(), String> {
        let bounds = typed_panel::named(
            b,
            self.owner.id,
            r.regions[values::GRAPHICS_RADIO_REGIONS[index]],
        )?;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.radios.push(Box::new(Toggle::new(
            id,
            values::GRAPHICS_RADIO_KEYS[index],
        )));
        let t = self.radios.last_mut().unwrap();
        t.initialize(bounds)?;
        t.set_images(r.radio_images)
    }
    fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Graphics settings layout cannot replay".into());
        }
        self.started = true;
        let bounds = typed_panel::named(b, self.owner.id, r.action.region)?;
        self.owner.child(0);
        self.back = Some(Box::new(Action::new(r.action.rgb)));
        self.back.as_mut().unwrap().initialize(
            bounds,
            f,
            r.action.identifier,
            values::FRONTEND_STANDARD_ACTION_FONT,
        )?;
        for index in 0..5 {
            self.label(b, f, r, index)?;
        }
        for row in 0..3 {
            let first = if row < 2 { 5 + row * 3 } else { 11 };
            self.label(b, f, r, first)?;
            self.radio(b, r, row * 2)?;
            if row < 2 {
                self.label(b, f, r, first + 1)?;
                self.radio(b, r, row * 2 + 1)?;
                self.label(b, f, r, first + 2)?;
                self.backings[row] = typed_panel::named(
                    b,
                    self.owner.id,
                    r.regions[values::GRAPHICS_BACKING_REGIONS[row]],
                )?;
            }
        }
        self.backings[2] = typed_panel::named(
            b,
            self.owner.id,
            r.regions[values::GRAPHICS_BACKING_REGIONS[2]],
        )?;
        for &slot in &values::GRAPHICS_FIRST_RADIOS {
            let peers = values::GRAPHICS_FIRST_RADIOS
                .into_iter()
                .filter(|&i| i != slot)
                .map(|i| Some(self.radios[i].id))
                .collect::<Vec<_>>();
            self.radios[slot].peers = [peers[0], peers[1]];
        }
        for &slot in &values::GRAPHICS_SECOND_RADIOS {
            let other = values::GRAPHICS_SECOND_RADIOS
                .into_iter()
                .find(|&i| i != slot)
                .unwrap();
            self.radios[slot].peers = [Some(self.radios[other].id), None];
        }
        self.radios[values::GRAPHICS_FIRST_RADIOS[0]].active = 1;
        self.radios[values::GRAPHICS_SECOND_RADIOS[0]].active = 1;
        let bounds = typed_panel::named(b, self.owner.id, r.regions[20])?;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.slider = Some(Box::new(Scroll::new(
            id,
            values::GRAPHICS_SLIDER_KEY,
            false,
        )));
        let slider = self.slider.as_mut().unwrap();
        slider.initialize(
            bounds[0] as i32,
            bounds[1] as i32,
            (bounds[2] - bounds[0]) as i32,
            &r.scroll,
        )?;
        slider.extent = values::GRAPHICS_SLIDER_EXTENT;
        slider.apply(values::GRAPHICS_SLIDER_INITIAL, &mut SliderEvents(h))?;
        for index in 12..r.captions.len() {
            self.label(b, f, r, index)?;
        }
        self.outer_bounds = typed_panel::named(b, self.owner.id, r.regions[23])?;
        self.owner.finish_layout(b)
    }
    fn activate(&mut self, slot: usize) -> Result<(), String> {
        let peers = self
            .radios
            .get(slot)
            .ok_or("Graphics selection outside radio domain")?
            .peers;
        self.radios[slot].active = 1;
        for id in peers.into_iter().flatten() {
            self.radios
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or("Graphics radio peer absent")?
                .active = 0;
        }
        Ok(())
    }
    pub fn show(&mut self, h: &mut impl Host) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.owner.panel.block34d = 1;
            let first = h.clip_mode()?;
            let slot = *values::GRAPHICS_FIRST_RADIOS
                .get(usize::try_from(first).map_err(|_| "Graphics clip mode negative")?)
                .ok_or("Graphics clip mode outside radio domain")?;
            self.activate(slot)?;
            let mut second = h.detail_mode()?;
            if second >= values::GRAPHICS_SECOND_RADIOS.len() as i32 {
                second = values::GRAPHICS_SECOND_RADIOS.len() as i32 - 1;
                h.set_detail_mode(second)?;
            }
            let slot = *values::GRAPHICS_SECOND_RADIOS
                .get(usize::try_from(second).map_err(|_| "Graphics detail mode negative")?)
                .ok_or("Graphics detail mode outside radio domain")?;
            self.activate(slot)?;
            let gamma = h.gamma()?;
            self.slider
                .as_mut()
                .ok_or("Graphics slider absent")?
                .apply(gamma as i32, &mut SliderEvents(h))?;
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
        value: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            36 => radio_changed(h, key)?,
            25 => SliderEvents(h).changed(key, value as i32)?,
            12 if key == 0 => {
                self.hide(g)?;
                h.present(PanelId::Frontend(values::GRAPHICS_BACK_PANEL))?;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn radio_phase(
        &mut self,
        h: &mut impl Host,
        index: usize,
        phase: u32,
        detail: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if index >= self.radios.len() {
            return Err("Graphics radio outside domain".into());
        }
        let (before, tail) = self.radios.split_at_mut(index);
        let (current, after) = tail.split_first_mut().unwrap();
        current.event(
            &mut TriggerEvents {
                before,
                after,
                host: h,
            },
            phase,
            detail,
        )
    }
    pub fn apply_slider(&mut self, h: &mut impl Host, value: i32) -> Result<(), String> {
        self.owner.require_registered()?;
        self.slider
            .as_mut()
            .ok_or("Graphics slider absent")?
            .apply(value, &mut SliderEvents(h))
    }
}
impl Secondary {
    pub fn graphics_settings(&self) -> Option<&GraphicsSettings> {
        self.graphics_settings.as_ref()
    }
    pub fn construct_graphics_settings(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(8)?;
        let result = (|| {
            self.graphics_settings = Some(GraphicsSettings::begin(&mut self.builder)?);
            let p = self.graphics_settings.as_mut().unwrap();
            p.layout(&mut self.builder, f, h, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_graphics_settings(&mut self, h: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .graphics_settings
            .as_mut()
            .ok_or("Graphics settings absent")?
            .show(h);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_graphics_settings(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .graphics_settings
            .as_mut()
            .ok_or("Graphics settings absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_graphics_settings(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.graphics_settings
            .as_mut()
            .ok_or("Graphics settings absent")?
            .reset()
    }
    pub fn graphics_settings_event(
        &mut self,
        h: &mut impl Host,
        code: u32,
        key: u32,
        value: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .graphics_settings
            .as_mut()
            .ok_or("Graphics settings absent")?
            .event(h, &mut self.group, code, key, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn graphics_radio_phase(
        &mut self,
        h: &mut impl Host,
        index: usize,
        phase: u32,
        detail: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .graphics_settings
            .as_mut()
            .ok_or("Graphics settings absent")?
            .radio_phase(h, index, phase, detail);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn apply_graphics_slider(&mut self, h: &mut impl Host, value: i32) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .graphics_settings
            .as_mut()
            .ok_or("Graphics settings absent")?
            .apply_slider(h, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "graphics_settings_construction_tests.rs"]
mod tests;

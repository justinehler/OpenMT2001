//! Gameplay options, including the independent button-control checkbox subtype.
use super::super::frontend_controls::{Scroll, ScrollEvents, ScrollResources};
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub action: ActionResource<'a>,
    pub regions: [&'a str; 23],
    pub captions: [u32; 14],
    pub state_captions: [u32; 2],
    pub caption_color: u32,
    pub checkbox_images: [u32; 2],
    pub scroll: ScrollResources,
}
pub trait Host {
    fn sensitivity(&mut self) -> Result<u32, String>;
    fn set_sensitivity(&mut self, value: u32) -> Result<(), String>;
    fn option(&mut self, index: usize) -> Result<u8, String>;
    fn set_option(&mut self, index: usize, value: u8) -> Result<(), String>;
    fn apply_cursor(&mut self, enabled: bool) -> Result<(), String>;
    fn click_sound(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
}
/// UiButtonControl (42c8c0 / 42c9e0), distinct from the radio-image trigger.
pub struct Checkbox {
    pub id: WidgetId,
    pub source_key: u32,
    pub bounds: [f32; 4],
    pub images: Option<[u32; 2]>,
    pub on: u8,
    pub input_blocked: u8,
    pub hover_active: u8,
    pub pulse: u8,
    pub previous_pulse: u8,
    pub down_phase: u8,
    pub visible: u8,
    pub disabled: u8,
}
#[must_use = "Dispatch the button's reached owner event synchronously"]
pub struct CheckboxEvent {
    pub code: u32,
    pub key: u32,
    pub detail: u32,
}
impl Checkbox {
    fn new(id: WidgetId, key: u32, bounds: [f32; 4]) -> Self {
        Self {
            id,
            source_key: key,
            bounds,
            images: None,
            on: 1,
            input_blocked: 0,
            hover_active: 0,
            pulse: 0,
            previous_pulse: 0,
            down_phase: 0,
            visible: 1,
            disabled: 0,
        }
    }
    pub fn image(&self) -> Result<u32, String> {
        Ok(self.images.ok_or("Checkbox images absent")?[usize::from(self.on == 0)])
    }
    fn phase(
        &mut self,
        h: &mut impl Host,
        phase: u32,
        detail: u32,
    ) -> Result<Option<CheckboxEvent>, String> {
        self.previous_pulse = self.pulse;
        self.pulse = 0;
        if self.input_blocked != 0 || phase == 11 {
            return Ok(None);
        }
        if (4..=5).contains(&phase) {
            if self.hover_active == 0 {
                h.click_sound()?;
                self.pulse = 1;
                self.on = u8::from(self.on == 0);
            }
            self.hover_active = 1;
        } else {
            self.hover_active = 0;
        }
        let code = match phase {
            3 => {
                self.down_phase = 0;
                self.hover_active = 0;
                31
            }
            2 => {
                self.down_phase = 1;
                32
            }
            _ if self.pulse != 0 => 33,
            _ => return Ok(None),
        };
        Ok(Some(CheckboxEvent {
            code,
            key: self.source_key,
            detail: if code == 33 { detail } else { 0 },
        }))
    }
}
struct SliderEvents<'a, H>(&'a mut H);
impl<H: Host> ScrollEvents for SliderEvents<'_, H> {
    fn changed(&mut self, key: u32, value: i32) -> Result<(), String> {
        if key == values::GAMEPLAY_SLIDER_KEY {
            self.0.set_sensitivity(value as u32)?;
        }
        Ok(())
    }
}
pub struct GameplaySettings {
    pub owner: PanelOwner,
    pub back: Option<Box<Action>>,
    pub labels: Vec<Box<RetainedText>>,
    pub label_keys: Vec<u32>,
    pub toggles: Vec<Box<Checkbox>>,
    pub slider: Option<Box<Scroll>>,
    pub lines: [[f32; 4]; 4],
    pub title_bounds: [f32; 4],
    pub heading_bounds: [f32; 4],
    pub backing_bounds: [f32; 4],
    state_captions: [u32; 2],
    started: bool,
}
impl GameplaySettings {
    fn begin(b: &mut Builder, r: &Resources<'_>) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                b,
                PanelId::Frontend(7),
                values::GAMEPLAY_SETTINGS_SPAN,
                None,
            )?,
            back: None,
            labels: Vec::new(),
            label_keys: Vec::new(),
            toggles: Vec::new(),
            slider: None,
            lines: [[0.; 4]; 4],
            title_bounds: [0.; 4],
            heading_bounds: [0.; 4],
            backing_bounds: [0.; 4],
            state_captions: r.state_captions,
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
            r.regions[values::GAMEPLAY_LABEL_REGIONS[index]],
        )?;
        self.owner.child(self.owner.panel.children.len() as u32);
        self.label_keys.push(values::GAMEPLAY_LABEL_KEYS[index]);
        self.labels.push(Box::new(RetainedText::new(bounds)));
        let t = self.labels.last_mut().unwrap();
        t.text.extent440900(bounds)?;
        let heading = values::GAMEPLAY_HEADING_INDICES.contains(&index);
        if heading {
            t.text.background_color = r.caption_color;
            t.text.background = 1;
        } else {
            t.text.set_font(f, values::GAMEPLAY_LABEL_FONTS[index])?;
        }
        t.identifier(f, r.captions[index])?;
        if heading {
            t.text.set_font(f, values::GAMEPLAY_LABEL_FONTS[index])?;
        }
        if index < 12 {
            t.text.colors[..t.text.group.count as usize].fill(if heading {
                values::SESSION_CAPTION_COLOR
            } else {
                0
            });
        }
        t.text.style440650(
            values::GAMEPLAY_LABEL_STYLES[index],
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        if index == 10 {
            self.title_bounds = bounds;
        }
        if index == 11 {
            self.heading_bounds = bounds;
        }
        Ok(())
    }
    fn layout(&mut self, b: &mut Builder, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        if self.started {
            return Err("Gameplay settings layout cannot replay".into());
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
        for row in 0..values::GAMEPLAY_ROWS {
            for index in row * 3..row * 3 + 3 {
                self.label(b, f, r, index)?;
            }
            let bounds = typed_panel::named(b, self.owner.id, r.regions[row * 5 + 3])?;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.toggles.push(Box::new(Checkbox::new(
                id,
                values::GAMEPLAY_TOGGLE_KEYS[row],
                bounds,
            )));
            self.toggles.last_mut().unwrap().images = Some(r.checkbox_images);
            self.lines[row] = typed_panel::named(
                b,
                self.owner.id,
                r.regions[values::GAMEPLAY_LINE_REGIONS[row]],
            )?;
        }
        self.lines[3] = typed_panel::named(
            b,
            self.owner.id,
            r.regions[values::GAMEPLAY_LINE_REGIONS[3]],
        )?;
        for index in 9..12 {
            self.label(b, f, r, index)?;
        }
        let bounds = typed_panel::named(b, self.owner.id, r.regions[19])?;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.slider = Some(Box::new(Scroll::new(
            id,
            values::GAMEPLAY_SLIDER_KEY,
            false,
        )));
        self.slider.as_mut().unwrap().initialize(
            bounds[0] as i32,
            bounds[1] as i32,
            (bounds[2] - bounds[0]) as i32,
            &r.scroll,
        )?;
        for index in 12..r.captions.len() {
            self.label(b, f, r, index)?;
        }
        self.backing_bounds = typed_panel::named(b, self.owner.id, r.regions[22])?;
        self.owner.finish_layout(b)
    }
    fn update_caption(&mut self, f: &mut Fonts, row: usize) -> Result<(), String> {
        let t = &mut self.labels[values::GAMEPLAY_STATE_INDICES[row]];
        t.clear()?;
        t.identifier(
            f,
            self.state_captions[usize::from(self.toggles[row].on != 1)],
        )
    }
    pub fn show(&mut self, f: &mut Fonts, h: &mut impl Host) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.owner.panel.block34d = 1;
            let slider = self.slider.as_mut().ok_or("Gameplay slider absent")?;
            slider.extent = values::GAMEPLAY_SLIDER_EXTENT;
            let value = h.sensitivity()?;
            slider.apply(value as i32, &mut SliderEvents(h))?;
            for index in 0..values::GAMEPLAY_ROWS {
                self.toggles[index].on = h.option(index)?;
            }
            for index in 0..values::GAMEPLAY_ROWS {
                self.update_caption(f, index)?;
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
        f: &mut Fonts,
        h: &mut impl Host,
        g: &mut PointerGroup,
        code: u32,
        key: u32,
        value: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            12 => {
                if key == 0 {
                    self.hide(g)?;
                    h.present(PanelId::Frontend(values::GAMEPLAY_BACK_PANEL))?;
                }
            }
            25 => SliderEvents(h).changed(key, value as i32)?,
            33 => {
                for row in 0..values::GAMEPLAY_ROWS {
                    if key == self.toggles[row].source_key {
                        self.update_caption(f, row)?;
                    }
                }
                for row in 0..values::GAMEPLAY_ROWS {
                    h.set_option(row, self.toggles[row].on)?;
                }
                if key == self.toggles[2].source_key {
                    h.apply_cursor(self.toggles[2].on != 0)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn checkbox_phase(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        g: &mut PointerGroup,
        row: usize,
        phase: u32,
        detail: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if let Some(e) = self
            .toggles
            .get_mut(row)
            .ok_or("Gameplay checkbox outside domain")?
            .phase(h, phase, detail)?
        {
            self.event(f, h, g, e.code, e.key, e.detail)?;
        }
        Ok(())
    }
    pub fn apply_slider(&mut self, h: &mut impl Host, value: i32) -> Result<(), String> {
        self.owner.require_registered()?;
        self.slider
            .as_mut()
            .ok_or("Gameplay slider absent")?
            .apply(value, &mut SliderEvents(h))
    }
}
impl Secondary {
    pub fn gameplay_settings(&self) -> Option<&GameplaySettings> {
        self.gameplay_settings.as_ref()
    }
    pub fn construct_gameplay_settings(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(7)?;
        let result = (|| {
            self.gameplay_settings = Some(GameplaySettings::begin(&mut self.builder, r)?);
            let p = self.gameplay_settings.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_gameplay_settings(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .gameplay_settings
            .as_mut()
            .ok_or("Gameplay settings absent")?
            .show(f, h);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_gameplay_settings(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .gameplay_settings
            .as_mut()
            .ok_or("Gameplay settings absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_gameplay_settings(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.gameplay_settings
            .as_mut()
            .ok_or("Gameplay settings absent")?
            .reset()
    }
    pub fn gameplay_settings_event(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        code: u32,
        key: u32,
        value: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .gameplay_settings
            .as_mut()
            .ok_or("Gameplay settings absent")?
            .event(f, h, &mut self.group, code, key, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn gameplay_checkbox_phase(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        row: usize,
        phase: u32,
        detail: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .gameplay_settings
            .as_mut()
            .ok_or("Gameplay settings absent")?
            .checkbox_phase(f, h, &mut self.group, row, phase, detail);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn apply_gameplay_slider(&mut self, h: &mut impl Host, value: i32) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .gameplay_settings
            .as_mut()
            .ok_or("Gameplay settings absent")?
            .apply_slider(h, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "gameplay_settings_construction_tests.rs"]
mod tests;

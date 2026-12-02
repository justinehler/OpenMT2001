//! Audio settings with two real horizontal indicators and their arrow children.
use super::super::frontend_controls::{Scroll, ScrollEvents, ScrollResources};
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub action: ActionResource<'a>,
    pub regions: [&'a str; 13],
    pub captions: [u32; 8],
    pub caption_color: u32,
    pub scroll: ScrollResources,
    pub initial_music: i32,
}
pub trait Host {
    fn music_volume(&mut self) -> Result<u32, String>;
    fn effects_volume(&mut self) -> Result<u32, String>;
    fn set_music_volume(&mut self, value: u32) -> Result<(), String>;
    fn set_effects_volume(&mut self, value: u32) -> Result<(), String>;
    fn restore_music_level(&mut self, value: u32) -> Result<(), String>;
    fn restore_audio_factor(&mut self, value: f32) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
}
struct Events<'a, H>(&'a mut H);
impl<H: Host> ScrollEvents for Events<'_, H> {
    fn changed(&mut self, key: u32, value: i32) -> Result<(), String> {
        if key == values::AUDIO_SLIDER_KEYS[0] {
            self.0.set_music_volume(value as u32)?;
            self.0.restore_music_level(value as u32)?;
        }
        if key == values::AUDIO_SLIDER_KEYS[1] {
            self.0.set_effects_volume(value as u32)?;
            self.0.restore_audio_factor(f32::from_bits(value as u32))?;
        }
        Ok(())
    }
}
pub struct AudioSettings {
    pub owner: PanelOwner,
    pub back: Option<Box<Action>>,
    pub labels: Vec<Box<RetainedText>>,
    pub label_keys: Vec<u32>,
    pub sliders: Vec<Box<Scroll>>,
    pub backing_quads: [[f32; 4]; 3],
    pub title_bounds: [f32; 4],
    pub backing_bounds: [f32; 4],
    pub background_visible: Option<u8>,
    started: bool,
}
impl AudioSettings {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(6), values::AUDIO_SETTINGS_SPAN, None)?,
            back: None,
            labels: Vec::new(),
            label_keys: Vec::new(),
            sliders: Vec::new(),
            backing_quads: [[0.; 4]; 3],
            title_bounds: [0.; 4],
            backing_bounds: [0.; 4],
            background_visible: None,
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
        let key = values::AUDIO_LABEL_KEYS[index];
        let bounds = if index == 2 {
            self.title_bounds
        } else {
            typed_panel::named(
                b,
                self.owner.id,
                r.regions[values::AUDIO_LABEL_REGIONS[index]],
            )?
        };
        self.owner.child(self.owner.panel.children.len() as u32);
        self.labels.push(Box::new(RetainedText::new(bounds)));
        self.label_keys.push(key);
        let text = self.labels.last_mut().unwrap();
        text.text.extent440900(bounds)?;
        if index < 2 {
            text.text.background_color = r.caption_color;
            text.text.background = 1;
        }
        if index == 2 {
            text.text.set_font(f, values::AUDIO_LABEL_FONTS[index])?;
        }
        text.identifier(f, r.captions[index])?;
        if index != 2 {
            text.text.set_font(f, values::AUDIO_LABEL_FONTS[index])?;
        }
        text.text.colors[..text.text.group.count as usize].fill(if index < 2 {
            values::SESSION_CAPTION_COLOR
        } else {
            0
        });
        text.text.style440650(
            values::AUDIO_LABEL_STYLES[index],
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        Ok(())
    }
    fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Audio settings layout cannot replay".into());
        }
        self.started = true;
        let bounds = typed_panel::named(b, self.owner.id, r.action.region)?;
        self.owner.child(0);
        self.back = Some(Box::new(Action::new(r.action.rgb)));
        self.back.as_mut().unwrap().initialize(
            bounds,
            f,
            r.action.identifier,
            values::AUDIO_ACTION_FONT,
        )?;
        self.label(b, f, r, 0)?;
        self.label(b, f, r, 1)?;
        for index in 0..3 {
            self.backing_quads[index] = typed_panel::named(b, self.owner.id, r.regions[index + 2])?;
        }
        self.title_bounds = typed_panel::named(b, self.owner.id, r.regions[5])?;
        self.label(b, f, r, 2)?;
        for index in 0..values::AUDIO_SLIDER_KEYS.len() {
            let key = values::AUDIO_SLIDER_KEYS[index];
            let bounds = typed_panel::named(b, self.owner.id, r.regions[index + 6])?;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.sliders.push(Box::new(Scroll::new(id, key, false)));
            let slider = self.sliders.last_mut().unwrap();
            slider.initialize(
                bounds[0] as i32,
                bounds[1] as i32,
                (bounds[2] - bounds[0]) as i32,
                &r.scroll,
            )?;
            slider.extent = values::AUDIO_SLIDER_EXTENT;
            if index == 0 {
                slider.apply(r.initial_music, &mut Events(h))?;
            }
        }
        for index in 3..r.captions.len() {
            self.label(b, f, r, index)?;
        }
        self.background_visible = Some(1);
        self.backing_bounds = typed_panel::named(b, self.owner.id, r.regions[12])?;
        self.owner.finish_layout(b)
    }
    pub fn show(&mut self, h: &mut impl Host) -> Result<(), String> {
        if self.owner.begin_show()? {
            let value = h.effects_volume()?;
            self.sliders[1].apply(value as i32, &mut Events(h))?;
            let value = h.music_volume()?;
            self.sliders[0].apply(value as i32, &mut Events(h))?;
            self.owner.panel.block34d = 1;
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
            25 => Events(h).changed(key, value as i32)?,
            12 if key == 0 => {
                self.hide(g)?;
                h.present(PanelId::Frontend(values::AUDIO_BACK_PANEL))?;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn apply_slider(
        &mut self,
        h: &mut impl Host,
        index: usize,
        value: i32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        self.sliders
            .get_mut(index)
            .ok_or("Audio slider outside domain")?
            .apply(value, &mut Events(h))
    }
}
impl Secondary {
    pub fn audio_settings(&self) -> Option<&AudioSettings> {
        self.audio_settings.as_ref()
    }
    pub fn construct_audio_settings(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(6)?;
        let result = (|| {
            self.audio_settings = Some(AudioSettings::begin(&mut self.builder)?);
            let p = self.audio_settings.as_mut().unwrap();
            p.layout(&mut self.builder, f, h, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_audio_settings(&mut self, h: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .audio_settings
            .as_mut()
            .ok_or("Audio settings absent")?
            .show(h);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_audio_settings(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .audio_settings
            .as_mut()
            .ok_or("Audio settings absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_audio_settings(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.audio_settings
            .as_mut()
            .ok_or("Audio settings absent")?
            .reset()
    }
    pub fn audio_settings_event(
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
            .audio_settings
            .as_mut()
            .ok_or("Audio settings absent")?
            .event(h, &mut self.group, code, key, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn apply_audio_slider(
        &mut self,
        h: &mut impl Host,
        index: usize,
        value: i32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .audio_settings
            .as_mut()
            .ok_or("Audio settings absent")?
            .apply_slider(h, index, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "audio_settings_construction_tests.rs"]
mod tests;

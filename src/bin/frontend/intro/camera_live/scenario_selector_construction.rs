//! Scenario selection with distinct selectable and ordinary three-Text lists.
use super::super::super::property_child::Caption;
use super::super::{
    frontend_controls::{OrdinaryList, Scroll, ScrollResources},
    frontend_selectable_list::SelectableList,
    frontend_toggle::Toggle,
};
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 2],
    pub regions: [&'a str; 19],
    pub captions: [u32; 8],
    pub caption_color: u32,
    pub radio_images: [u32; 2],
    pub scroll: ScrollResources,
}
#[derive(Clone)]
pub struct Level {
    pub handle: u64,
    pub identifier: i32,
    pub tutorial: bool,
    pub unlocked: bool,
    pub kind: u8,
    pub completed: [bool; 3],
    pub title: Caption,
    pub description: Caption,
    pub localized: bool,
}
pub struct RuntimeResources {
    pub space: Vec<u8>,
    pub detail_title: u32,
}
pub trait Host {
    fn next_level(&mut self, previous: Option<u64>) -> Result<Option<Level>, String>;
    fn select_level(&mut self, identifier: i32) -> Result<(), String>;
    fn selected_level(&mut self) -> Result<Option<Level>, String>;
    fn apply_difficulty(&mut self, index: usize) -> Result<(), String>;
    fn click_sound(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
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
            .ok_or("Scenario radio peer absent")?
            .active = 0;
        Ok(())
    }
    fn message(&mut self, code: u32, key: u32, _: u32) -> Result<(), String> {
        if code == values::FRONTEND_TRIGGER_CHANGED {
            for (index, &k) in values::SCENARIO_RADIO_KEYS.iter().enumerate() {
                if key == k {
                    self.host.apply_difficulty(index)?;
                }
            }
        }
        Ok(())
    }
}
pub struct ScenarioSelector {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub bounds: [[f32; 4]; 19],
    pub labels: Vec<Box<RetainedText>>,
    pub label_keys: Vec<u32>,
    pub list: Option<Box<SelectableList>>,
    pub details: Option<Box<OrdinaryList>>,
    pub scrolls: Vec<Box<Scroll>>,
    pub radios: Vec<Box<Toggle>>,
    started: bool,
}
impl ScenarioSelector {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                b,
                PanelId::Frontend(9),
                values::SCENARIO_SELECTOR_SPAN,
                None,
            )?,
            actions: Vec::new(),
            bounds: [[0.; 4]; 19],
            labels: Vec::new(),
            label_keys: Vec::new(),
            list: None,
            details: None,
            scrolls: Vec::new(),
            radios: Vec::new(),
            started: false,
        })
    }
    fn region(
        &mut self,
        b: &mut Builder,
        r: &Resources<'_>,
        index: usize,
    ) -> Result<[f32; 4], String> {
        let bounds = typed_panel::named(b, self.owner.id, r.regions[index])?;
        self.bounds[index] = bounds;
        Ok(bounds)
    }
    fn label(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        r: &Resources<'_>,
        index: usize,
    ) -> Result<(), String> {
        let bounds = self.region(b, r, values::SCENARIO_LABEL_REGIONS[index])?;
        self.owner.child(self.owner.panel.children.len() as u32);
        self.label_keys.push(values::SCENARIO_LABEL_KEYS[index]);
        self.labels.push(Box::new(RetainedText::new(bounds)));
        let t = self.labels.last_mut().unwrap();
        t.text.extent440900(bounds)?;
        t.text.set_font(f, values::SCENARIO_LABEL_FONTS[index])?;
        t.identifier(f, r.captions[index])?;
        let accent = (3..=4).contains(&index);
        if accent {
            t.text.background_color = r.caption_color;
            t.text.background = 1;
        }
        t.text.colors[..t.text.group.count as usize].fill(if accent {
            values::SESSION_CAPTION_COLOR
        } else {
            0
        });
        t.text.style440650(
            values::SCENARIO_LABEL_STYLES[index],
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        Ok(())
    }
    fn scroll(
        &mut self,
        r: &Resources<'_>,
        key: u32,
        rect: [f32; 4],
        top: f32,
    ) -> Result<WidgetId, String> {
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.scrolls.push(Box::new(Scroll::new(id, key, true)));
        self.scrolls.last_mut().unwrap().initialize(
            rect[2] as i32,
            (rect[1] + top) as i32,
            (rect[3] - rect[1]) as i32,
            &r.scroll,
        )?;
        Ok(id)
    }
    fn layout(&mut self, b: &mut Builder, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        if self.started {
            return Err("Scenario selector layout cannot replay".into());
        }
        self.started = true;
        for (index, a) in r.actions.iter().enumerate() {
            let bounds = typed_panel::named(b, self.owner.id, a.region)?;
            self.owner.child(index as u32);
            self.actions.push(Box::new(Action::new(a.rgb)));
            self.actions.last_mut().unwrap().initialize(
                bounds,
                f,
                a.identifier,
                values::FRONTEND_STANDARD_ACTION_FONT,
            )?;
        }
        self.label(b, f, r, 0)?;
        for index in 1..5 {
            self.region(b, r, index)?;
        }
        for index in 1..5 {
            self.label(b, f, r, index)?;
        }
        let mut rect = self.region(b, r, 9)?;
        rect[2] -= r.scroll.metric[0] as f32;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.details = Some(Box::new(OrdinaryList::new(
            id,
            values::SCENARIO_DETAIL_KEYS[0],
            rect,
        )));
        let details = self.details.as_mut().unwrap();
        details.initialize(f)?;
        let product = details.product.as_mut().unwrap();
        for (text, style) in [&mut product.primary, &mut product.secondary]
            .into_iter()
            .zip(values::SESSION_DETAIL_STYLES)
        {
            text.style440650(
                style,
                values::SCENARIO_LIST_INSET,
                values::SCENARIO_LIST_INSET,
            );
            text.gap = values::FRONTEND_ROW_GAP;
            text.set_font(f, values::SCENARIO_LIST_FONT)?;
        }
        let indicator = self.scroll(r, values::SCENARIO_DETAIL_KEYS[1], rect, 0.)?;
        self.details.as_mut().unwrap().indicator = Some(indicator);
        self.scrolls[0].attach(id)?;
        let mut rect = self.region(b, r, 1)?;
        rect[2] -= r.scroll.metric[0] as f32;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.list = Some(Box::new(SelectableList::new(
            id,
            values::SCENARIO_LIST_KEYS[0],
            rect,
        )));
        let list = self.list.as_mut().unwrap();
        list.initialize()?;
        for (text, style) in [&mut list.primary, &mut list.secondary]
            .into_iter()
            .zip(values::SESSION_DETAIL_STYLES)
        {
            text.text.style440650(
                style,
                values::SCENARIO_LIST_INSET,
                values::SCENARIO_LIST_INSET,
            );
            text.text.gap = values::FRONTEND_ROW_GAP;
            text.text.set_font(f, values::SCENARIO_LIST_FONT)?;
        }
        let indicator = self.scroll(
            r,
            values::SCENARIO_LIST_KEYS[1],
            rect,
            values::SCENARIO_LIST_SCROLL_TOP,
        )?;
        self.list.as_mut().unwrap().attach(indicator)?;
        self.scrolls[1].attach(id)?;
        self.list.as_mut().unwrap().selectable = 1;
        for index in values::SCENARIO_CUP_REGIONS {
            self.region(b, r, index)?;
        }
        for row in 0..values::SCENARIO_RADIO_KEYS.len() {
            let bounds = self.region(b, r, values::SCENARIO_RADIO_REGIONS[row])?;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.radios
                .push(Box::new(Toggle::new(id, values::SCENARIO_RADIO_KEYS[row])));
            let radio = self.radios.last_mut().unwrap();
            radio.initialize(bounds)?;
            radio.set_images(r.radio_images)?;
            self.label(b, f, r, row + 5)?;
        }
        for slot in 0..self.radios.len() {
            let peers = (0..self.radios.len())
                .filter(|&i| i != slot)
                .map(|i| Some(self.radios[i].id))
                .collect::<Vec<_>>();
            self.radios[slot].peers = [peers[0], peers[1]];
        }
        self.owner.finish_layout(b)
    }
    fn eligible(level: &Level) -> bool {
        !level.tutorial && level.unlocked && level.kind == 0
    }
    fn rebuild(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        let list = self.list.as_mut().ok_or("Scenario list absent")?;
        list.clear_with_scroll(Some(&mut self.scrolls[1]))?;
        let mut previous = None;
        let mut row = 0;
        while let Some(level) = h.next_level(previous)? {
            previous = Some(level.handle);
            if Self::eligible(&level) {
                list.add_row(f, 1, &level.title, &r.space, Some(&mut self.scrolls[1]))?;
                list.associate(row, level.identifier)?;
                row += 1;
            }
        }
        Ok(())
    }
    fn refresh_details(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        let level = h
            .selected_level()?
            .ok_or("Scenario details has no selected source level")?;
        let title = &mut self.labels[2];
        title.clear()?;
        title.append_caption(f, &level.title)?;
        let details = self.details.as_mut().ok_or("Scenario details absent")?;
        details.clear_with_scroll(f, Some(&mut self.scrolls[0]))?;
        details.add_pair(
            f,
            &level.description,
            level.localized,
            &r.space,
            Some(&mut self.scrolls[0]),
        )
    }
    fn select(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: u32,
    ) -> Result<(), String> {
        let list = self.list.as_mut().ok_or("Scenario list absent")?;
        if let Some(event) = list.select_row(row as usize)? {
            let value = list.row_value(event.row as i32)?;
            h.select_level(value)?;
            self.refresh_details(f, h, r)?;
            self.actions[0].set_disabled(false);
        }
        Ok(())
    }
    fn open(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        let list = self.list.as_mut().ok_or("Scenario list absent")?;
        list.clear_with_scroll(Some(&mut self.scrolls[1]))?;
        list.clear_selection()?;
        self.owner.panel.block34d = 1;
        self.rebuild(f, h, r)?;
        self.details
            .as_mut()
            .ok_or("Scenario details absent")?
            .clear_with_scroll(f, Some(&mut self.scrolls[0]))?;
        self.actions[0].set_disabled(true);
        self.labels[2].clear()?;
        self.labels[2].identifier(f, r.detail_title)?;
        h.apply_difficulty(0)?;
        for (index, radio) in self.radios.iter_mut().enumerate() {
            radio.active = u8::from(index == 0);
        }
        let mut previous = None;
        let mut pending = 0;
        while let Some(level) = h.next_level(previous)? {
            previous = Some(level.handle);
            if Self::eligible(&level) {
                if !level.completed.into_iter().any(|v| v) {
                    self.select(f, h, r, pending)?;
                    return Ok(());
                }
                pending += 1;
            }
        }
        Ok(())
    }
    pub fn show(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            self.open(f, h, r)?;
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
        r: &RuntimeResources,
        code: u32,
        key: u32,
        value: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            11 => self.rebuild(f, h, r)?,
            28 if key == values::SCENARIO_LIST_KEYS[0] => {
                let identifier = self
                    .list
                    .as_ref()
                    .ok_or("Scenario list absent")?
                    .row_value(value as i32)?;
                h.select_level(identifier)?;
                self.refresh_details(f, h, r)?;
                self.actions[0].set_disabled(false);
            }
            36 => {
                for (index, &k) in values::SCENARIO_RADIO_KEYS.iter().enumerate() {
                    if key == k {
                        h.apply_difficulty(index)?;
                    }
                }
            }
            12 => {
                if key == 1 || (key == 0 && h.selected_level()?.is_some()) {
                    self.hide(g)?;
                    if let Some(&target) = values::SCENARIO_TARGETS.get(key as usize) {
                        h.present(PanelId::Frontend(target))?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn select_row(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        self.select(f, h, r, row)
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
            return Err("Scenario radio outside domain".into());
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
}
impl Secondary {
    pub fn scenario_selector(&self) -> Option<&ScenarioSelector> {
        self.scenario_selector.as_ref()
    }
    pub fn construct_scenario_selector(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(9)?;
        let result = (|| {
            self.scenario_selector = Some(ScenarioSelector::begin(&mut self.builder)?);
            let p = self.scenario_selector.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_scenario_selector(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .scenario_selector
            .as_mut()
            .ok_or("Scenario selector absent")?
            .show(f, h, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_scenario_selector(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .scenario_selector
            .as_mut()
            .ok_or("Scenario selector absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_scenario_selector(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.scenario_selector
            .as_mut()
            .ok_or("Scenario selector absent")?
            .reset()
    }
    pub fn scenario_selector_event(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        code: u32,
        key: u32,
        value: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .scenario_selector
            .as_mut()
            .ok_or("Scenario selector absent")?
            .event(f, h, &mut self.group, r, code, key, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn scenario_select_row(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .scenario_selector
            .as_mut()
            .ok_or("Scenario selector absent")?
            .select_row(f, h, r, row);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn scenario_radio_phase(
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
            .scenario_selector
            .as_mut()
            .ok_or("Scenario selector absent")?
            .radio_phase(h, index, phase, detail);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "scenario_selector_construction_tests.rs"]
mod tests;

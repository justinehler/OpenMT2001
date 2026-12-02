//! Saved-city browser. File, metadata and locale services are required peers.
use super::super::super::property_child::Caption;
use super::super::{
    frontend_controls::{Scroll, ScrollResources},
    frontend_selectable_list::SelectableList,
};
use super::typed_panel::RetainedText;
use super::*;
pub struct Resources<'a> {
    pub actions: [ActionResource<'a>; 3],
    pub regions: [&'a str; 16],
    pub captions: [u32; 13],
    pub scroll: ScrollResources,
}
pub struct RuntimeResources {
    pub space: Vec<u8>,
}
#[derive(Clone)]
pub struct File {
    pub name: Vec<u8>,
    pub written: i32,
}
pub struct Search {
    pub handle: Option<u64>,
    pub record: Option<File>,
}
pub struct Metadata {
    pub level: i32,
    pub year: i32,
    pub cash: f32,
}
pub struct Level {
    pub handle: u64,
    pub identifier: i32,
    pub title: Caption,
    pub description: Caption,
}
pub trait Host {
    fn first_file(&mut self) -> Result<Search, String>;
    fn next_file(&mut self, handle: u64) -> Result<Option<File>, String>;
    fn close_files(&mut self, handle: Option<u64>) -> Result<(), String>;
    fn split_saved_filename(&mut self, name: &[u8]) -> Result<(), String>;
    fn saved_filename(&mut self) -> Result<Vec<u8>, String>;
    fn prepare_timestamp(&mut self, file: &File) -> Result<(), String>;
    fn timestamp(&mut self, file: &File) -> Result<Caption, String>;
    fn read_metadata(&mut self, name: &[u8]) -> Result<bool, String>;
    fn metadata(&mut self) -> Result<Metadata, String>;
    fn cash_caption(&mut self, value: f32) -> Result<Caption, String>;
    fn first_level(&mut self) -> Result<Option<Level>, String>;
    fn next_level(&mut self, handle: u64) -> Result<Option<Level>, String>;
    fn restore_city(&mut self, name: &[u8]) -> Result<bool, String>;
    fn delete_file(&mut self, name: &[u8]) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn confirm_delete(&mut self, name: &[u8]) -> Result<(), String>;
    fn release_prompt(&mut self) -> Result<(), String>;
}
pub struct SaveBrowser {
    pub owner: PanelOwner,
    pub actions: Vec<Box<Action>>,
    pub labels: Vec<Box<RetainedText>>,
    pub label_keys: Vec<u32>,
    pub title_bounds: [f32; 4],
    pub label_bounds: [[f32; 4]; values::SAVE_BROWSER_BOUND_PAIRS],
    pub value_bounds: [[f32; 4]; values::SAVE_BROWSER_BOUND_PAIRS],
    pub list_bounds: [[f32; 4]; 2],
    pub heading_bounds: [[f32; 4]; 2],
    pub lists: Vec<Box<SelectableList>>,
    pub scrolls: Vec<Box<Scroll>>,
    pub selected: Option<i32>,
    layout_started: bool,
}
impl SaveBrowser {
    fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(11), values::SAVE_BROWSER_SPAN, None)?,
            actions: Vec::new(),
            labels: Vec::new(),
            label_keys: Vec::new(),
            title_bounds: [0.; 4],
            label_bounds: [[0.; 4]; values::SAVE_BROWSER_BOUND_PAIRS],
            value_bounds: [[0.; 4]; values::SAVE_BROWSER_BOUND_PAIRS],
            list_bounds: [[0.; 4]; 2],
            heading_bounds: [[0.; 4]; 2],
            lists: Vec::new(),
            scrolls: Vec::new(),
            selected: None,
            layout_started: false,
        })
    }
    fn label(
        &mut self,
        f: &mut Fonts,
        bounds: [f32; 4],
        key: u32,
        caption: u32,
        font: u32,
    ) -> Result<(), String> {
        self.owner.child(self.owner.panel.children.len() as u32);
        self.label_keys.push(key);
        self.labels.push(Box::new(RetainedText::new(bounds)));
        let t = self.labels.last_mut().unwrap();
        t.text.extent440900(bounds)?;
        t.text.set_font(f, font)?;
        t.identifier(f, caption)?;
        t.text.colors[..t.text.group.count as usize].fill(0);
        t.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        Ok(())
    }
    fn coordinate(v: f32) -> Result<i32, String> {
        Ok(super::super::super::case_zero_text::trunc(f64::from(v))? as i16 as i32)
    }
    fn layout(&mut self, b: &mut Builder, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        if self.layout_started {
            return Err("Save browser layout cannot replay".into());
        }
        self.layout_started = true;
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
        self.title_bounds = typed_panel::named(b, self.owner.id, r.regions[0])?;
        self.label(
            f,
            self.title_bounds,
            values::SAVE_BROWSER_TITLE_KEY,
            r.captions[0],
            values::SAVE_BROWSER_TITLE_FONT,
        )?;
        for row in 0..values::SAVE_BROWSER_PAIRS {
            let bounds = typed_panel::named(b, self.owner.id, r.regions[row + 1])?;
            self.label(
                f,
                bounds,
                self.owner.panel.children.len() as u32,
                r.captions[row * 2 + 1],
                values::SAVE_BROWSER_CAPTION_FONT,
            )?;
            self.label_bounds[row] = typed_panel::named(b, self.owner.id, r.regions[row + 1])?;
            let text = self.labels.last_mut().unwrap();
            text.text.colors[..text.text.group.count as usize].fill(values::SESSION_CAPTION_COLOR);
            let bounds = typed_panel::named(b, self.owner.id, r.regions[row + 6])?;
            self.label(
                f,
                bounds,
                self.owner.panel.children.len() as u32,
                r.captions[row * 2 + 2],
                values::SAVE_BROWSER_CAPTION_FONT,
            )?;
            self.value_bounds[row] = typed_panel::named(b, self.owner.id, r.regions[row + 6])?;
        }
        for index in 0..2 {
            self.list_bounds[index] = typed_panel::named(b, self.owner.id, r.regions[index + 11])?;
        }
        for index in 0..2 {
            self.heading_bounds[index] =
                typed_panel::named(b, self.owner.id, r.regions[index + 13])?;
            self.label(
                f,
                self.heading_bounds[index],
                self.owner.panel.children.len() as u32,
                r.captions[index + 11],
                values::SAVE_BROWSER_CAPTION_FONT,
            )?;
        }
        for index in 0..2 {
            let mut bounds = if index == 0 {
                self.list_bounds[0]
            } else {
                typed_panel::named(b, self.owner.id, r.regions[15])?
            };
            if index == 0 {
                bounds[3] -= values::SAVE_BROWSER_LIST_BOTTOM;
            }
            bounds[2] -= r.scroll.metric[0] as f32;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.lists.push(Box::new(SelectableList::new(
                id,
                values::SAVE_BROWSER_LIST_KEYS[index],
                bounds,
            )));
            let list = self.lists.last_mut().unwrap();
            list.initialize()?;
            list.primary.text.style440650(
                values::SESSION_DETAIL_STYLES[0],
                0,
                values::SCENARIO_LIST_INSET,
            );
            list.secondary.text.style440650(
                values::SESSION_DETAIL_STYLES[1],
                values::SCENARIO_LIST_INSET,
                values::SCENARIO_LIST_INSET,
            );
            list.primary.text.gap = values::FRONTEND_ROW_GAP;
            list.secondary.text.gap = values::FRONTEND_ROW_GAP;
            list.primary
                .text
                .set_font(f, values::SAVE_BROWSER_LIST_FONTS[index])?;
            list.secondary
                .text
                .set_font(f, values::SAVE_BROWSER_LIST_FONTS[index])?;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.scrolls.push(Box::new(Scroll::new(
                id,
                values::SAVE_BROWSER_SCROLL_KEYS[index],
                true,
            )));
            let height = bounds[3] - bounds[1]
                + if index == 0 {
                    values::SAVE_BROWSER_LIST_BOTTOM
                } else {
                    0.
                };
            self.scrolls.last_mut().unwrap().initialize(
                Self::coordinate(bounds[2])?,
                Self::coordinate(bounds[1])?,
                Self::coordinate(height)?,
                &r.scroll,
            )?;
            self.lists[index].attach(id)?;
            self.scrolls[index].attach(self.lists[index].id)?;
            if index == 0 {
                self.lists[index].selectable = 1;
            }
        }
        self.selected = Some(-1);
        self.owner.finish_layout(b)
    }
    fn selected(&self) -> Result<i32, String> {
        self.selected
            .ok_or("Save browser selected word unwritten".into())
    }
    fn nth_file(h: &mut impl Host, row: i32) -> Result<File, String> {
        let mut search = h.first_file()?;
        if let Some(handle) = search.handle {
            for _ in 0..row {
                if let Some(file) = h.next_file(handle)? {
                    search.record = Some(file);
                }
            }
        }
        h.close_files(search.handle)?;
        search
            .record
            .ok_or("Save browser filename remained unwritten after failed search".into())
    }
    fn replace_value(
        &mut self,
        f: &mut Fonts,
        row: usize,
        caption: &Caption,
    ) -> Result<(), String> {
        let text = &mut self.labels[values::SAVE_BROWSER_VALUE_INDICES[row]];
        text.clear()?;
        text.append_caption(f, caption)
    }
    fn refresh_details(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: i32,
    ) -> Result<(), String> {
        self.lists[1].clear_with_scroll(Some(&mut self.scrolls[1]))?;
        for row in 0..values::SAVE_BROWSER_PAIRS {
            self.replace_value(f, row, &Caption::Empty)?;
        }
        if row == -1 {
            return Ok(());
        }
        let file = Self::nth_file(h, row)?;
        if !h.read_metadata(&file.name)? {
            return Ok(());
        }
        h.split_saved_filename(&file.name)?;
        let mut level = h.first_level()?;
        while let Some(current) = level {
            if current.identifier == h.metadata()?.level {
                self.lists[1].clear_with_scroll(Some(&mut self.scrolls[1]))?;
                self.replace_value(f, 1, &current.title)?;
                self.lists[1].add_row(
                    f,
                    0,
                    &current.description,
                    &r.space,
                    Some(&mut self.scrolls[1]),
                )?;
            }
            level = h.next_level(current.handle)?;
        }
        let filename = h.saved_filename()?;
        self.replace_value(f, 0, &Caption::Bytes(filename))?;
        let year = h.metadata()?.year;
        self.replace_value(f, 2, &Caption::Bytes(year.to_string().into_bytes()))?;
        let cash = h.metadata()?.cash;
        let text = h.cash_caption(cash)?;
        self.replace_value(f, 3, &text)
    }
    fn enumerate(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        let drain = h.first_file()?;
        if let Some(handle) = drain.handle {
            while h.next_file(handle)?.is_some() {}
        }
        h.close_files(drain.handle)?;
        self.lists[0].clear_with_scroll(Some(&mut self.scrolls[0]))?;
        let mut search = h.first_file()?;
        let mut row = 0;
        if let Some(handle) = search.handle {
            loop {
                let file = search
                    .record
                    .as_ref()
                    .ok_or("Save enumeration record unwritten")?;
                h.prepare_timestamp(file)?;
                h.split_saved_filename(&file.name)?;
                let timestamp = h.timestamp(file)?;
                let filename = h.saved_filename()?;
                self.lists[0].add_row(
                    f,
                    1,
                    &Caption::Bytes(filename),
                    &r.space,
                    Some(&mut self.scrolls[0]),
                )?;
                self.lists[0].add_line(f, &timestamp, &r.space)?;
                self.lists[0].associate(row, row as i32)?;
                row += 1;
                if let Some(file) = h.next_file(handle)? {
                    search.record = Some(file);
                } else {
                    break;
                }
            }
        }
        h.close_files(search.handle)?;
        self.selected = Some(-1);
        Ok(())
    }
    fn disable_selection_actions(&mut self) {
        self.actions[2].set_disabled(true);
        self.actions[0].set_disabled(true);
    }
    fn open(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        self.lists[0].clear_selection()?;
        self.refresh_details(f, h, r, -1)?;
        self.enumerate(f, h, r)?;
        self.disable_selection_actions();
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
            self.owner.finish_hide(g);
        }
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    fn selection_event(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: u32,
    ) -> Result<(), String> {
        self.selected = Some(self.lists[0].row_value(row as i32)?);
        self.actions[2].set_disabled(false);
        self.actions[0].set_disabled(false);
        self.refresh_details(f, h, r, self.selected()?)
    }
    pub fn select_row(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        if let Some(e) = self.lists[0].select_row(row)? {
            self.selection_event(f, h, r, e.row)?;
        }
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
            28 if key == values::SAVE_BROWSER_LIST_KEYS[0] => {
                self.selection_event(f, h, r, value)?
            }
            12 => match key {
                0 => {
                    let row = self.selected()?;
                    if row != -1 {
                        let file = Self::nth_file(h, row)?;
                        if h.restore_city(&file.name)? {
                            self.hide(g)?;
                        }
                    }
                }
                1 => {
                    self.hide(g)?;
                    h.present(PanelId::Frontend(values::SAVE_BROWSER_BACK_PANEL))?;
                }
                2 => {
                    if self.selected()? != -1 {
                        let name = h.saved_filename()?;
                        h.confirm_delete(&name)?;
                    }
                }
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
    pub fn delete_reply(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        choice: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        h.release_prompt()?;
        if choice == 0 {
            let mut search = h.first_file()?;
            if let Some(handle) = search.handle {
                for _ in 0..self.selected()? {
                    if let Some(file) = h.next_file(handle)? {
                        search.record = Some(file);
                    }
                }
            }
            let file = search
                .record
                .as_ref()
                .ok_or("Delete filename remained unwritten after failed search")?;
            h.delete_file(&file.name)?;
            h.close_files(search.handle)?;
            self.enumerate(f, h, r)?;
            self.disable_selection_actions();
            self.lists[0].clear_selection()?;
        }
        Ok(())
    }
}
impl Secondary {
    pub fn save_browser(&self) -> Option<&SaveBrowser> {
        self.save_browser.as_ref()
    }
    pub fn construct_save_browser(
        &mut self,
        f: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(11)?;
        let result = (|| {
            self.save_browser = Some(SaveBrowser::begin(&mut self.builder)?);
            let p = self.save_browser.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_save_browser(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .show(f, h, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_save_browser(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .hide(&mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_save_browser(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .reset()
    }
    pub fn save_browser_event(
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
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .event(f, h, &mut self.group, r, code, key, value);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn save_browser_select_row(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        row: usize,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .select_row(f, h, r, row);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn save_browser_delete_reply(
        &mut self,
        f: &mut Fonts,
        h: &mut impl Host,
        r: &RuntimeResources,
        choice: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .save_browser
            .as_mut()
            .ok_or("Save browser absent")?
            .delete_reply(f, h, r, choice);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "save_browser_construction_tests.rs"]
mod tests;

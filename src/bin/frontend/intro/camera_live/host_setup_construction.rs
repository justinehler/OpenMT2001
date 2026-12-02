//! Network host/scenario setup with retained lists, inputs and linked triggers.
use super::super::super::{
    case_zero_text::trunc, property_child::Caption, visual_construction::ImageRef,
};
use super::super::{
    frontend_controls::{Scroll, ScrollResources},
    frontend_selectable_list::SelectableList,
    frontend_toggle::Toggle,
};
use super::typed_panel::{InputControl, RetainedText};
use super::*;
pub struct Resources<'a> {
    pub regions: [&'a str; values::HOST_SETUP_REGIONS],
    pub captions: [u32; 7],
    /// Empty, initial counter and supplied sample literals from resource owner.
    pub literals: [Vec<u8>; 3],
    pub action_captions: [u32; 2],
    pub spin_images: [[ImageRef; 4]; 2],
    pub toggle_regions: [&'a str; 3],
    pub toggle_images: [u32; 2],
    pub label_regions: [&'a str; 3],
    pub label_captions: [u32; 3],
    pub cup_regions: [&'a str; 3],
    pub scroll: ScrollResources,
}
pub struct Label {
    pub id: super::super::super::ui_graph::WidgetId,
    pub source_key: u32,
    pub text: RetainedText,
}
pub struct HostSetup {
    pub owner: PanelOwner,
    pub bounds: [[f32; 4]; values::HOST_SETUP_REGIONS],
    pub embedded: [RetainedText; values::HOST_SETUP_TEXTS],
    pub cups: [[f32; 4]; 3],
    pub actions: Vec<Box<Action>>,
    pub input: Option<Box<InputControl>>,
    pub lists: Vec<Box<SelectableList>>,
    pub scrolls: Vec<Box<Scroll>>,
    pub toggles: Vec<Box<Toggle>>,
    pub labels: Vec<Box<Label>>,
    pub cleared: [Option<u32>; 2],
    pub changed: Option<u8>,
    pub map_count: Option<u32>,
    pub selected_map: Option<i32>,
    pub selected_value: Option<u32>,
    pub map_files:
        Box<[[Option<u8>; values::HOST_SETUP_FILE_COLUMNS]; values::HOST_SETUP_FILE_ROWS]>,
    started: bool,
}
impl HostSetup {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Frontend(2), values::HOST_SETUP_SPAN, None)?,
            bounds: [[0.; 4]; values::HOST_SETUP_REGIONS],
            embedded: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            cups: [[0.; 4]; 3],
            actions: Vec::new(),
            input: None,
            lists: Vec::new(),
            scrolls: Vec::new(),
            toggles: Vec::new(),
            labels: Vec::new(),
            cleared: [None; 2],
            changed: None,
            map_count: None,
            selected_map: None,
            selected_value: None,
            map_files: Box::new(
                [[None; values::HOST_SETUP_FILE_COLUMNS]; values::HOST_SETUP_FILE_ROWS],
            ),
            started: false,
        })
    }
    fn configure(
        &mut self,
        index: usize,
        bounds: [f32; 4],
        font: u32,
        fonts: &mut Fonts,
        caption: &Caption,
    ) -> Result<(), String> {
        let text = &mut self.embedded[index];
        text.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        text.text.extent440900(bounds)?;
        text.text.set_font(fonts, font)?;
        text.clear()?;
        text.text.line_mode = 1;
        text.append_caption(fonts, caption)
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Host setup layout cannot replay".into());
        }
        self.started = true;
        for index in 0..=values::HOST_SETUP_FIRST_LIST_REGION {
            self.bounds[index] = typed_panel::named(builder, self.owner.id, r.regions[index])?;
        }
        self.bounds[14] = typed_panel::named(builder, self.owner.id, r.regions[14])?;
        for index in values::HOST_SETUP_FIRST_LIST_REGION + 1..values::HOST_SETUP_REGIONS {
            self.bounds[index] = typed_panel::named(builder, self.owner.id, r.regions[index])?;
        }
        for index in 0..values::HOST_SETUP_INITIAL_REGIONS.len() {
            let caption = if index < 6 {
                Caption::Id(r.captions[index])
            } else if index == 7 {
                Caption::Bytes(r.literals[1].clone())
            } else {
                Caption::Bytes(r.literals[0].clone())
            };
            let mut bounds = self.bounds[values::HOST_SETUP_INITIAL_REGIONS[index]];
            if index == 9 {
                bounds[2] -= values::HOST_SETUP_DETAIL_INSET;
            }
            self.configure(
                index,
                bounds,
                values::HOST_SETUP_INITIAL_FONTS[index],
                fonts,
                &caption,
            )?;
            if index == 8 {
                for target in values::HOST_SETUP_COLOR_TEXTS {
                    let t = &mut self.embedded[target].text;
                    t.colors[..t.group.count as usize].fill(values::SESSION_CAPTION_COLOR);
                }
            }
        }
        for (key, &region) in values::HOST_SETUP_ACTION_REGIONS.iter().enumerate() {
            self.owner.child(key as u32);
            self.actions
                .push(Box::new(Action::new(values::HOST_SETUP_ACTION_RGB[key])));
            let visual = &mut self.actions.last_mut().unwrap().visual;
            visual.initialize442600(self.bounds[region])?;
            visual.scalars.insert(0x13c, values::FRONTEND_ACTION_MODE);
            visual.caption_identifier442960(fonts, r.action_captions[key])?;
            visual.caption.extent440900(self.bounds[region])?;
            visual
                .caption
                .set_font(fonts, values::HOST_SETUP_LABEL_FONT)?;
            visual.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        self.configure(
            10,
            self.bounds[15],
            values::HOST_SETUP_LABEL_FONT,
            fonts,
            &Caption::Bytes(r.literals[2].clone()),
        )?;
        for (index, &region) in values::HOST_SETUP_SPIN_REGIONS.iter().enumerate() {
            let key = self.actions.len();
            self.owner.child(key as u32);
            self.actions.push(Box::new(Action::new([0; 3])));
            let visual = &mut self.actions.last_mut().unwrap().visual;
            visual.initialize442600(self.bounds[region])?;
            let images = r.spin_images[values::HOST_SETUP_SPIN_VARIANTS[index]];
            for (offset, image) in values::PANEL_VISUAL_STATE_IMAGE_FIELDS
                .into_iter()
                .zip(images)
            {
                visual.images.insert(offset, image);
            }
            visual.images.insert(0x348, images[0]);
            visual.scalars.insert(0x13c, values::FRONTEND_ACTION_MODE);
            visual.caption_literal442a20(fonts, &r.literals[0])?;
            visual.caption.extent440900(self.bounds[region])?;
            visual
                .caption
                .set_font(fonts, values::HOST_SETUP_SPIN_FONT)?;
            visual.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        for action in self
            .actions
            .iter_mut()
            .skip(values::HOST_SETUP_ACTION_REGIONS.len())
        {
            action
                .visual
                .scalars
                .insert(0x13c, values::HOST_SETUP_SPIN_MODE);
        }
        let bounds = self.bounds[values::HOST_SETUP_INPUT_REGION];
        let id = self.owner.input_child(0);
        self.input = Some(Box::new(InputControl::new(id, bounds)));
        let input = self.input.as_mut().unwrap();
        input
            .text
            .text
            .set_font(fonts, values::HOST_SETUP_INPUT_FONT)?;
        input.enabled = 1;
        input.max_width = trunc(f64::from(bounds[2]) - f64::from(bounds[0]))?;
        input.max_length = values::HOST_SETUP_INPUT_LIMIT;
        self.cleared = [Some(0); 2];
        let mut bounds = self.bounds[values::HOST_SETUP_FIRST_LIST_REGION];
        bounds[2] -= r.scroll.metric[0] as f32;
        bounds[3] -= values::HOST_SETUP_FIRST_LIST_SHRINK;
        self.add_list(fonts, bounds, &r.scroll, 0)?;
        self.lists[0].selectable = 1;
        let mut bounds = self.bounds[values::HOST_SETUP_SECOND_LIST_REGION];
        bounds[2] -= r.scroll.metric[0] as f32;
        self.add_list(fonts, bounds, &r.scroll, 1)?;
        for index in 0..values::HOST_SETUP_TOGGLE_KEYS.len() {
            let bounds = typed_panel::named(builder, self.owner.id, r.toggle_regions[index])?;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.toggles.push(Box::new(Toggle::new(
                id,
                values::HOST_SETUP_TOGGLE_KEYS[index],
            )));
            let t = self.toggles.last_mut().unwrap();
            t.initialize(bounds)?;
            t.set_images(r.toggle_images)?;
            let bounds = typed_panel::named(builder, self.owner.id, r.label_regions[index])?;
            let id = self.owner.child(self.owner.panel.children.len() as u32);
            self.labels.push(Box::new(Label {
                id,
                source_key: values::HOST_SETUP_LABEL_KEYS[index],
                text: RetainedText::new(bounds),
            }));
            let text = &mut self.labels.last_mut().unwrap().text;
            text.text.set_font(fonts, values::HOST_SETUP_LABEL_FONT)?;
            text.identifier(fonts, r.label_captions[index])?;
            text.text.colors[..text.text.group.count as usize].fill(0);
            text.text.style440650(
                values::PANEL_LEFT_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        for (index, peers) in values::HOST_SETUP_TOGGLE_PEERS.iter().enumerate() {
            self.toggles[index].peers = peers.map(|peer| Some(self.toggles[peer].id));
        }
        for (index, name) in r.cup_regions.iter().enumerate() {
            self.cups[index] = typed_panel::named(builder, self.owner.id, name)?;
        }
        let mut bounds = self.bounds[2];
        bounds[1] += values::HOST_SETUP_FOOTER_SHIFT;
        bounds[3] += values::HOST_SETUP_FOOTER_SHIFT;
        self.configure(
            11,
            bounds,
            values::HOST_SETUP_LABEL_FONT,
            fonts,
            &Caption::Id(r.captions[6]),
        )?;
        bounds[2] -= r.scroll.metric[0] as f32;
        bounds[1] += values::HOST_SETUP_FOOTER_LIST_SHIFT[0];
        bounds[3] += values::HOST_SETUP_FOOTER_LIST_SHIFT[1];
        self.add_list(fonts, bounds, &r.scroll, 2)?;
        self.lists[2].selectable = 1;
        self.owner.finish_layout(builder)
    }
    fn add_list(
        &mut self,
        fonts: &mut Fonts,
        bounds: [f32; 4],
        resources: &ScrollResources,
        index: usize,
    ) -> Result<(), String> {
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.lists.push(Box::new(SelectableList::new(
            id,
            values::HOST_SETUP_LIST_KEYS[index],
            bounds,
        )));
        let list = self.lists.last_mut().unwrap();
        list.initialize()?;
        if index == 1 {
            list.primary
                .text
                .set_font(fonts, values::HOST_SETUP_LIST_FONT)?;
            list.secondary
                .text
                .set_font(fonts, values::HOST_SETUP_LIST_FONT)?;
        }
        list.primary.text.style440650(
            values::SESSION_DETAIL_STYLES[0],
            values::HOST_SETUP_LIST_INSETS[index],
            values::SESSION_DETAIL_OFFSETS[1],
        );
        list.secondary.text.style440650(
            values::SESSION_DETAIL_STYLES[1],
            values::SESSION_DETAIL_OFFSETS[0],
            values::SESSION_DETAIL_OFFSETS[1],
        );
        list.primary.text.gap = values::FRONTEND_ROW_GAP;
        list.secondary.text.gap = values::FRONTEND_ROW_GAP;
        if index != 1 {
            list.primary
                .text
                .set_font(fonts, values::HOST_SETUP_LIST_FONT)?;
            list.secondary
                .text
                .set_font(fonts, values::HOST_SETUP_LIST_FONT)?;
        }
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.scrolls.push(Box::new(Scroll::new(
            id,
            values::HOST_SETUP_SCROLL_KEYS[index],
            true,
        )));
        let scroll = self.scrolls.last_mut().unwrap();
        scroll.initialize(
            trunc(f64::from(bounds[2]))?,
            trunc(f64::from(bounds[1]))?,
            trunc(f64::from(bounds[3]) - f64::from(bounds[1]))?,
            resources,
        )?;
        list.attach(scroll.id)?;
        scroll.attach(list.id)
    }
}

pub struct Preference {
    pub key: u32,
    pub label: u32,
    pub minimum: u32,
    pub maximum: u32,
    pub initial: u32,
    pub step: u32,
}
pub struct RuntimeResources {
    pub preferences: Vec<Preference>,
    pub space: Vec<u8>,
    pub counter: Vec<u8>,
    pub height_sample: Vec<u8>,
    pub titles: [[u32; 2]; 2],
    pub detail_title: u32,
    pub default_map: Vec<u8>,
    pub map_directory: Vec<u8>,
}
pub struct Level {
    pub handle: u64,
    pub identifier: u32,
    pub title: Caption,
    pub description: Caption,
    pub objective: u32,
}
pub struct MapFile {
    pub name: Vec<u8>,
    pub title: Caption,
}
pub trait Host {
    fn click_sound(&mut self) -> Result<(), String>;
    fn flush_keyboard(&mut self) -> Result<(), String>;
    fn release_other_key(
        &mut self,
        id: super::super::super::ui_graph::WidgetId,
        fonts: &mut Fonts,
    ) -> Result<(), String>;
    fn input_name(&mut self) -> Result<(Vec<u8>, bool), String>;
    fn first_level(&mut self) -> Result<Option<Level>, String>;
    fn next_level(&mut self, handle: u64) -> Result<Option<Level>, String>;
    fn select_level(&mut self, id: u32) -> Result<(), String>;
    fn current_level(&mut self) -> Result<Option<Level>, String>;
    fn mode(&mut self) -> Result<u32, String>;
    fn apply_difficulty(&mut self, value: u32) -> Result<(), String>;
    fn first_map(&mut self, directory: &[u8]) -> Result<Option<MapFile>, String>;
    fn next_map(&mut self) -> Result<Option<MapFile>, String>;
    fn finish_maps(&mut self) -> Result<(), String>;
    fn adopt_map(&mut self, name: &[u8]) -> Result<(), String>;
    fn default_map_missing(&mut self) -> Result<(), String>;
    fn money_text(&mut self, value: i32) -> Result<Vec<u8>, String>;
    fn input_changed(&mut self, text: &[u8]) -> Result<(), String>;
    fn set_parameter(&mut self, value: f32) -> Result<(), String>;
    fn enable_network(&mut self) -> Result<(), String>;
    fn create_host(&mut self, name: &[u8]) -> Result<(), String>;
    fn connect_participant(&mut self) -> Result<(), String>;
    fn enable_timer(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn update_lobby(&mut self) -> Result<(), String>;
    fn save_setup(&mut self, name: &[u8], first: u32, second: u32) -> Result<(), String>;
}
// Event25 has no specialized branch in this panel's source dispatcher.
struct SetupScrollEvents;
impl super::super::frontend_controls::ScrollEvents for SetupScrollEvents {
    fn changed(&mut self, _key: u32, _value: i32) -> Result<(), String> {
        Ok(())
    }
}
impl HostSetup {
    pub fn show(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if !self.owner.begin_show()? {
            return Ok(());
        }
        self.changed = Some(1);
        self.map_count = Some(0);
        for row in self.map_files.iter_mut() {
            row[..values::HOST_SETUP_CLEAR_COLUMNS].fill(Some(0));
        }
        self.selected_map = Some(-1);
        self.selected_value = Some(0);
        let (name, blocked) = host.input_name()?;
        let input = self.input.as_mut().ok_or("Host setup input absent")?;
        input.set_text(fonts, &name, &r.height_sample)?;
        input.node_disabled = u8::from(blocked);
        let first = host
            .first_level()?
            .ok_or("Host setup reaches null first-level dereference")?;
        host.select_level(first.identifier)?;
        let mut level = Some(first);
        while let Some(current) = level {
            level = host.next_level(current.handle)?;
        }
        self.lists[0].clear_with_scroll(Some(&mut self.scrolls[0]))?;
        let first = host
            .first_level()?
            .ok_or("Host setup reaches null first-level dereference")?;
        host.select_level(first.identifier)?;
        let mut level = Some(first);
        let mut row = 0;
        while let Some(current) = level {
            self.lists[0].add_row(
                fonts,
                1,
                &current.title,
                &r.space,
                Some(&mut self.scrolls[0]),
            )?;
            self.lists[0].associate(row, current.identifier as i32)?;
            row += 1;
            level = host.next_level(current.handle)?;
        }
        self.actions[0].set_disabled(true);
        self.embedded[6].clear()?;
        self.cleared = [Some(0); 2];
        self.embedded[7].clear()?;
        self.embedded[7].append_caption(fonts, &Caption::Bytes(r.counter.clone()))?;
        self.embedded[8].clear()?;
        self.embedded[8].identifier(fonts, r.detail_title)?;
        for (index, toggle) in self.toggles.iter_mut().enumerate() {
            toggle.active = u8::from(index == 0);
        }
        self.lists[1].clear_with_scroll(Some(&mut self.scrolls[1]))?;
        self.embedded[6].clear()?;
        self.embedded[7].clear()?;
        if let Some(event) = self.lists[0].select_row(0)? {
            self.selection(fonts, host, r, event.key, event.row)?;
        }
        let mode = host.mode()?;
        if let Some(titles) = r.titles.get(mode as usize) {
            self.configure(
                0,
                self.bounds[1],
                values::HOST_SETUP_TITLE_FONTS[0],
                fonts,
                &Caption::Id(titles[0]),
            )?;
            self.configure(
                1,
                self.bounds[2],
                values::HOST_SETUP_TITLE_FONTS[1],
                fonts,
                &Caption::Id(titles[1]),
            )?;
        }
        host.apply_difficulty(0)?;
        self.lists[2].clear_with_scroll(Some(&mut self.scrolls[2]))?;
        let mut map = host.first_map(&r.map_directory)?;
        while let Some(current) = map {
            let row = self.map_count.unwrap() as usize;
            if row >= values::HOST_SETUP_FILE_ROWS
                || current.name.len() >= values::HOST_SETUP_FILE_COLUMNS
            {
                return Err("Host setup map enumeration exceeds native storage domain".into());
            }
            self.lists[2].add_row(
                fonts,
                1,
                &current.title,
                &r.space,
                Some(&mut self.scrolls[2]),
            )?;
            for (index, &byte) in current.name.iter().enumerate() {
                self.map_files[row][index] = Some(byte);
            }
            self.map_files[row][current.name.len()] = Some(0);
            self.map_count = Some((row as u32).wrapping_add(1));
            map = host.next_map()?;
        }
        host.finish_maps()?;
        let limit = self.lists[2]
            .primary
            .text
            .group
            .count
            .max(self.lists[2].secondary.text.group.count) as usize;
        let mut found = None;
        for index in 0..limit {
            if self.map_name(index)? == r.default_map {
                found = Some(index);
                break;
            }
        }
        if let Some(index) = found {
            for _ in 0..2 {
                if let Some(event) = self.lists[2].select_row(index)? {
                    self.selection(fonts, host, r, event.key, event.row)?;
                }
            }
            self.lists[2].scroll_to(
                index as i32,
                Some(&mut self.scrolls[2]),
                &mut SetupScrollEvents,
            )?;
        } else {
            host.default_map_missing()?;
            if let Some(event) = self.lists[2].select_row(0)? {
                self.selection(fonts, host, r, event.key, event.row)?;
            }
        }
        let name = self.map_name(self.lists[2].first_selected()?)?;
        host.adopt_map(&name)?;
        self.owner.finish_show();
        Ok(())
    }
    fn map_name(&self, index: usize) -> Result<Vec<u8>, String> {
        let row = self
            .map_files
            .get(index)
            .ok_or("Host map name index outside retained storage")?;
        let mut out = Vec::new();
        for byte in row {
            let byte = byte.ok_or("Host map name reaches uninitialized native tail")?;
            if byte == 0 {
                return Ok(out);
            }
            out.push(byte);
        }
        Err("Host map name lacks retained terminator".into())
    }
    fn display_preference(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        objective: u32,
    ) -> Result<(), String> {
        self.embedded[10].clear()?;
        let index = self.selected_map.ok_or("Host preference index unwritten")?;
        if index == -1 || objective == values::HOST_SETUP_NO_OBJECTIVE {
            return Ok(());
        }
        let preference = r
            .preferences
            .get(index as usize)
            .ok_or("Host preference outside supplied numeric table")?;
        let mut value = self
            .selected_value
            .ok_or("Host preference value unwritten")?;
        if value <= preference.minimum {
            value = preference.minimum;
        }
        if value >= preference.maximum {
            value = preference.maximum;
        }
        self.selected_value = Some(value);
        let text = match preference.key {
            values::HOST_SETUP_NO_OBJECTIVE => r.space.clone(),
            key if values::HOST_SETUP_MONEY_OBJECTIVES.contains(&key) => {
                host.money_text(value as i32)?
            }
            _ => (value as i32).to_string().into_bytes(),
        };
        self.embedded[10].append_caption(fonts, &Caption::Bytes(text))
    }
    fn selection(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        key: u32,
        row: u32,
    ) -> Result<(), String> {
        match key {
            0 => {
                host.select_level(self.lists[0].row_value(row as i32)? as u32)?;
                let level = host
                    .current_level()?
                    .ok_or("Host selection reaches null current level")?;
                self.lists[1].clear_with_scroll(Some(&mut self.scrolls[1]))?;
                self.lists[1].add_row(
                    fonts,
                    1,
                    &level.description,
                    &r.space,
                    Some(&mut self.scrolls[1]),
                )?;
                for index in 0..values::HOST_SETUP_PREFERENCES {
                    let preference = r
                        .preferences
                        .get(index)
                        .ok_or("Host setup numeric preference entry absent")?;
                    if preference.key == level.objective {
                        self.selected_map = Some(index as i32);
                        break;
                    }
                }
                self.embedded[4].clear()?;
                self.embedded[10].clear()?;
                let index = self
                    .selected_map
                    .ok_or("Host preference selection unwritten")?;
                if index != -1 {
                    let preference = r
                        .preferences
                        .get(index as usize)
                        .ok_or("Host preference table entry absent")?;
                    self.embedded[4].identifier(fonts, preference.label)?;
                    self.selected_value = Some(preference.initial);
                    self.display_preference(fonts, host, r, level.objective)?;
                }
                for action in self.actions.iter_mut().skip(2) {
                    action.visual.scalars.insert(
                        0x1c,
                        u32::from(level.objective != values::HOST_SETUP_NO_OBJECTIVE),
                    );
                }
                self.actions[0].set_disabled(false);
                self.embedded[8].clear()?;
                self.embedded[8].append_caption(fonts, &level.title)?;
                self.lists[1].scroll_to(0, Some(&mut self.scrolls[1]), &mut SetupScrollEvents)?;
            }
            1 => {
                let name = self.map_name(self.lists[2].first_selected()?)?;
                host.adopt_map(&name)?;
            }
            _ => {}
        }
        Ok(())
    }
    pub fn hide(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        if self.owner.begin_hide()? {
            if let Some(old) = group.key_target {
                let input = self.input.as_mut().ok_or("Host input absent")?;
                if old == input.id {
                    host.flush_keyboard()?;
                    input.release(fonts)?;
                } else {
                    host.release_other_key(old, fonts)?;
                }
            }
            group.key_target = None;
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
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        group: &mut PointerGroup,
        code: u32,
        key: u32,
        row: u32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            22 => host.input_changed(&self.input.as_ref().ok_or("Host input absent")?.buffer)?,
            28 => self.selection(fonts, host, r, key, row)?,
            36 => {
                for (index, &action) in values::HOST_SETUP_TOGGLE_KEYS.iter().enumerate() {
                    if key == action {
                        host.apply_difficulty(index as u32)?;
                    }
                }
            }
            12 => match key {
                0 => {
                    if host.current_level()?.is_none() {
                        return Ok(());
                    }
                    let name = self
                        .input
                        .as_ref()
                        .ok_or("Host input absent")?
                        .buffer
                        .clone();
                    host.input_changed(&name)?;
                    if name.first().copied().unwrap_or(0) == 0 {
                        return Ok(());
                    }
                    host.set_parameter(
                        self.selected_value
                            .ok_or("Host parameter value unwritten")?
                            as f32,
                    )?;
                    if host.mode()? == 0 {
                        host.enable_network()?;
                        host.create_host(&name)?;
                        host.connect_participant()?;
                        host.enable_timer()?;
                    }
                    self.hide(fonts, host, group)?;
                    host.present(PanelId::Frontend(3))?;
                    host.update_lobby()?;
                    host.save_setup(
                        &name,
                        self.cleared[0].ok_or("Host first setup word unwritten")?,
                        self.cleared[1].ok_or("Host second setup word unwritten")?,
                    )?;
                }
                1 => {
                    self.hide(fonts, host, group)?;
                    let mode = host.mode()?;
                    host.present(PanelId::Frontend(if mode == 0 {
                        values::HOST_SETUP_BACK_PANELS[0]
                    } else {
                        values::HOST_SETUP_BACK_PANELS[1]
                    }))?;
                }
                2 | 3 => {
                    let index = self.selected_map.ok_or("Host preference index unwritten")?;
                    if index == -1 {
                        return Ok(());
                    }
                    let p = r
                        .preferences
                        .get(index as usize)
                        .ok_or("Host preference entry absent")?;
                    let v = self
                        .selected_value
                        .ok_or("Host preference value unwritten")?;
                    self.selected_value = Some(if key == 2 {
                        v.wrapping_sub(p.step)
                    } else {
                        v.wrapping_add(p.step)
                    });
                    let objective = host
                        .current_level()?
                        .ok_or("Host preference current level absent")?
                        .objective;
                    self.display_preference(fonts, host, r, objective)?;
                }
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
}
impl Secondary {
    pub fn host_setup(&self) -> Option<&HostSetup> {
        self.host_setup.as_ref()
    }
    pub fn construct_host_setup(
        &mut self,
        fonts: &mut Fonts,
        resources: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(2)?;
        let result = (|| {
            self.host_setup = Some(HostSetup::begin(&mut self.builder)?);
            let owner = self.host_setup.as_mut().unwrap();
            owner.layout(&mut self.builder, fonts, resources)?;
            Self::register(&mut self.group, &mut owner.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_host_setup(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .host_setup
            .as_mut()
            .ok_or("Host setup absent")?
            .show(fonts, host, r);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_host_setup(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result =
            self.host_setup
                .as_mut()
                .ok_or("Host setup absent")?
                .hide(fonts, host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn host_setup_event(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        r: &RuntimeResources,
        code: u32,
        key: u32,
        row: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self.host_setup.as_mut().ok_or("Host setup absent")?.event(
            fonts,
            host,
            r,
            &mut self.group,
            code,
            key,
            row,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_host_setup(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.host_setup.as_mut().ok_or("Host setup absent")?.reset()
    }
}

struct TriggerEvents<'a, H: Host> {
    before: &'a mut [Box<Toggle>],
    after: &'a mut [Box<Toggle>],
    host: &'a mut H,
}
impl<H: Host> super::super::frontend_toggle::Events for TriggerEvents<'_, H> {
    fn click_sound(&mut self) -> Result<(), String> {
        self.host.click_sound()
    }
    fn clear_peer(&mut self, id: super::super::super::ui_graph::WidgetId) -> Result<(), String> {
        let peer = self
            .before
            .iter_mut()
            .chain(self.after.iter_mut())
            .find(|p| p.id == id)
            .ok_or("Host setup image trigger peer absent")?;
        peer.active = 0;
        Ok(())
    }
    fn message(&mut self, code: u32, key: u32, _detail: u32) -> Result<(), String> {
        if code == values::FRONTEND_TRIGGER_CHANGED {
            for (index, &action) in values::HOST_SETUP_TOGGLE_KEYS.iter().enumerate() {
                if key == action {
                    self.host.apply_difficulty(index as u32)?;
                }
            }
        }
        Ok(())
    }
}
impl Secondary {
    pub fn host_setup_toggle_event(
        &mut self,
        host: &mut impl Host,
        index: usize,
        phase: u32,
        detail: u32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let setup = self.host_setup.as_mut().ok_or("Host setup absent")?;
        setup.owner.require_registered()?;
        if index >= setup.toggles.len() {
            return Err("Host setup trigger index absent".into());
        }
        let (before, tail) = setup.toggles.split_at_mut(index);
        let (current, after) = tail.split_first_mut().unwrap();
        let result = current.event(
            &mut TriggerEvents {
                before,
                after,
                host,
            },
            phase,
            detail,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
#[path = "host_setup_construction_tests.rs"]
mod tests;

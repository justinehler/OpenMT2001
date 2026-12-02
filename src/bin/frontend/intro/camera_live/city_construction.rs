//! Typed C40d080 construction. Nodes own real Text/Visual/list/indicator
//! subobjects; construction never decodes an assumed initialized Cells graph.
use super::{
    clock_construction::{Input, assign_images},
    typed_panel::*,
    *,
};
use crate::intro::camera_live::visual_construction::Visual;

fn resolve(builder: &mut Builder, name: &[u8], required: bool) -> Result<[f32; 4], String> {
    let model = builder
        .resources
        .models
        .get_mut(&PanelId::C)
        .ok_or("City bound model absent")?;
    let part = model.find(Some(name))?;
    let frame = model
        .frame_count()
        .checked_sub(1)
        .ok_or("City model has no frames")? as usize;
    match model.region(part, frame)? {
        Some(bounds) => Ok(bounds),
        None if !required => Ok([0.; 4]),
        None => Err("City required title payload absent".into()),
    }
}

pub struct Style {
    pub name: String,
    pub colors: [u32; 4],
}
pub struct Tab {
    pub name: String,
    pub image: usize,
    pub identifier: u32,
    pub publication: usize,
}
pub struct Mode {
    pub image: usize,
    pub identifier: u32,
}
pub struct Resources {
    pub controls: Input,
    pub names: openmt2001::game_data::interface::PanelNames,
    pub lower_region: String,
    pub dimensions: BTreeMap<usize, [u32; 2]>,
    pub styles: [Style; values::CITY_BACKINGS],
    pub tabs: [Tab; 4],
    pub title_color: u32,
    pub category_labels: [u32; 4],
    pub city_modes: [Mode; 4],
}
impl Resources {
    fn size(&self, image: usize) -> Result<[i32; 2], String> {
        let [w, h] = *self
            .dimensions
            .get(&image)
            .ok_or("City image dimensions absent")?;
        Ok([
            i32::try_from(w).map_err(|_| "City width outside signed domain")?,
            i32::try_from(h).map_err(|_| "City height outside signed domain")?,
        ])
    }
}
pub struct Backing {
    pub bounds: [f32; 4],
    pub colors: [u32; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Report,
    Selection,
}
pub struct Report {
    pub kind: ListKind,
    pub texts: [RetainedText; 3],
    pub indicator: Option<usize>,
    pub selected: Option<i32>,
    pub value: Option<u32>,
    pub selectable: bool,
    pub rows: Vec<Row>,
    pub entries: Vec<usize>,
    pub flags: Vec<Option<u8>>,
    pub slots: Vec<i32>,
    pub markers: Vec<u32>,
    pub states: Vec<u32>,
}
pub struct Row {
    pub primary: Vec<u8>,
    pub secondary: Vec<u8>,
    pub key: Option<u32>,
}
pub struct Indicator {
    pub track: [f32; 4],
    pub position: i32,
    pub extent: f32,
    pub active: bool,
    pub pressed: bool,
    pub center: f32,
    pub report: Option<usize>,
    pub arrows: Vec<usize>,
}
pub enum Child {
    Text(RetainedText),
    Visual(Visual),
    Report(Report),
    Indicator(Indicator),
    Entry {
        content: u32,
        detail: u32,
        choice: i32,
        phase_two: bool,
    },
}
pub struct Node {
    pub id: WidgetId,
    pub key: u32,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub bounds: [f32; 4],
    pub shown: bool,
    pub disabled: bool,
    pub child: Child,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Up,
    Down,
    Caption,
    PollIndicator,
    PollReport,
    PollCaption,
    PollSummary,
    Description(usize),
    Selection(usize),
    Scroll(usize),
    Tab(usize),
    Page(usize),
    Title,
    People,
    PeriodPrevious,
    PeriodNext,
    PeriodCaption,
    Finance,
    FinanceScroll,
    CategoryPrevious,
    CategoryNext,
    CategoryCaption,
    CategoryHeading,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Born,
    Prefix,
    Complete,
    Failed,
}
pub struct City {
    pub owner: PanelOwner,
    pub backings: Vec<Backing>,
    pub nodes: Vec<Box<Node>>,
    pub roles: BTreeMap<Role, usize>,
    pub main: Option<[f32; 4]>,
    pub scroll_width: Option<f32>,
    pub next_key: u32,
    pub stage: Stage,
    pub tab_publications: BTreeMap<usize, WidgetId>,
    pub page_publications: Vec<WidgetId>,
    pub category: u32,
    pub lifecycle: Lifecycle,
    pub reset_done: bool,
    pub retained_selection: Option<usize>,
}
impl City {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::C, 0xb68, None)?,
            backings: Vec::new(),
            nodes: Vec::new(),
            roles: BTreeMap::new(),
            main: None,
            scroll_width: None,
            next_key: 0,
            stage: Stage::Born,
            tab_publications: BTreeMap::new(),
            page_publications: Vec::new(),
            category: 0,
            lifecycle: Lifecycle::static_birth(),
            reset_done: false,
            retained_selection: None,
        })
    }
    fn allocate(
        &mut self,
        key: u32,
        parent: Option<usize>,
        bounds: [f32; 4],
        child: Child,
    ) -> usize {
        let slot = self.nodes.len();
        let id = WidgetId {
            panel: PanelId::C,
            kind: WidgetKind::LocatorChild(slot as u32),
        };
        self.nodes.push(Box::new(Node {
            id,
            key,
            parent,
            children: Vec::new(),
            bounds,
            shown: true,
            disabled: false,
            child,
        }));
        if let Some(parent) = parent {
            self.nodes[parent].children.push(slot);
        } else {
            self.owner.panel.children.push(id);
            self.owner.events.push(ConstructionEvent::Child(key));
        }
        slot
    }
    fn visual(
        &mut self,
        bounds: [f32; 4],
        parent: Option<usize>,
        key: u32,
    ) -> Result<usize, String> {
        let id = self.allocate(key, parent, bounds, Child::Visual(Visual::normal_fields()));
        self.visual_mut(id)?.initialize442600(bounds)?;
        Ok(id)
    }
    fn visual_mut(&mut self, id: usize) -> Result<&mut Visual, String> {
        match &mut self.nodes.get_mut(id).ok_or("City node absent")?.child {
            Child::Visual(v) => Ok(v),
            _ => Err("City child is not a Visual".into()),
        }
    }
    fn text_mut(&mut self, id: usize) -> Result<&mut RetainedText, String> {
        match &mut self.nodes.get_mut(id).ok_or("City node absent")?.child {
            Child::Text(t) => Ok(t),
            _ => Err("City child is not a Text".into()),
        }
    }
    fn report_mut(&mut self, id: usize) -> Result<&mut Report, String> {
        match &mut self.nodes.get_mut(id).ok_or("City node absent")?.child {
            Child::Report(t) => Ok(t),
            _ => Err("City child is not a report".into()),
        }
    }
    fn indicator_mut(&mut self, id: usize) -> Result<&mut Indicator, String> {
        match &mut self.nodes.get_mut(id).ok_or("City node absent")?.child {
            Child::Indicator(t) => Ok(t),
            _ => Err("City child is not an indicator".into()),
        }
    }
    fn make_visual(
        &mut self,
        bounds: [f32; 4],
        images: [Option<usize>; 4],
        input: &Resources,
    ) -> Result<usize, String> {
        let id = self.visual(bounds, None, self.next_key)?;
        self.next_key += 1;
        let visual = self.visual_mut(id)?;
        assign_images(visual, &input.controls.images, images)?;
        visual.scalars.insert(0x13c, values::CITY_CONTROL_MODE);
        Ok(id)
    }
    fn make_text(&mut self, bounds: [f32; 4]) -> Result<usize, String> {
        let id = self.allocate(
            self.next_key,
            None,
            bounds,
            Child::Text(RetainedText::new([0.; 4])),
        );
        self.text_mut(id)?.text.extent440900(bounds)?;
        self.next_key += 1;
        Ok(id)
    }
    fn make_report(
        &mut self,
        bounds: [f32; 4],
        kind: ListKind,
        fonts: &mut Fonts,
    ) -> Result<usize, String> {
        let id = self.allocate(
            self.next_key,
            None,
            bounds,
            Child::Report(Report {
                kind,
                texts: std::array::from_fn(|_| RetainedText::new([0.; 4])),
                indicator: None,
                selected: None,
                value: None,
                selectable: false,
                rows: Vec::new(),
                entries: Vec::new(),
                flags: Vec::new(),
                slots: Vec::new(),
                markers: Vec::new(),
                states: Vec::new(),
            }),
        );
        let report = self.report_mut(id)?;
        for text in &mut report.texts {
            text.text.extent440900(bounds)?;
        }
        report.texts[0].clear()?;
        report.texts[1].clear()?;
        report.selected = Some(-1);
        report.value = Some(0);
        self.next_key += 1;
        self.configure_report(id, fonts)?;
        Ok(id)
    }
    fn configure_report(&mut self, id: usize, fonts: &mut Fonts) -> Result<(), String> {
        let r = self.report_mut(id)?;
        r.texts[0]
            .text
            .style440650(values::CITY_PRIMARY_STYLE, 0, values::CITY_LIST_INSET);
        r.texts[0].text.inset = 1;
        r.texts[0].align(fonts)?;
        r.texts[1].text.style440650(
            values::CITY_SECONDARY_STYLE,
            values::CITY_LIST_INSET,
            values::CITY_LIST_INSET,
        );
        for text in &mut r.texts[..2] {
            text.text.gap = values::CITY_LIST_GAP;
            text.text.set_font(fonts, values::CITY_FONT)?;
        }
        Ok(())
    }
    fn make_indicator(
        &mut self,
        x: i32,
        y: i32,
        height: i32,
        input: &Resources,
    ) -> Result<usize, String> {
        let [w, h] = input.size(values::CITY_ARROW_SIZE_IMAGE)?;
        let pad = values::CITY_INDICATOR_MARGIN;
        let track = [
            x as f32,
            y.wrapping_add(h).wrapping_add(pad) as f32,
            x.wrapping_add(w) as f32,
            y.wrapping_sub(h).wrapping_add(height).wrapping_sub(pad) as f32,
        ];
        let id = self.allocate(
            self.next_key,
            None,
            track,
            Child::Indicator(Indicator {
                track,
                position: 0,
                extent: values::CITY_INDICATOR_EXTENT,
                active: true,
                pressed: false,
                center: 0.,
                report: None,
                arrows: Vec::new(),
            }),
        );
        for (key, top) in [y, y.wrapping_add(height).wrapping_sub(h)]
            .into_iter()
            .enumerate()
        {
            let arrow = self.visual(
                [
                    x as f32,
                    top as f32,
                    x.wrapping_add(w) as f32,
                    top.wrapping_add(h) as f32,
                ],
                Some(id),
                key as u32,
            )?;
            self.indicator_mut(id)?.arrows.push(arrow);
            let visual = self.visual_mut(arrow)?;
            visual.scalars.insert(0x13c, values::CITY_SELECTOR_MODE);
            assign_images(
                visual,
                &input.controls.images,
                values::CITY_INDICATOR_IMAGES[key],
            )?;
        }
        let length = track[3] - track[1];
        if length < values::CITY_INDICATOR_MINIMUM {
            let grow = (values::CITY_INDICATOR_MINIMUM - length) * values::CITY_HALF;
            self.nodes[id].bounds[1] -= grow;
            self.nodes[id].bounds[3] += grow;
            let bounds = self.nodes[id].bounds;
            self.indicator_mut(id)?.track = bounds;
        }
        self.next_key += 1;
        Ok(id)
    }
    fn attach(&mut self, report: usize, indicator: usize, reciprocal: bool) -> Result<(), String> {
        self.indicator_mut(indicator)?.report = Some(report);
        if reciprocal {
            self.report_mut(report)?.indicator = Some(indicator);
        }
        Ok(())
    }
    pub fn layout_prefix(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.stage != Stage::Born {
            return Err("City prefix cannot replay".into());
        }
        let result = self.prefix_inner(builder, input, fonts);
        self.stage = if result.is_ok() {
            Stage::Prefix
        } else {
            Stage::Failed
        };
        result
    }
    fn prefix_inner(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        for style in &input.styles {
            self.backings.push(Backing {
                bounds: named(builder, PanelId::C, &style.name)?,
                colors: style.colors,
            });
        }
        let up = self.make_visual(
            resolve(builder, &input.names.previous, false)?,
            values::CITY_UP_IMAGES,
            input,
        )?;
        self.roles.insert(Role::Up, up);
        let down = self.make_visual(
            resolve(builder, &input.names.next, false)?,
            values::CITY_DOWN_IMAGES,
            input,
        )?;
        self.roles.insert(Role::Down, down);
        self.scroll_width = Some(input.size(values::CITY_ARROW_SIZE_IMAGE)?[0] as f32);
        let first = resolve(builder, &input.names.title_first, true)?;
        let second = resolve(builder, &input.names.title_second, true)?;
        let caption = self.make_text([
            first[0] + values::CITY_TITLE_INSET,
            first[1],
            first[2] + values::CITY_TITLE_INSET,
            second[3],
        ])?;
        self.roles.insert(Role::Caption, caption);
        let text = self.text_mut(caption)?;
        text.text
            .literal441770_unaligned(fonts, &input.controls.empty, &mut text.x)?;
        text.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        text.text.set_font(fonts, values::CITY_TITLE_FONT)?;
        let main = resolve(builder, &input.names.window, false)?;
        self.main = Some(main);
        let margin = values::CITY_LIST_MARGIN;
        let indicator = self.make_indicator(
            (main[2] - self.scroll_width.unwrap()) as i32,
            (main[1] + margin) as i32,
            (main[3] - main[0] - margin) as i32,
            input,
        )?;
        self.roles.insert(Role::PollIndicator, indicator);
        self.indicator_mut(indicator)?.extent = 0.;
        let report = self.make_report(
            [main[0], main[1] + margin, main[2], main[3]],
            ListKind::Report,
            fonts,
        )?;
        self.roles.insert(Role::PollReport, report);
        let caption = self.make_text([
            main[0],
            main[1] + values::CITY_HEADER_TOP,
            main[2],
            main[1] + values::CITY_HEADER_BOTTOM,
        ])?;
        self.roles.insert(Role::PollCaption, caption);
        let text = self.text_mut(caption)?;
        text.text.set_font(fonts, values::CITY_FONT)?;
        text.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        text.text
            .literal441770_unaligned(fonts, &input.controls.empty, &mut text.x)?;
        let summary = self.make_report(
            [
                main[0],
                input.size(values::CITY_DIVIDER_IMAGE)?[1] as f32
                    + main[1]
                    + values::CITY_HEADER_TOP,
                main[2],
                main[1] + margin - values::CITY_HEADER_GAP,
            ],
            ListKind::Report,
            fonts,
        )?;
        self.roles.insert(Role::PollSummary, summary);
        self.attach(report, indicator, true)
    }
}

impl City {
    pub fn finish(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.stage != Stage::Prefix {
            return Err("City completion requires its unreplayed prefix".into());
        }
        let result = self
            .tail_inner(builder, input, fonts)
            .and_then(|()| self.owner.finish_layout(builder));
        self.stage = if result.is_ok() {
            Stage::Complete
        } else {
            Stage::Failed
        };
        result
    }
    fn fifth_image(&mut self, node: usize, image: usize, input: &Resources) -> Result<(), String> {
        let image = *input
            .controls
            .images
            .get(&image)
            .ok_or("City fifth image absent")?;
        self.visual_mut(node)?.images.insert(0x310, image);
        Ok(())
    }
    fn identifier(
        &mut self,
        node: usize,
        font: u32,
        style: u32,
        identifier: u32,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let text = self.text_mut(node)?;
        text.text.set_font(fonts, font)?;
        text.text.style440650(
            style,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        text.identifier(fonts, identifier)
    }
    fn tail_inner(
        &mut self,
        builder: &mut Builder,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let main = self.main.ok_or("City main region absent")?;
        let width = (main[2] - (main[0] + values::CITY_DESCRIPTION_WIDTH_INSET)) as i32 as f32;
        for i in 0..values::CITY_DESCRIPTION_COUNT {
            let top = (main[1] + values::CITY_DESCRIPTION_Y[i]) as i32 as f32;
            let left = main[0] + values::CITY_DESCRIPTION_LEFT;
            let text = self.make_text([
                left,
                top,
                left + width,
                top + values::CITY_DESCRIPTION_HEIGHT[i % 2],
            ])?;
            self.roles.insert(Role::Description(i), text);
            if i % 2 != 0 {
                self.text_mut(text)?.text.gap = values::CITY_LIST_GAP;
            }
            self.identifier(
                text,
                if i % 2 == 0 { values::CITY_FONT } else { 0 },
                values::CITY_PRIMARY_STYLE,
                values::CITY_DESCRIPTION_TEXT[i],
                fonts,
            )?;
        }
        let scroll = self.scroll_width.ok_or("City scrollbar width absent")?;
        // The first two helpers intentionally use bottom-70 as a HEIGHT;
        // later helpers use bottom-top-5. Preserve that source distinction.
        for list in 0..5 {
            let top = main[1] + values::CITY_SELECTION_TOP;
            let right = main[2]
                - scroll
                - if list < 2 {
                    values::CITY_SELECTION_GUTTER
                } else {
                    0.
                };
            let bottom = if list < 2 {
                top + main[3] - values::CITY_SELECTION_BOTTOM
            } else {
                main[3] - values::CITY_SELECTION_END
            };
            let report =
                self.make_report([main[0], top, right, bottom], ListKind::Selection, fonts)?;
            self.roles.insert(Role::Selection(list), report);
            if list < 2 {
                self.report_mut(report)?.selectable = true;
            }
            let y = main[1] + values::CITY_SELECTION_SCROLL_TOP;
            let indicator = self.make_indicator(
                (main[2] - scroll) as i32,
                y as i32,
                (main[3] - y) as i32,
                input,
            )?;
            self.roles.insert(Role::Scroll(list), indicator);
            // The final helper binds only the indicator->list direction.
            self.attach(report, indicator, list != 4)?;
            self.report_mut(report)?.selectable = true;
        }
        for (i, tab) in input.tabs.iter().enumerate() {
            let bounds = named(builder, PanelId::C, &tab.name)?;
            let id = self.make_visual(bounds, values::CITY_TAB_IMAGES, input)?;
            self.roles.insert(Role::Tab(i), id);
            self.tab_publications
                .insert(tab.publication, self.nodes[id].id);
            self.fifth_image(id, values::CITY_TAB_FIFTH, input)?;
            let image = *input
                .controls
                .images
                .get(&tab.image)
                .ok_or("City tab contour image absent")?;
            let v = self.visual_mut(id)?;
            v.icon_bounds = [
                bounds[0],
                bounds[1],
                bounds[2],
                bounds[3],
                values::CITY_HALF,
            ];
            v.images.insert(0x32c, image);
            v.scalars.remove(&0x32c);
            v.scalars.insert(0x338, 1);
            v.scalars.insert(0x38, 0);
            v.scalars.insert(0x34, tab.identifier);
        }
        let [spacing_width, spacing_height] = input.size(values::CITY_PAGE_SPACING)?;
        let [button_width, button_height] = input.size(values::CITY_PAGE_DIMENSION)?;
        let mut x = (main[0] + values::CITY_PAGE_X) as i32;
        let y = ((main[1] + values::CITY_PAGE_Y) as i32).wrapping_add(1) as f32;
        for i in 0..6 {
            let left = x.wrapping_add(1) as f32;
            let id = self.make_visual(
                [
                    left,
                    y,
                    (f64::from(left) + f64::from(button_width) * values::CITY_PAGE_SCALE) as f32,
                    (f64::from(y) + f64::from(button_height) * values::CITY_PAGE_SCALE) as f32,
                ],
                values::CITY_PAGE_IMAGES,
                input,
            )?;
            self.roles.insert(Role::Page(i), id);
            self.page_publications.push(self.nodes[id].id);
            self.fifth_image(id, values::CITY_PAGE_FIFTH, input)?;
            self.visual_mut(id)?.scalars.insert(0x338, 1);
            x = x.wrapping_add(spacing_width);
        }
        let top = main[1] + spacing_height.wrapping_add(values::CITY_SHARED_TITLE_GAP) as f32;
        let title = self.make_text([
            main[0],
            top,
            main[2],
            top + values::CITY_SHARED_TITLE_HEIGHT,
        ])?;
        self.roles.insert(Role::Title, title);
        let text = self.text_mut(title)?;
        text.clear()?;
        text.text.set_font(fonts, values::CITY_FONT)?;
        text.text.background_color = input.title_color;
        text.text.background = 1;
        text.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        let people = self.make_report(
            [
                main[0],
                main[1] + values::CITY_SELECTION_BOTTOM,
                main[2],
                main[3] - values::CITY_SELECTION_END,
            ],
            ListKind::Report,
            fonts,
        )?;
        self.roles.insert(Role::People, people);
        let [aw, ah] = input.size(values::CITY_PERIOD_ARROW_IMAGE)?;
        let aw = aw as f32;
        let ah = ah as f32;
        let top = main[1] + values::CITY_PERIOD_TOP;
        let left = self.make_visual(
            [main[0] + aw, top, main[0] + aw + aw, top + ah],
            values::CITY_LEFT_IMAGES,
            input,
        )?;
        self.roles.insert(Role::PeriodPrevious, left);
        let right = self.make_visual(
            [main[2] - aw - aw - aw, top, main[2] - aw - aw, top + ah],
            values::CITY_RIGHT_IMAGES,
            input,
        )?;
        self.roles.insert(Role::PeriodNext, right);
        let period = self.make_text([main[0] + aw, top, main[2] - aw - aw, top + ah])?;
        self.roles.insert(Role::PeriodCaption, period);
        self.identifier(
            period,
            values::CITY_FONT,
            values::CITY_PERIOD_STYLE,
            values::CITY_PERIOD_INITIAL,
            fonts,
        )?;
        let top = (main[1] + values::CITY_FINANCE_TOP) as i32 as f32;
        let finance = self.make_report(
            [
                main[0],
                top,
                main[2] - scroll,
                main[3] - values::CITY_INDICATOR_MARGIN as f32,
            ],
            ListKind::Report,
            fonts,
        )?;
        self.roles.insert(Role::Finance, finance);
        self.nodes[finance].shown = false;
        let indicator = self.make_indicator(
            (main[2] - scroll) as i32,
            top as i32,
            (main[3] - top) as i32,
            input,
        )?;
        self.roles.insert(Role::FinanceScroll, indicator);
        self.attach(finance, indicator, true)?;
        self.set_indicator(indicator, false)?;
        self.report_mut(finance)?.selectable = true;
        let lower = named(builder, PanelId::C, &input.lower_region)?;
        let top = lower[1] + values::CITY_LOWER_TOP;
        let left = self.make_visual(
            [lower[0], top, lower[0] + aw, top + ah],
            values::CITY_LEFT_IMAGES,
            input,
        )?;
        self.roles.insert(Role::CategoryPrevious, left);
        self.nodes[left].shown = false;
        let right = self.make_visual(
            [lower[2] - aw, top, lower[2], top + ah],
            values::CITY_RIGHT_IMAGES,
            input,
        )?;
        self.roles.insert(Role::CategoryNext, right);
        self.nodes[right].shown = false;
        let caption =
            self.make_text([lower[0], top, lower[2], lower[3] + values::CITY_LOWER_TOP])?;
        self.roles.insert(Role::CategoryCaption, caption);
        self.identifier(
            caption,
            values::CITY_FONT,
            values::CITY_PERIOD_STYLE,
            values::CITY_PERIOD_INITIAL,
            fonts,
        )?;
        self.category = 0;
        self.text_mut(caption)?.clear()?;
        let category_label = input.category_labels[self.category as usize];
        self.text_mut(caption)?.identifier(fonts, category_label)?;
        let title = self.make_text([
            lower[0],
            lower[1] + values::CITY_LOWER_HEADING_SHIFT,
            lower[2],
            lower[3] + values::CITY_LOWER_HEADING_SHIFT,
        ])?;
        self.roles.insert(Role::CategoryHeading, title);
        // This source helper appends the identifier before selecting its style/font.
        self.text_mut(title)?
            .identifier(fonts, values::CITY_LOWER_HEADING)?;
        let text = self.text_mut(title)?;
        text.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        text.text.set_font(fonts, values::CITY_FONT)
    }
    fn set_indicator(&mut self, id: usize, active: bool) -> Result<(), String> {
        self.indicator_mut(id)?.active = active;
        self.nodes[id].shown = active;
        let report = self.indicator_mut(id)?.report;
        if let Some(report) = report {
            let r = self.report_mut(report)?;
            let extent = (r.texts[0].text.group.count as i32)
                .max(r.texts[1].text.group.count as i32)
                .wrapping_sub(r.texts[0].text.visible as i32)
                .wrapping_add(1);
            self.indicator_mut(id)?.extent = extent as f32;
        }
        let mut extent = self.indicator_mut(id)?.extent;
        if active && extent <= 0. {
            extent = 0.;
            self.indicator_mut(id)?.extent = extent;
        }
        let disabled = !active || extent == 0.;
        self.nodes[id].disabled = disabled;
        let children = self.nodes[id].children.clone();
        for child in children {
            self.nodes[child].disabled = disabled;
            let visual = self.visual_mut(child)?;
            visual.scalars.insert(0x333, u32::from(disabled));
            if disabled {
                visual.scalars.insert(0x335, 0);
            }
        }
        Ok(())
    }
}

impl Primary {
    pub fn construct_city(
        &mut self,
        resources: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.city.is_some() || self.phase == Phase::Failed {
            return Err("City construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .ok_or("D must register first")?
            .links
            .len();
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::C) {
            return Err("City requires Primary registration slot 14".into());
        }
        let result = (|| {
            self.city = Some(City::begin(&mut self.builder)?);
            let c = self.city.as_mut().unwrap();
            c.layout_prefix(&mut self.builder, resources, fonts)?;
            c.finish(&mut self.builder, resources, fonts)?;
            let mut c = self.city.take().unwrap();
            let result = self.register_panel(&mut c.owner);
            self.city = Some(c);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn city(&self) -> Option<&City> {
        self.city.as_ref()
    }
}

/// Fields whose first normal writers belong to40ce40. Poll retention is
/// separately born in the static panel and survives subsequent reset calls.
pub struct Lifecycle {
    pub tab: u32,
    pub city_page: u32,
    pub business_page: u32,
    pub player_page: u32,
    pub finance_page: u32,
    pub field460: u32,
    pub poll_guard: u32,
    pub enabled: bool,
    pub inhibit: u32,
    pub business_index: u32,
    pub commodity_index: u32,
    pub poll_phase: u32,
    pub poll_capture: u32,
    pub poll_latch: u8,
}
impl Lifecycle {
    fn static_birth() -> Self {
        Self {
            tab: 0,
            city_page: 0,
            business_page: 0,
            player_page: 0,
            finance_page: 0,
            field460: 0,
            poll_guard: 0,
            enabled: false,
            inhibit: 0,
            business_index: 0,
            commodity_index: 0,
            poll_phase: 0,
            poll_capture: 0,
            poll_latch: 0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebuild {
    Selectors,
    PollPanel,
    PollRows,
    MarkerColors,
    Prestige,
    Properties,
}
/// Formatted columns are supplied by the world/language owner. They are
/// transferred into the SAME retained Texts, never a replacement visible panel.
#[derive(Default)]
pub struct Refresh {
    pub lists: Vec<(Role, Vec<Row>)>,
    pub captions: Vec<(Role, Vec<u8>)>,
}
pub trait Host {
    fn invalidate_cache(&mut self) -> Result<(), String>;
    fn rebuild_roster(&mut self) -> Result<(), String>;
    fn human_enabled(&mut self) -> Result<bool, String>;
    fn rebuild(&mut self, operation: Rebuild) -> Result<Refresh, String>;
    fn poll_category(&mut self) -> Result<Option<u32>, String>;
    fn marker_mode(
        &mut self,
        enabled: u8,
        overlay: Option<u32>,
        sun: Option<u32>,
    ) -> Result<(), String>;
    fn restore_selection(&mut self, selected: Option<usize>) -> Result<(), String>;
    fn clear_report_selection(&mut self) -> Result<(), String>;
    fn publish_poll_business(&mut self) -> Result<(), String>;
    fn clear_indices(&mut self) -> Result<(), String>;
    /// Actual411860 prelude/finite world effects, including synchronous
    /// indicator25 notifications. Unsupported adapters must return an error.
    fn message(&mut self, event: u32, key: u32, value: u32) -> Result<Refresh, String>;
}
/// Input commands remain explicit handoffs until the containing dispatcher
/// joins the source page/finance/poll handlers. Returning one never applies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SelectPage(u32),
    SelectTab(u32),
    StepCategory(bool),
    SelectBusiness { row: u32, value: Option<u32> },
    SelectCommodity { row: u32, value: Option<u32> },
}
impl City {
    fn admitted(&self) -> Result<(), String> {
        if self.stage != Stage::Complete {
            return Err("City requires its healthy completed layout".into());
        }
        self.owner.require_registered()
    }
    fn node_for(&self, role: Role) -> Result<usize, String> {
        self.roles
            .get(&role)
            .copied()
            .ok_or("City role absent".into())
    }
    fn show_role(&mut self, role: Role, shown: bool) -> Result<(), String> {
        let node = self.node_for(role)?;
        self.nodes[node].shown = shown;
        Ok(())
    }
    fn toggle(&mut self, role: Role, value: bool) -> Result<(), String> {
        let node = self.node_for(role)?;
        self.visual_mut(node)?
            .scalars
            .insert(0x336, u32::from(value));
        Ok(())
    }
    fn clear_report(&mut self, role: Role) -> Result<(), String> {
        let node = self.node_for(role)?;
        let report = self.report_mut(node)?;
        report.texts[0].clear()?;
        report.texts[1].clear()?;
        report.rows.clear();
        report.flags.fill(Some(0));
        report.slots.fill(-1);
        report.markers.fill(0);
        report.states.fill(0);
        let entries = report.entries.clone();
        report.selected = Some(-1);
        report.value = Some(0);
        let indicator = report.indicator;
        for id in entries {
            self.nodes[id].shown = false;
            if let Child::Entry {
                content,
                detail,
                choice,
                ..
            } = &mut self.nodes[id].child
            {
                *content = 0;
                *detail = 0;
                *choice = -1;
            }
        }
        if let Some(indicator) = indicator {
            self.indicator_mut(indicator)?.extent = 0.;
        }
        Ok(())
    }
    fn reset_buttons(&mut self, input: &Resources) -> Result<(), String> {
        for i in 0..6 {
            let role = Role::Page(i);
            let node = self.node_for(role)?;
            self.nodes[node].shown = false;
            self.toggle(role, false)?;
            let v = self.visual_mut(node)?;
            v.scalars.insert(0x333, 0);
            assign_images(v, &input.controls.images, values::CITY_PAGE_IMAGES)?;
            self.fifth_image(node, values::CITY_PAGE_FIFTH, input)?;
        }
        Ok(())
    }
    fn prepare(&mut self, host: &mut impl Host) -> Result<(), String> {
        self.show_role(Role::Selection(4), false)?;
        let indicator = self.node_for(Role::Scroll(4))?;
        self.set_indicator(indicator, false)?;
        self.show_role(Role::Finance, false)?;
        let indicator = self.node_for(Role::FinanceScroll)?;
        self.set_indicator(indicator, false)?;
        self.show_role(Role::People, false)?;
        for role in [Role::PollReport, Role::PollSummary] {
            self.clear_report(role)?;
            self.show_role(role, false)?;
        }
        for role in [
            Role::PeriodPrevious,
            Role::PeriodNext,
            Role::CategoryPrevious,
            Role::CategoryNext,
        ] {
            self.show_role(role, false)?;
        }
        let indicator = self.node_for(Role::PollIndicator)?;
        self.set_indicator(indicator, false)?;
        self.show_role(Role::Up, false)?;
        self.show_role(Role::Down, false)?;
        for i in 0..4 {
            self.show_role(Role::Selection(i), false)?;
            let indicator = self.node_for(Role::Scroll(i))?;
            self.set_indicator(indicator, false)?;
        }
        host.marker_mode(0, None, None)?;
        host.clear_indices()
    }
    fn initial_page(
        &mut self,
        host: &mut impl Host,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.prepare(host)?;
        self.reset_buttons(input)?;
        let title = self.node_for(Role::Title)?;
        self.text_mut(title)?.clear()?;
        self.lifecycle.city_page = 0;
        for (i, mode) in input.city_modes.iter().enumerate() {
            let id = self.node_for(Role::Page(i))?;
            self.nodes[id].shown = true;
            let b = self.nodes[id].bounds;
            let factor = values::CITY_CONTOUR_INSET;
            let image = *input
                .controls
                .images
                .get(&mode.image)
                .ok_or("City page contour image absent")?;
            let v = self.visual_mut(id)?;
            v.icon_bounds = [
                (f64::from(b[0]) * (1. + factor)) as f32,
                (f64::from(b[1]) * (1. + factor)) as f32,
                (f64::from(b[2]) * (1. - factor)) as f32,
                (f64::from(b[3]) * (1. - factor)) as f32,
                values::CITY_HALF,
            ];
            v.images.insert(0x32c, image);
            v.scalars.remove(&0x32c);
            v.scalars.insert(0x38, 0);
            v.scalars.insert(0x34, mode.identifier);
        }
        self.category = 0;
        let caption = self.node_for(Role::CategoryCaption)?;
        self.text_mut(caption)?.clear()?;
        self.text_mut(caption)?
            .identifier(fonts, input.category_labels[0])?;
        self.text_mut(title)?
            .identifier(fonts, values::CITY_INITIAL_PAGE_CAPTION)?;
        host.marker_mode(1, Some(values::CITY_INITIAL_OVERLAY), Some(0))?;
        self.show_role(Role::CategoryPrevious, true)?;
        self.show_role(Role::CategoryNext, true)?;
        let text = self.text_mut(title)?;
        text.text.colors[..text.text.group.count as usize].fill(values::CITY_TITLE_MARKER);
        self.toggle(Role::Page(0), true)?;
        self.show_role(Role::People, false)
    }
    pub fn reset(
        &mut self,
        host: &mut impl Host,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.admitted()?;
        let result = self.reset_inner(host, input, fonts);
        if result.is_err() {
            self.stage = Stage::Failed;
        } else {
            self.reset_done = true;
        }
        result
    }
    fn reset_inner(
        &mut self,
        host: &mut impl Host,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.category = 0;
        for i in 0..4 {
            self.toggle(Role::Tab(i), false)?;
        }
        self.lifecycle.field460 = values::CITY_NO_INDEX;
        self.lifecycle.enabled = true;
        self.next_key = 0;
        self.lifecycle.poll_guard = values::CITY_NO_INDEX;
        let indicator = self.node_for(Role::PollIndicator)?;
        self.set_indicator(indicator, false)?;
        for role in [Role::Up, Role::Down, Role::PollReport] {
            self.show_role(role, false)?;
        }
        self.lifecycle.inhibit = 0;
        host.marker_mode(1, None, None)?;
        for role in [
            Role::PeriodPrevious,
            Role::PeriodNext,
            Role::PeriodCaption,
            Role::CategoryCaption,
        ] {
            self.show_role(role, false)?;
        }
        for i in 0..values::CITY_DESCRIPTION_COUNT {
            self.show_role(Role::Description(i), false)?;
        }
        self.lifecycle.business_index = values::CITY_NO_INDEX;
        self.lifecycle.commodity_index = values::CITY_NO_INDEX;
        for i in 0..3 {
            self.show_role(Role::Selection(i), false)?;
            let indicator = self.node_for(Role::Scroll(i))?;
            self.set_indicator(indicator, false)?;
        }
        let property = self.node_for(Role::Scroll(3))?;
        self.set_indicator(property, false)?;
        self.set_indicator(property, false)?;
        self.show_role(Role::Selection(4), false)?;
        let owned = self.node_for(Role::Scroll(4))?;
        self.set_indicator(owned, false)?;
        self.lifecycle.finance_page = 1;
        self.reset_buttons(input)?;
        self.lifecycle.city_page = 0;
        self.lifecycle.business_page = 0;
        self.lifecycle.player_page = 0;
        self.lifecycle.tab = 0;
        //410ee0(0): reset_contents before the first select_subpage(0).
        self.prepare(host)?;
        self.reset_buttons(input)?;
        let caption = self.node_for(Role::Caption)?;
        self.text_mut(caption)?.clear()?;
        self.text_mut(caption)?
            .identifier(fonts, values::CITY_INITIAL_TAB_CAPTION)?;
        self.initial_page(host, input, fonts)?;
        //40ce40 calls select_subpage a second time after select_tab returns.
        self.initial_page(host, input, fonts)?;
        self.toggle(Role::Tab(0), true)?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    fn ensure_entries(&mut self, report: usize) -> Result<(), String> {
        let (requested, old, pitch, scroll) = {
            let r = self.report_mut(report)?;
            (
                r.texts[0]
                    .text
                    .group
                    .count
                    .checked_add(1)
                    .ok_or("City row capacity wraps")? as usize,
                r.entries.len(),
                r.texts[0].text.pitch,
                r.texts[0].text.scroll,
            )
        };
        if requested > i32::MAX as usize {
            return Err("City row capacity leaves signed domain".into());
        }
        let b = self.nodes[report].bounds;
        for row in old..requested {
            let top = (f64::from(pitch.wrapping_mul(row as i32))
                + f64::from(scroll)
                + f64::from(b[1])) as f32;
            let bounds = [b[0], top, b[2], top + values::CITY_ENTRY_HEIGHT];
            let entry = self.allocate(
                0,
                Some(report),
                bounds,
                Child::Entry {
                    content: 0,
                    detail: 0,
                    choice: 0,
                    phase_two: false,
                },
            );
            self.nodes[entry].shown = false;
            //Retain the entry before initializing its nested action Visual.
            self.report_mut(report)?.entries.push(entry);
            let r = self.report_mut(report)?;
            r.flags.push(None);
            r.slots.push(-1);
            r.markers.push(0);
            r.states.push(0);
            let nested = self.visual(bounds, Some(entry), 0)?;
            let v = self.visual_mut(nested)?;
            v.scalars.insert(0x13c, values::CITY_CONTROL_MODE);
            v.scalars.insert(0x2fc, 1);
        }
        Ok(())
    }
    fn apply_refresh(&mut self, update: Refresh, fonts: &mut Fonts) -> Result<(), String> {
        for (role, rows) in update.lists {
            self.clear_report(role)?;
            let node = self.node_for(role)?;
            for row in rows {
                self.ensure_entries(node)?;
                let report = self.report_mut(node)?;
                let before = report.texts[0].text.group.count;
                for (text, raw) in report.texts[..2]
                    .iter_mut()
                    .zip([&row.primary, &row.secondary])
                {
                    text.text.literal441770_unaligned(fonts, raw, &mut text.x)?;
                }
                if report.texts[0].text.group.count != before + 1
                    || report.texts[1].text.group.count != before + 1
                {
                    return Err(
                        "City formatted row requires one aligned row per retained column".into(),
                    );
                }
                let payload = row.key.map_or(-1, |key| key as i32);
                report.rows.push(row);
                self.ensure_entries(node)?;
                self.report_mut(node)?.slots[before as usize] = payload;
            }
        }
        for (role, raw) in update.captions {
            let node = self.node_for(role)?;
            let text = self.text_mut(node)?;
            text.clear()?;
            text.text
                .literal441770_unaligned(fonts, &raw, &mut text.x)?;
        }
        Ok(())
    }
    fn rebuild(
        &mut self,
        host: &mut impl Host,
        what: Rebuild,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let update = host.rebuild(what)?;
        self.apply_refresh(update, fonts)
    }
    pub fn show(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.admitted()?;
        if !self.reset_done {
            return Err("City show requires the containing process reset".into());
        }
        let result = self.show_inner(host, fonts, group);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn show_inner(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        if !self.owner.begin_show()? {
            return Ok(());
        }
        host.invalidate_cache()?;
        self.retained_selection = None;
        host.rebuild_roster()?;
        if !host.human_enabled()? {
            return self.hide_inner(host, group);
        }
        self.rebuild(host, Rebuild::Selectors, fonts)?;
        self.lifecycle.poll_phase = 0;
        self.rebuild(host, Rebuild::PollPanel, fonts)?;
        self.clear_report(Role::PollReport)?;
        self.clear_report(Role::PollSummary)?;
        if self.lifecycle.poll_guard != values::CITY_NO_INDEX {
            if self.lifecycle.poll_latch == 0 {
                self.lifecycle.poll_capture = values::CITY_NO_INDEX;
                if let Some(category) = host.poll_category()? {
                    self.lifecycle.poll_capture = category;
                }
                self.lifecycle.poll_latch = 1;
                self.rebuild(host, Rebuild::MarkerColors, fonts)?;
            }
            self.rebuild(host, Rebuild::PollRows, fonts)?;
        }
        self.rebuild(host, Rebuild::MarkerColors, fonts)?;
        self.rebuild(host, Rebuild::Prestige, fonts)?;
        self.rebuild(host, Rebuild::Properties, fonts)?;
        //Tab3's world-index publication belongs to the actual world adapter.
        if self.lifecycle.tab == 3 {
            host.publish_poll_business()?;
        }
        self.owner.finish_show();
        Ok(())
    }
    fn hide_inner(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            host.restore_selection(self.retained_selection)?;
            host.clear_report_selection()?;
            host.clear_indices()?;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    pub fn hide(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        self.admitted()?;
        let result = self.hide_inner(host, group);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    pub fn action(&self, event: u32, key: u32, row: u32) -> Result<Option<Action>, String> {
        self.admitted()?;
        if !self.reset_done {
            return Err("City input requires process reset".into());
        }
        let key_of = |role| self.node_for(role).map(|id| self.nodes[id].key);
        if event == 28 && self.lifecycle.tab == 2 {
            let (list, action) =
                if self.lifecycle.business_page == 1 && key == key_of(Role::Selection(0))? {
                    (0, false)
                } else if self.lifecycle.business_page == 2 && key == key_of(Role::Selection(1))? {
                    (1, true)
                } else {
                    return Ok(None);
                };
            let Child::Report(report) = &self.nodes[self.node_for(Role::Selection(list))?].child
            else {
                return Err("City selection child subtype".into());
            };
            let value = report.rows.get(row as usize).and_then(|row| row.key);
            return Ok(Some(if action {
                Action::SelectCommodity { row, value }
            } else {
                Action::SelectBusiness { row, value }
            }));
        }
        if event != 12 {
            return Ok(None);
        }
        let page = key_of(Role::Page(0))?;
        if let Some(relative) = key.checked_sub(page).filter(|&r| r < 6) {
            return Ok(Some(Action::SelectPage(relative)));
        }
        for role in [Role::PeriodPrevious, Role::CategoryPrevious] {
            if key == key_of(role)? {
                return Ok(Some(Action::StepCategory(false)));
            }
        }
        for role in [Role::PeriodNext, Role::CategoryNext] {
            if key == key_of(role)? {
                return Ok(Some(Action::StepCategory(true)));
            }
        }
        let tab = key_of(Role::Tab(0))?;
        if let Some(relative) = key.checked_sub(tab).filter(|&r| r < 4) {
            return Ok(Some(Action::SelectTab(relative)));
        }
        Ok(None)
    }
    pub fn message(
        &mut self,
        event: u32,
        key: u32,
        value: u32,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.admitted()?;
        if !self.reset_done {
            return Err("City event requires process reset".into());
        }
        let result = host
            .message(event, key, value)
            .and_then(|update| self.apply_refresh(update, fonts));
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    pub fn phase11(
        &mut self,
        media_blocked: u8,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.admitted()?;
        if self.owner.panel.draw_enabled == 0
            || self.owner.panel.block34c != 0
            || media_blocked != 0
            || self.owner.panel.requested == 0
        {
            return Ok(());
        }
        let result = (|| {
            self.message(11, 0, 0, host, fonts)?;
            let roots = self.owner.panel.children.clone();
            for id in roots {
                let WidgetKind::LocatorChild(slot) = id.kind else {
                    return Err("City root subtype changed".into());
                };
                self.child11(slot as usize, host, fonts)?;
            }
            Ok(())
        })();
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn child11(
        &mut self,
        id: usize,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if !self.nodes[id].shown {
            return Ok(());
        }
        let children = self.nodes[id].children.clone();
        for child in children {
            self.child11(child, host, fonts)?;
        }
        if !self.nodes[id].shown {
            return Ok(());
        }
        match &mut self.nodes[id].child {
            Child::Text(_) | Child::Report(_) | Child::Entry { .. } => {}
            Child::Visual(v) => {
                let pulse = *v
                    .scalars
                    .get(&0x331)
                    .ok_or("City Visual pulse has no writer")?;
                v.scalars.insert(0x332, pulse);
                v.scalars.insert(0x331, 0);
            }
            Child::Indicator(_) => {
                let active = self.indicator_mut(id)?.active;
                self.set_indicator(id, active)?;
                let (position, report) = {
                    let i = self.indicator_mut(id)?;
                    if i.position <= 0 {
                        i.position = 0;
                    }
                    if i.position as f32 >= i.extent {
                        i.position = i.extent as i32;
                    }
                    (i.position, i.report)
                };
                if let Some(report) = report {
                    let r = self.report_mut(report)?;
                    if r.selected != Some(position) {
                        r.texts[0].text.first = position as u32;
                        r.texts[1].text.first = position as u32;
                        r.selected = Some(position);
                    }
                }
                let key = self.nodes[id].key;
                self.message(25, key, position as u32, host, fonts)?;
            }
        }
        Ok(())
    }
}
impl Primary {
    pub fn reset_city(
        &mut self,
        host: &mut impl Host,
        input: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .city
            .as_mut()
            .ok_or("City absent")?
            .reset(host, input, fonts);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn show_city(&mut self, host: &mut impl Host, fonts: &mut Fonts) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.city.as_mut().ok_or("City absent")?.show(
            host,
            fonts,
            self.group.as_mut().ok_or("Primary absent")?,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_city(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .city
            .as_mut()
            .ok_or("City absent")?
            .hide(host, self.group.as_mut().ok_or("Primary absent")?);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}

impl Primary {
    pub fn city_phase11(
        &mut self,
        media_blocked: u8,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .city
            .as_mut()
            .ok_or("City absent")?
            .phase11(media_blocked, host, fonts);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn city_message(
        &mut self,
        event: u32,
        key: u32,
        value: u32,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .city
            .as_mut()
            .ok_or("City absent")?
            .message(event, key, value, host, fonts);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn city_action(&self, event: u32, key: u32, row: u32) -> Result<Option<Action>, String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.city
            .as_ref()
            .ok_or("City absent")?
            .action(event, key, row)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    use crate::ui_text::case_zero_text::fixtures;
    pub(crate) fn resources() -> Resources {
        Resources {
            names: openmt2001::game_data::interface::PanelNames {
                previous: b"REED".to_vec(),
                next: b"RUSH".to_vec(),
                title_first: b"BANK".to_vec(),
                title_second: b"COAST".to_vec(),
                window: b"INLET".to_vec(),
                ..Default::default()
            },
            lower_region: "SEDIMENT".into(),
            controls: Input {
                images: (0..400)
                    .map(|i| {
                        (
                            i,
                            super::super::super::super::visual_construction::ImageRef::Invalid,
                        )
                    })
                    .collect(),
                initial_text: Vec::new(),
                empty: Vec::new(),
            },
            dimensions: (0..400).map(|i| (i, [9, 11])).collect(),
            styles: std::array::from_fn(|i| Style {
                name: format!("QUAY-{i}"),
                colors: [i as u32; 4],
            }),
            tabs: std::array::from_fn(|i| Tab {
                name: format!("SEDGE-{i}"),
                image: i,
                identifier: 30 + i as u32,
                publication: i,
            }),
            title_color: 0x12345678,
            category_labels: [31, 32, 33, 34],
            city_modes: std::array::from_fn(|i| Mode {
                image: i,
                identifier: 40 + i as u32,
            }),
        }
    }
    fn fonts() -> Fonts {
        let mut f = fixtures::fonts();
        let base = f.fonts[&0].clone();
        for i in [values::CITY_FONT, values::CITY_TITLE_FONT] {
            f.fonts.insert(i, base.clone());
        }
        f
    }
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = entry.descriptor {
                let path = format!("invented/marsh-{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(2);
                model.source.panel = entry.id;
                model.source.path = path;
                if entry.id == PanelId::C {
                    for frame in &mut model.frames {
                        for point in frame {
                            point[0] *= 20.;
                            point[1] *= 10.;
                        }
                    }
                    for name in resources().styles.iter().map(|s| s.name.as_str()).chain([
                        "REED", "RUSH", "BANK", "COAST", "INLET", "SEDIMENT", "SEDGE-0", "SEDGE-1",
                        "SEDGE-2", "SEDGE-3",
                    ]) {
                        let mut record = [0; 35];
                        record[..name.len()].copy_from_slice(name.as_bytes());
                        record[33] = 1;
                        model.records35.push(record);
                    }
                }
                models.push(model);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    #[test]
    fn prefix_owns_ordered_reports_and_nested_indicator_arrows() {
        let mut p = primary();
        let mut c = City::begin(&mut p.builder).unwrap();
        c.layout_prefix(&mut p.builder, &resources(), &mut fonts())
            .unwrap();
        assert_eq!(c.owner.descriptor, DescriptorIdentity::Archive(PanelId::C));
        assert_eq!(registration::PRIMARY[14].id, c.owner.id);
        assert_eq!(c.backings.len(), 6);
        assert_eq!(c.owner.panel.children.len(), 7);
        assert_eq!(c.nodes.len(), 9);
        assert_eq!(c.next_key, 7);
        let roles = [
            Role::Up,
            Role::Down,
            Role::Caption,
            Role::PollIndicator,
            Role::PollReport,
            Role::PollCaption,
            Role::PollSummary,
        ];
        assert_eq!(
            roles.map(|role| c.nodes[c.roles[&role]].key),
            [0, 1, 2, 3, 4, 5, 6]
        );
        let indicator = c.roles[&Role::PollIndicator];
        let report = c.roles[&Role::PollReport];
        assert_eq!(c.indicator_mut(indicator).unwrap().arrows.len(), 2);
        assert_eq!(c.report_mut(report).unwrap().indicator, Some(indicator));
        assert_eq!(c.indicator_mut(indicator).unwrap().report, Some(report));
        assert_eq!(
            c.report_mut(report).unwrap().texts[0].text.font,
            values::CITY_FONT
        );
        assert_eq!(c.report_mut(report).unwrap().texts[0].text.inset, 1);
        assert!(!c.owner.layout_complete());
        assert!(p.register_panel(&mut c.owner).is_err());
        assert!(c.owner.show().is_err());
        assert!(
            c.layout_prefix(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
    }
    #[test]
    fn prefix_failure_retains_actual_created_node_and_never_registers() {
        let mut p = primary();
        let mut c = City::begin(&mut p.builder).unwrap();
        let mut r = resources();
        r.controls.images.clear();
        assert!(c.layout_prefix(&mut p.builder, &r, &mut fonts()).is_err());
        assert_eq!(c.nodes.len(), 1);
        assert_eq!(c.backings.len(), 6);
        assert_eq!(c.stage, Stage::Failed);
        assert_eq!(c.owner.panel.children.len(), 1);
        assert!(!c.owner.layout_complete());
        assert!(
            c.layout_prefix(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
    }
    fn frontier(p: &mut Primary, count: usize) {
        let ids = registration::PRIMARY[..count]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>();
        p.group = Some(PointerGroup {
            enabled: 0,
            blocks_input: 0,
            links: Links::synthetic_draw_order(&ids),
            dwell: None,
            selected: None,
            hovered: None,
            key_target: None,
        });
    }
    fn complete() -> (Primary, Fonts) {
        let mut p = primary();
        frontier(&mut p, 14);
        let mut f = fonts();
        p.construct_city(&resources(), &mut f).unwrap();
        (p, f)
    }
    #[test]
    fn tail_constructs_every_child_and_nested_owner_before_exact_registration() {
        let (mut p, mut f) = complete();
        assert_eq!(p.group().unwrap().links.len(), 15);
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::C));
        let c = p.city.as_mut().unwrap();
        assert_eq!(c.stage, Stage::Complete);
        assert_eq!(c.nodes.len(), 60);
        assert_eq!(c.owner.panel.children.len(), 46);
        assert_eq!(c.next_key, 46);
        assert_eq!(
            c.owner
                .panel
                .children
                .iter()
                .map(|id| {
                    let WidgetKind::LocatorChild(slot) = id.kind else {
                        panic!("City child kind");
                    };
                    c.nodes[slot as usize].key
                })
                .collect::<Vec<_>>(),
            (0..46).collect::<Vec<_>>()
        );
        for i in 0..8 {
            let id = c.roles[&Role::Description(i)];
            assert!(c.text_mut(id).unwrap().text.group.count > 0);
        }
        assert_eq!(c.nodes[c.roles[&Role::Tab(0)]].key, 25);
        assert_eq!(c.nodes[c.roles[&Role::Page(0)]].key, 29);
        assert_eq!(c.tab_publications.len(), 4);
        assert_eq!(c.page_publications.len(), 6);
        let owned = c.roles[&Role::Selection(4)];
        let scroll = c.roles[&Role::Scroll(4)];
        assert_eq!(c.report_mut(owned).unwrap().indicator, None);
        assert_eq!(c.indicator_mut(scroll).unwrap().report, Some(owned));
        for i in 0..4 {
            let list = c.roles[&Role::Selection(i)];
            let scroll = c.roles[&Role::Scroll(i)];
            assert_eq!(c.report_mut(list).unwrap().indicator, Some(scroll));
        }
        assert_eq!(c.owner.events.last(), Some(&ConstructionEvent::Registered));
        assert!(c.owner.require_registered().is_ok());
        assert!(c.finish(&mut p.builder, &resources(), &mut f).is_err());
        assert!(p.require_complete().is_err());
    }
    #[test]
    fn containing_city_rejects_skips_and_retains_failed_tail_without_registration() {
        let mut p = primary();
        assert!(p.construct_city(&resources(), &mut fonts()).is_err());
        assert!(p.city().is_none());
        frontier(&mut p, 13);
        assert!(p.construct_city(&resources(), &mut fonts()).is_err());
        assert!(p.city().is_none());
        frontier(&mut p, 14);
        let mut r = resources();
        r.controls.images.remove(&191);
        assert!(p.construct_city(&r, &mut fonts()).is_err());
        assert_eq!(p.phase(), Phase::Failed);
        let c = p.city().unwrap();
        assert_eq!(c.stage, Stage::Failed);
        assert_eq!(c.nodes.len(), 38);
        assert_eq!(c.owner.panel.children.len(), 26);
        assert!(!c.owner.layout_complete());
        assert!(c.owner.require_registered().is_err());
        assert_eq!(p.group().unwrap().links.len(), 14);
        assert!(p.construct_city(&resources(), &mut fonts()).is_err());
    }
    struct World {
        calls: Vec<&'static str>,
        enabled: bool,
        fail: Option<&'static str>,
    }
    impl World {
        fn new() -> Self {
            Self {
                calls: Vec::new(),
                enabled: true,
                fail: None,
            }
        }
        fn call(&mut self, name: &'static str) -> Result<(), String> {
            self.calls.push(name);
            if self.fail == Some(name) {
                Err("invented tide refusal".into())
            } else {
                Ok(())
            }
        }
    }
    impl Host for World {
        fn invalidate_cache(&mut self) -> Result<(), String> {
            self.call("cache")
        }
        fn rebuild_roster(&mut self) -> Result<(), String> {
            self.call("roster")
        }
        fn human_enabled(&mut self) -> Result<bool, String> {
            self.call("human")?;
            Ok(self.enabled)
        }
        fn rebuild(&mut self, what: Rebuild) -> Result<Refresh, String> {
            self.call(match what {
                Rebuild::Selectors => "selectors",
                Rebuild::PollPanel => "poll",
                Rebuild::PollRows => "poll-rows",
                Rebuild::MarkerColors => "colors",
                Rebuild::Prestige => "prestige",
                Rebuild::Properties => "properties",
            })?;
            Ok(match what {
                Rebuild::PollPanel => Refresh {
                    captions: vec![(Role::PollCaption, b"iris".to_vec())],
                    ..Default::default()
                },
                Rebuild::Prestige => Refresh {
                    lists: vec![(
                        Role::Selection(2),
                        vec![Row {
                            primary: b"moss".to_vec(),
                            secondary: b"4".to_vec(),
                            key: Some(77),
                        }],
                    )],
                    ..Default::default()
                },
                _ => Refresh::default(),
            })
        }
        fn poll_category(&mut self) -> Result<Option<u32>, String> {
            self.call("category")?;
            Ok(Some(7))
        }
        fn marker_mode(&mut self, _: u8, _: Option<u32>, _: Option<u32>) -> Result<(), String> {
            self.call("mode")
        }
        fn restore_selection(&mut self, _: Option<usize>) -> Result<(), String> {
            self.call("restore")
        }
        fn clear_report_selection(&mut self) -> Result<(), String> {
            self.call("report-clear")
        }
        fn publish_poll_business(&mut self) -> Result<(), String> {
            self.call("poll-business")
        }
        fn clear_indices(&mut self) -> Result<(), String> {
            self.call("indices")
        }
        fn message(&mut self, event: u32, _: u32, _: u32) -> Result<Refresh, String> {
            self.call(if event == 25 { "scroll" } else { "message" })?;
            Ok(Refresh::default())
        }
    }
    fn glyphs(raw: &[u8]) -> Vec<u8> {
        raw.iter().map(|b| b - 32).collect()
    }
    #[test]
    fn reset_show_hide_preserve_labels_nodes_and_poll_retention_in_source_order() {
        let (mut p, mut f) = complete();
        let mut host = World::new();
        assert!(
            p.city
                .as_mut()
                .unwrap()
                .show(&mut host, &mut f, p.group.as_mut().unwrap())
                .is_err()
        );
        assert!(host.calls.is_empty());
        let identities = p
            .city()
            .unwrap()
            .nodes
            .iter()
            .map(|n| &**n as *const Node)
            .collect::<Vec<_>>();
        p.city.as_mut().unwrap().lifecycle.poll_latch = 1;
        p.city.as_mut().unwrap().lifecycle.poll_capture = 9;
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        let c = p.city.as_mut().unwrap();
        assert_eq!(c.next_key, 0);
        assert_eq!(c.lifecycle.poll_capture, 9);
        assert_eq!(c.lifecycle.poll_latch, 1);
        assert_eq!(c.lifecycle.business_index, u32::MAX);
        assert_eq!(c.lifecycle.finance_page, 1);
        assert!(c.reset_done);
        assert!(c.nodes[c.roles[&Role::Page(0)]].shown);
        assert!(!c.nodes[c.roles[&Role::Description(0)]].shown);
        let caption = c.roles[&Role::Caption];
        assert!(c.text_mut(caption).unwrap().text.group.count > 0);
        host.calls.clear();
        p.show_city(&mut host, &mut f).unwrap();
        assert_eq!(
            host.calls,
            [
                "cache",
                "roster",
                "human",
                "selectors",
                "poll",
                "colors",
                "prestige",
                "properties"
            ]
        );
        let c = p.city.as_mut().unwrap();
        let caption = c.roles[&Role::PollCaption];
        assert_eq!(
            c.text_mut(caption).unwrap().text.group.row(0).unwrap(),
            glyphs(b"iris")
        );
        let list = c.roles[&Role::Selection(2)];
        let entries = c.report_mut(list).unwrap().entries.clone();
        assert_eq!(entries.len(), 2);
        assert_eq!(c.nodes.len(), identities.len() + 4);
        assert_eq!(
            c.nodes[..identities.len()]
                .iter()
                .map(|n| &**n as *const Node)
                .collect::<Vec<_>>(),
            identities
        );
        let calls = host.calls.clone();
        p.show_city(&mut host, &mut f).unwrap();
        assert_eq!(host.calls, calls);
        let selection = p.city().unwrap().owner.panel.children[0];
        p.group.as_mut().unwrap().selected = Some(selection);
        p.hide_city(&mut host).unwrap();
        assert_eq!(p.group().unwrap().selected, None);
        assert_eq!(
            &host.calls[host.calls.len() - 3..],
            ["restore", "report-clear", "indices"]
        );
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        let c = p.city.as_mut().unwrap();
        assert_eq!(c.report_mut(list).unwrap().entries, entries);
        assert_eq!(
            c.text_mut(caption).unwrap().text.group.row(0).unwrap(),
            glyphs(b"iris")
        );
    }
    #[test]
    fn typed_actions_use_retained_keys_and_do_not_claim_page_handler_activation() {
        let (mut p, mut f) = complete();
        let mut host = World::new();
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        let c = p.city.as_mut().unwrap();
        let key = |c: &City, role| c.nodes[c.roles[&role]].key;
        assert_eq!(
            c.action(12, key(c, Role::Page(5)), 0).unwrap(),
            Some(Action::SelectPage(5))
        );
        assert_eq!(
            c.action(12, key(c, Role::Tab(3)), 0).unwrap(),
            Some(Action::SelectTab(3))
        );
        assert_eq!(
            c.action(12, key(c, Role::PeriodPrevious), 0).unwrap(),
            Some(Action::StepCategory(false))
        );
        assert_eq!(c.lifecycle.tab, 0);
        assert_eq!(c.lifecycle.city_page, 0);
        assert_eq!(c.action(11, key(c, Role::Tab(3)), 0).unwrap(), None);
        c.lifecycle.tab = 2;
        c.lifecycle.business_page = 1;
        assert_eq!(
            c.action(28, key(c, Role::Selection(0)), 4).unwrap(),
            Some(Action::SelectBusiness {
                row: 4,
                value: None
            })
        );
    }
    #[test]
    fn phase11_visits_retained_nested_children_and_respects_media_and_panel_gates() {
        let (mut p, mut f) = complete();
        let mut host = World::new();
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        p.show_city(&mut host, &mut f).unwrap();
        host.calls.clear();
        let c = p.city.as_mut().unwrap();
        let tab = c.roles[&Role::Tab(0)];
        c.visual_mut(tab).unwrap().scalars.insert(0x331, 7);
        c.phase11(1, &mut host, &mut f).unwrap();
        assert!(host.calls.is_empty());
        assert_eq!(c.visual_mut(tab).unwrap().scalars[&0x331], 7);
        c.owner.panel.block34c = 1;
        c.phase11(0, &mut host, &mut f).unwrap();
        assert!(host.calls.is_empty());
        c.owner.panel.block34c = 0;
        let indicator = c.roles[&Role::Scroll(2)];
        c.set_indicator(indicator, true).unwrap();
        c.phase11(0, &mut host, &mut f).unwrap();
        assert_eq!(c.visual_mut(tab).unwrap().scalars[&0x331], 0);
        assert_eq!(c.visual_mut(tab).unwrap().scalars[&0x332], 7);
        assert_eq!(host.calls[0], "message");
        assert!(host.calls.contains(&"scroll"));
    }
    #[test]
    fn failed_refresh_and_hide_keep_partial_effects_and_close_containing_replay() {
        let (mut p, mut f) = complete();
        let mut host = World::new();
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        host.fail = Some("prestige");
        assert!(p.show_city(&mut host, &mut f).is_err());
        assert_eq!(p.phase(), Phase::Failed);
        let c = p.city.as_mut().unwrap();
        assert_eq!(c.stage, Stage::Failed);
        assert_eq!(c.owner.panel.requested, 1);
        assert_eq!(c.owner.panel.moving, 1);
        let caption = c.roles[&Role::PollCaption];
        assert_eq!(
            c.text_mut(caption).unwrap().text.group.row(0).unwrap(),
            glyphs(b"iris")
        );
        let calls = host.calls.clone();
        assert!(p.show_city(&mut host, &mut f).is_err());
        assert_eq!(host.calls, calls);
        let (mut p, mut f) = complete();
        let mut host = World::new();
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        p.show_city(&mut host, &mut f).unwrap();
        p.group.as_mut().unwrap().selected = Some(p.city().unwrap().owner.panel.children[0]);
        host.fail = Some("report-clear");
        assert!(p.hide_city(&mut host).is_err());
        assert!(p.group().unwrap().selected.is_some());
        assert_eq!(p.city().unwrap().owner.panel.requested, 0);
        assert_eq!(p.phase(), Phase::Failed);
    }
    #[test]
    fn containing_phase11_failure_preserves_unvisited_pulses_and_forbids_replay() {
        let (mut p, mut f) = complete();
        let mut host = World::new();
        p.reset_city(&mut host, &resources(), &mut f).unwrap();
        p.show_city(&mut host, &mut f).unwrap();
        let c = p.city.as_mut().unwrap();
        let tab = c.roles[&Role::Tab(0)];
        c.visual_mut(tab).unwrap().scalars.insert(0x331, 12);
        host.fail = Some("message");
        assert!(p.city_phase11(0, &mut host, &mut f).is_err());
        assert_eq!(p.phase(), Phase::Failed);
        assert_eq!(
            p.city.as_mut().unwrap().visual_mut(tab).unwrap().scalars[&0x331],
            12
        );
        let calls = host.calls.clone();
        assert!(p.city_phase11(0, &mut host, &mut f).is_err());
        assert_eq!(host.calls, calls);
        assert!(p.city_action(12, 29, 0).is_err());
    }
}

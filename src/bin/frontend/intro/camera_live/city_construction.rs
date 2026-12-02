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
pub struct Resources {
    pub controls: Input,
    pub names: openmt2001::game_data::interface::PanelNames,
    pub lower_region: String,
    pub dimensions: BTreeMap<usize, [u32; 2]>,
    pub styles: [Style; values::CITY_BACKINGS],
    pub tabs: [Tab; 4],
    pub title_color: u32,
    pub category_labels: [u32; 4],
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
        r.texts[0].text.line_mode = 1;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    use crate::ui_text::case_zero_text::fixtures;
    fn resources() -> Resources {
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
}

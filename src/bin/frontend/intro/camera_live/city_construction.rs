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
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Born,
    Prefix,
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
            let grow = (values::CITY_INDICATOR_MINIMUM - length) * 0.5;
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
                    for name in resources()
                        .styles
                        .iter()
                        .map(|s| s.name.as_str())
                        .chain(["REED", "RUSH", "BANK", "COAST", "INLET"])
                    {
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
}

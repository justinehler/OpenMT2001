//! Typed BAP Reports panel, distinct from A's selected-business child.
//! Embedded Texts are retained independently of allocated Visual children.
use super::{typed_panel::*, *};
use crate::intro::camera_live::visual_construction::{ImageRef, Visual};

pub struct Resources {
    pub region_names: [String; 66],
    pub empty: Vec<u8>,
    pub hours: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructionPhase {
    Bound,
    Headers,
    Controls,
    Complete,
    Failed,
}
pub struct BusinessReports {
    pub owner: PanelOwner,
    pub regions: Vec<[f32; 4]>,
    pub cells: [RetainedText; 64],
    pub phase: ConstructionPhase,
    pub cleared: Vec<usize>,
    pub rows: Vec<Box<Row>>,
    pub dropdown: Option<Box<Dropdown>>,
    pub product: Option<u32>,
    pub columns: Option<[u32; 3]>,
    pub cached_building: Option<u32>,
}
impl BusinessReports {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::B, values::REPORT_OWNER_SPAN, None)?,
            regions: Vec::new(),
            cells: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            phase: ConstructionPhase::Bound,
            cleared: Vec::new(),
            rows: Vec::new(),
            dropdown: None,
            product: None,
            columns: None,
            cached_building: None,
        })
    }
    pub fn construct_headers(
        &mut self,
        builder: &mut Builder,
        r: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Bound {
            return Err("Reports headers cannot replay".into());
        }
        self.phase = ConstructionPhase::Failed;
        for name in &r.region_names {
            self.regions.push(named(builder, PanelId::B, name)?);
        }
        for index in (0..self.cells.len()).rev() {
            self.cells[index].clear()?;
            self.cleared.push(index);
        }
        for [slot, region, style, inset, caption] in values::REPORT_HEADERS {
            let t = &mut self.cells[slot as usize];
            t.text.style440650(style, inset as i32, 0);
            t.text.extent440900(self.regions[region as usize])?;
            t.text.set_font(fonts, values::REPORT_TEXT_FONT)?;
            t.clear()?;
            t.text.line_mode = 1;
            match caption {
                0 => t.text.literal441770_unaligned(fonts, &r.empty, &mut t.x)?,
                1 => t.text.literal441770_unaligned(fonts, &r.hours, &mut t.x)?,
                id => t.identifier(fonts, id)?,
            }
        }
        self.phase = ConstructionPhase::Headers;
        Ok(())
    }
}

pub struct ControlResources {
    pub images: BTreeMap<usize, ImageRef>,
    pub default_caption: Vec<u8>,
}
pub struct Row {
    pub slot: u32,
    pub id: WidgetId,
    pub bounds: [f32; 4],
    pub visual: Visual,
    pub shown: u8,
}
pub struct Dropdown {
    pub id: WidgetId,
    pub child_id: WidgetId,
    pub bounds: [f32; 4],
    pub primary: RetainedText,
    pub secondary: RetainedText,
    pub secondary_depth: f32,
    pub child: Box<Visual>,
    pub values: Vec<u32>,
    pub chosen: usize,
    pub hover: i32,
    pub open: u8,
    pub locked: u8,
    pub shown: u8,
}
impl BusinessReports {
    fn row(
        &mut self,
        slot: u32,
        bounds: [f32; 4],
        images: [Option<usize>; 4],
        caption: Option<u32>,
        resources: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let id = self.owner.child(slot);
        self.rows.push(Box::new(Row {
            slot,
            id,
            bounds,
            visual: Visual::normal_fields(),
            shown: 1,
        }));
        let row = self.rows.last_mut().unwrap();
        row.visual.initialize442600(bounds)?;
        super::clock_construction::assign_images(&mut row.visual, &r.images, images)?;
        row.visual
            .scalars
            .insert(0x13c, values::REPORT_CONTROL_MODE);
        if let Some(id) = caption {
            row.visual.caption_identifier442960(fonts, id)?;
        } else {
            row.visual.caption_literal442a20(fonts, &resources.empty)?;
        }
        row.visual.caption.extent440900(bounds)?;
        row.visual
            .caption
            .set_font(fonts, values::REPORT_TEXT_FONT)?;
        row.visual.caption.style440650(
            values::REPORT_CONTROL_CAPTION_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        Ok(())
    }
    pub fn construct_controls(
        &mut self,
        resources: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Headers {
            return Err("Reports controls require embedded headers".into());
        }
        self.phase = ConstructionPhase::Failed;
        for [slot, region, normal, pressed, disabled, hover, caption] in
            values::REPORT_INITIAL_BUTTONS
        {
            let images =
                [normal, pressed, disabled, hover].map(|i| (i != u32::MAX).then_some(i as usize));
            self.row(
                slot,
                self.regions[region as usize],
                images,
                (caption != 0).then_some(caption),
                resources,
                r,
                fonts,
            )?;
        }
        // The column's left parts precede all of its right parts in the model;
        // allocations interleave each row's pair in source constructor order.
        for (column, &first_region) in values::REPORT_DETAIL_REGION_STARTS.iter().enumerate() {
            for product in 0..6 {
                for side in 0..2 {
                    let slot =
                        values::REPORT_DETAIL_SLOT_STARTS[column] + (product * 2 + side) as u32;
                    let bounds = self.regions[first_region + product + side * 6];
                    self.row(
                        slot,
                        bounds,
                        values::REPORT_DETAIL_IMAGES[side].map(|i| (i >= 0).then_some(i as usize)),
                        None,
                        resources,
                        r,
                        fonts,
                    )?;
                }
            }
        }
        for row in self
            .rows
            .iter_mut()
            .filter(|r| r.slot >= values::REPORT_DETAIL_SLOT_STARTS[0])
        {
            row.visual.scalars.insert(0x333, 1);
            row.visual.scalars.insert(0x335, 0);
        }
        for row in self
            .rows
            .iter_mut()
            .filter(|r| r.slot >= values::REPORT_DETAIL_SLOT_STARTS[0])
        {
            row.visual.scalars.insert(0x13c, values::REPORT_DETAIL_MODE);
            row.visual.scalars.insert(0x333, 1);
            row.visual.scalars.insert(0x335, 0);
        }
        let backing = self.regions[1];
        let list = self.regions[15];
        let mut delta = openmt2001::x87::Sum::from_f32(list[3]).map_err(str::to_owned)?;
        delta.add_f32(-list[1]).map_err(str::to_owned)?;
        delta
            .mul_f32(values::REPORT_ROW_FRACTION)
            .map_err(str::to_owned)?;
        for product in (0..6).rev() {
            let y = |index: i32| -> Result<f32, String> {
                let mut d = delta;
                d.mul(openmt2001::x87::Sum::from_i32(index));
                d.add_f32(list[1]).map_err(str::to_owned)?;
                Ok(d.to_f32())
            };
            let bounds = [backing[0], y(product)?, backing[2], y(product + 1)?];
            let slot = values::REPORT_HIGHLIGHT_SLOT + product as u32;
            self.rows.push(Box::new(Row {
                slot,
                id: self.owner.child(slot),
                bounds,
                visual: Visual::normal_fields(),
                shown: 1,
            }));
            let row = self.rows.last_mut().unwrap();
            row.visual.initialize442600(bounds)?;
            row.visual
                .scalars
                .insert(0x13c, values::REPORT_HIGHLIGHT_MODE);
        }
        let id = WidgetId {
            panel: PanelId::B,
            kind: WidgetKind::PrimaryComposite(0),
        };
        self.owner.panel.children.push(id);
        self.owner.events.push(ConstructionEvent::Child(0));
        let bounds = self.regions[6];
        self.dropdown = Some(Box::new(Dropdown {
            id,
            child_id: WidgetId {
                panel: PanelId::B,
                kind: WidgetKind::PrimaryCompositeChild(0),
            },
            bounds,
            primary: RetainedText::new([0.; 4]),
            secondary: RetainedText::new([0.; 4]),
            secondary_depth: values::REPORT_DROPDOWN_DEPTH,
            child: Box::new(Visual::normal_fields()),
            values: Vec::new(),
            chosen: 0,
            hover: 0,
            open: 0,
            locked: 0,
            shown: 1,
        }));
        let d = self.dropdown.as_mut().unwrap();
        d.child.initialize442600(bounds)?;
        d.secondary.text.line_mode = 0;
        d.secondary.text.set_font(fonts, 0)?;
        d.primary.text.visible = 1;
        d.primary.text.extent440900(self.regions[3])?;
        d.primary.clear()?;
        d.primary
            .text
            .literal441770_unaligned(fonts, &r.default_caption, &mut d.primary.x)?;
        super::clock_construction::assign_images(
            &mut d.child,
            &r.images,
            values::REPORT_DROPDOWN_STYLE.map(|i| (i >= 0).then_some(i as usize)),
        )?;
        d.primary.clear()?;
        d.secondary.clear()?;
        d.values.clear();
        d.chosen = 0;
        d.shown = 0;
        self.phase = ConstructionPhase::Controls;
        Ok(())
    }
}

impl BusinessReports {
    pub fn finish(&mut self, builder: &mut Builder) -> Result<(), String> {
        if self.phase != ConstructionPhase::Controls {
            return Err("Reports finish requires completed controls".into());
        }
        self.phase = ConstructionPhase::Failed;
        self.product = Some(0);
        self.columns = Some([0; 3]);
        self.owner.finish_layout(builder)?;
        self.phase = ConstructionPhase::Complete;
        Ok(())
    }
}
impl Primary {
    pub fn business_reports(&self) -> Option<&BusinessReports> {
        self.business_reports.as_ref()
    }
    pub fn construct_business_reports(
        &mut self,
        r: &Resources,
        c: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.business_reports.is_some() || self.phase == Phase::Failed {
            return Err("Business reports construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .map(|g| g.links.len())
            .ok_or("Reports require earlier Primary owners")?;
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::B) {
            return Err("Reports require Primary registration slot 6".into());
        }
        self.phase = Phase::ConstructingBusinessReports;
        let result = (|| {
            self.business_reports = Some(BusinessReports::begin(&mut self.builder)?);
            let b = self.business_reports.as_mut().unwrap();
            b.construct_headers(&mut self.builder, r, fonts)?;
            b.construct_controls(r, c, fonts)?;
            b.finish(&mut self.builder)?;
            let mut b = self.business_reports.take().unwrap();
            let result = self.register_panel(&mut b.owner);
            self.business_reports = Some(b);
            result
        })();
        self.phase = if result.is_ok() {
            Phase::AwaitingCards
        } else {
            Phase::Failed
        };
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for e in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = e.descriptor {
                let path = format!("authored/report_{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut m = primitive::model(4);
                if e.id == PanelId::B {
                    for i in 0..66 {
                        let first = m.frames[0].len();
                        let l = 11. + i as f32 * 4.;
                        let top = 17. + i as f32 * 5.;
                        for frame in &mut m.frames {
                            frame.extend([
                                [l, -top - 100., 2.],
                                [l + 200., -top - 100., 2.],
                                [l, -top, 2.],
                            ]);
                        }
                        let part = m.parts.len();
                        m.parts
                            .push(crate::intro::camera_live::panel_models::CpuPart {
                                header: m.parts[0].header,
                                indices: vec![first, first + 1, first + 2],
                            });
                        let name = format!("ZONE_{i}");
                        let mut record = [0; 35];
                        record[..name.len()].copy_from_slice(name.as_bytes());
                        record[33] = part as u8;
                        m.records35.push(record);
                    }
                }
                m.source.panel = e.id;
                m.source.path = path;
                models.push(m);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn resources() -> Resources {
        Resources {
            region_names: std::array::from_fn(|i| format!("ZONE_{i}")),
            empty: Vec::new(),
            hours: b"47 beats".to_vec(),
        }
    }
    fn fonts() -> Fonts {
        let mut f = crate::ui_text::case_zero_text::fixtures::fonts();
        f.fonts
            .insert(values::REPORT_TEXT_FONT, f.fonts[&0].clone());
        f
    }
    #[test]
    fn descriptor_retains_sixty_four_embedded_texts_and_reverse_clear_order() {
        let mut p = primary();
        let mut b = BusinessReports::begin(&mut p.builder).unwrap();
        let before = b
            .cells
            .iter()
            .map(|t| t as *const RetainedText)
            .collect::<Vec<_>>();
        b.construct_headers(&mut p.builder, &resources(), &mut fonts())
            .unwrap();
        assert_eq!(b.owner.descriptor, DescriptorIdentity::Archive(PanelId::B));
        assert_eq!(b.regions.len(), 66);
        assert_eq!(b.cleared, (0..64).rev().collect::<Vec<_>>());
        assert!(b.owner.panel.children.is_empty());
        assert!(!b.owner.layout_complete());
        assert!(p.register_panel(&mut b.owner).is_err());
        assert!(p.require_complete().is_err());
        assert_eq!(
            before,
            b.cells
                .iter()
                .map(|t| t as *const RetainedText)
                .collect::<Vec<_>>()
        );
        assert!(b.cells[4].text.group.count > 0);
        assert_eq!(b.cells[4].text.font, values::REPORT_TEXT_FONT);
        assert!(
            b.construct_headers(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
    }
    #[test]
    fn header_failure_retains_reached_embedded_writes_and_closes_replay() {
        let mut p = primary();
        let mut b = BusinessReports::begin(&mut p.builder).unwrap();
        let mut f = fonts();
        f.fonts.remove(&values::REPORT_TEXT_FONT);
        assert!(
            b.construct_headers(&mut p.builder, &resources(), &mut f)
                .is_err()
        );
        assert_eq!(b.phase, ConstructionPhase::Failed);
        assert_eq!(b.cleared.len(), 64);
        assert!(!b.owner.layout_complete());
        assert_eq!(b.cells[1].text.font, values::REPORT_TEXT_FONT);
        assert!(
            b.construct_headers(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
    }
    fn control_resources() -> ControlResources {
        ControlResources {
            images: (0..200).map(|i| (i, ImageRef::Invalid)).collect(),
            default_caption: b"Mica".to_vec(),
        }
    }
    fn controls() -> (Primary, BusinessReports, Fonts, Resources, ControlResources) {
        let mut p = primary();
        let mut b = BusinessReports::begin(&mut p.builder).unwrap();
        let r = resources();
        let c = control_resources();
        let mut f = fonts();
        b.construct_headers(&mut p.builder, &r, &mut f).unwrap();
        b.construct_controls(&r, &c, &mut f).unwrap();
        (p, b, f, r, c)
    }
    #[test]
    fn controls_follow_sparse_source_keys_and_descending_highlight_order() {
        let (_, b, _, _, _) = controls();
        let expected = [0, 1, 8, 9]
            .into_iter()
            .chain(10..34)
            .chain((34..40).rev())
            .collect::<Vec<_>>();
        assert_eq!(b.rows.iter().map(|r| r.slot).collect::<Vec<_>>(), expected);
        assert_eq!(b.owner.panel.children.len(), 35);
        assert_eq!(b.rows.len(), 34);
        let d = b.dropdown.as_ref().unwrap();
        assert_eq!(d.id.kind, WidgetKind::PrimaryComposite(0));
        assert_eq!(d.child_id.kind, WidgetKind::PrimaryCompositeChild(0));
        assert_ne!(d.id, b.rows[0].id);
        assert!(d.values.is_empty());
        assert_eq!(d.shown, 0);
        assert_eq!(d.primary.text.group.count, 0);
        for r in b.rows.iter().filter(|r| (10..34).contains(&r.slot)) {
            assert_eq!(r.visual.scalars[&0x13c], values::REPORT_DETAIL_MODE);
            assert_eq!(r.visual.scalars[&0x333], 1);
        }
        assert_eq!(
            b.rows.iter().find(|r| r.slot == 10).unwrap().bounds,
            [179., 227., 379., 327.]
        );
        assert_eq!(
            b.rows.iter().find(|r| r.slot == 11).unwrap().bounds,
            [203., 257., 403., 357.]
        );
        assert!(!b.owner.layout_complete());
    }
    #[test]
    fn missing_control_image_keeps_reached_row_and_blocks_reconstruction() {
        let mut p = primary();
        let mut b = BusinessReports::begin(&mut p.builder).unwrap();
        let r = resources();
        let mut c = control_resources();
        let mut f = fonts();
        b.construct_headers(&mut p.builder, &r, &mut f).unwrap();
        c.images.clear();
        assert!(b.construct_controls(&r, &c, &mut f).is_err());
        assert_eq!(b.rows.len(), 1);
        assert_eq!(b.owner.panel.children.len(), 1);
        assert_eq!(b.phase, ConstructionPhase::Failed);
        assert!(
            b.construct_controls(&r, &control_resources(), &mut f)
                .is_err()
        );
        assert!(!b.owner.layout_complete());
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
    #[test]
    fn seventh_primary_registration_requires_every_prior_layout_and_final_return() {
        let (mut p, mut b, _, _, _) = controls();
        frontier(&mut p, 6);
        assert!(p.register_panel(&mut b.owner).is_err());
        b.finish(&mut p.builder).unwrap();
        assert_eq!(b.product, Some(0));
        assert_eq!(b.columns, Some([0; 3]));
        frontier(&mut p, 5);
        assert!(p.register_panel(&mut b.owner).is_err());
        frontier(&mut p, 6);
        p.register_panel(&mut b.owner).unwrap();
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::B));
        assert_eq!(p.group().unwrap().links.len(), 7);
        assert!(p.require_complete().is_err());
        assert!(b.finish(&mut p.builder).is_err());
    }
    #[test]
    fn containing_reports_constructor_retains_success_and_failed_partial_owner() {
        let mut p = primary();
        let mut f = fonts();
        let r = resources();
        let c = control_resources();
        assert!(p.construct_business_reports(&r, &c, &mut f).is_err());
        assert!(p.business_reports().is_none());
        frontier(&mut p, 6);
        p.construct_business_reports(&r, &c, &mut f).unwrap();
        assert_eq!(p.phase(), Phase::AwaitingCards);
        assert!(
            p.business_reports()
                .unwrap()
                .owner
                .require_registered()
                .is_ok()
        );
        assert!(p.construct_business_reports(&r, &c, &mut f).is_err());
        let mut p = primary();
        frontier(&mut p, 6);
        let mut c = control_resources();
        c.images.clear();
        assert!(p.construct_business_reports(&r, &c, &mut f).is_err());
        assert_eq!(p.phase(), Phase::Failed);
        assert_eq!(p.business_reports().unwrap().rows.len(), 1);
        assert!(
            p.construct_business_reports(&r, &control_resources(), &mut f)
                .is_err()
        );
    }
}

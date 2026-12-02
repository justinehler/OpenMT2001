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

/// Formatted values come from the live business/economy adapter. No original
/// formatter literals, names or saved-record pointers are embedded here.
pub struct ProductValues {
    pub commodity_caption: u32,
    pub formatted: [Vec<u8>; 6],
}
pub struct Values {
    pub products: [Option<ProductValues>; 6],
    pub totals: [Vec<u8>; 4],
}
pub struct Presentation {
    pub title: Vec<u8>,
    pub product_count: usize,
    pub same_owner: bool,
}
/// Required synchronous host operations; there are no successful defaults.
/// scan receives the SAME retained dropdown and Fonts, so its selection
/// callbacks can observe the actual list while it is incrementally populated.
pub trait Host {
    fn active_building(&mut self) -> Result<Option<u32>, String>;
    fn linked_business(&mut self, building: u32) -> Result<Option<u32>, String>;
    fn business_index(&mut self, building: u32) -> Result<u32, String>;
    fn classification(&mut self, business: u32) -> Result<i32, String>;
    fn scan(&mut self, dropdown: &mut Dropdown, fonts: &mut Fonts) -> Result<(), String>;
    fn values(&mut self, columns: [u32; 3]) -> Result<Values, String>;
    fn presentation(&mut self) -> Result<Presentation, String>;
    fn disable_main(&mut self) -> Result<(), String>;
    fn present_main(&mut self) -> Result<(), String>;
    fn queue_business_updates(&mut self) -> Result<(), String>;
}
impl Dropdown {
    pub fn reset_items(&mut self) -> Result<(), String> {
        self.primary.clear()?;
        self.secondary.clear()?;
        self.values.clear();
        self.chosen = 0;
        Ok(())
    }
    pub fn append(&mut self, business: u32, raw: &[u8], fonts: &mut Fonts) -> Result<bool, String> {
        if self.values.len() >= values::REPORT_DROPDOWN_LIMIT {
            return Ok(false);
        }
        self.secondary
            .text
            .literal441770_unaligned(fonts, raw, &mut self.secondary.x)?;
        self.values.push(business);
        let b = self.primary.text.bounds;
        let top = self.primary.text.pitch as f32 + b[1] + values::REPORT_DROPDOWN_INSET;
        self.secondary.text.extent440900([
            b[0],
            top,
            b[2],
            top + (self
                .primary
                .text
                .pitch
                .wrapping_mul(self.values.len() as i32)) as f32,
        ])?;
        Ok(true)
    }
    ///441eb0 copies a row directly; it does not reformat it or select a font.
    ///The caller must synchronously deliver the resulting business selection.
    pub fn select(&mut self, row: usize) -> Result<u32, String> {
        let value = *self
            .values
            .get(row)
            .ok_or("Reports dropdown row outside retained choices")?;
        self.chosen = row;
        self.primary.clear()?;
        let glyphs = self.secondary.text.group.row(row as u32)?.to_vec();
        let group = super::super::super::case_zero_text::Group {
            offsets: vec![0, glyphs.len() as u32 + 1],
            bytes: glyphs,
            count: 1,
        };
        self.primary.text.group.append(&group)?;
        self.primary.text.dirty = 0;
        Ok(value)
    }
}
impl BusinessReports {
    fn ready(&self) -> Result<(), String> {
        if self.phase != ConstructionPhase::Complete {
            return Err("Reports lifecycle outside completed owner".into());
        }
        self.owner.require_registered()
    }
    fn close_on_error<T>(&mut self, result: Result<T, String>) -> Result<T, String> {
        if result.is_err() {
            self.phase = ConstructionPhase::Failed;
        }
        result
    }
    fn row_mut(&mut self, slot: u32) -> Result<&mut Row, String> {
        self.rows
            .iter_mut()
            .find(|r| r.slot == slot)
            .map(|r| &mut **r)
            .ok_or("Reports row absent".into())
    }
    fn available(host: &mut impl Host, classified: bool) -> Result<Option<u32>, String> {
        let Some(initial) = host.active_building()? else {
            return Ok(None);
        };
        if host.linked_business(initial)?.is_none() {
            return Ok(None);
        }
        if classified {
            let current = host
                .active_building()?
                .ok_or("Reports active selection vanished during linked-business probe")?;
            let index = host.business_index(current)?;
            if host.classification(index)? != 0 {
                return Ok(None);
            }
            return Ok(Some(current));
        }
        Ok(Some(initial))
    }
    fn header(
        &mut self,
        slot: usize,
        bounds: [f32; 4],
        style: u32,
        inset: i32,
        scroll: i32,
        line_mode: u8,
        raw: &[u8],
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let t = self
            .cells
            .get_mut(slot)
            .ok_or("Reports embedded cell outside retained array")?;
        t.text.style440650(style, inset, scroll);
        t.text.extent440900(bounds)?;
        t.text.set_font(fonts, values::REPORT_TEXT_FONT)?;
        t.clear()?;
        t.text.line_mode = line_mode;
        t.text.literal441770_unaligned(fonts, raw, &mut t.x)
    }
    fn apply_values(&mut self, update: Values, fonts: &mut Fonts) -> Result<(), String> {
        for cell in self.cells.iter_mut().skip(values::REPORT_VALUE_FIRST_CELL) {
            cell.clear()?;
        }
        for (row, product) in update.products.into_iter().enumerate().rev() {
            let Some(product) = product else { continue };
            let scroll = values::REPORT_VALUE_PITCH
                .wrapping_mul(row as i32)
                .wrapping_add(values::REPORT_VALUE_SCROLL);
            let mut bounds = self.regions[values::REPORT_VALUE_REGIONS[0]];
            bounds[2] += values::REPORT_COMMODITY_WIDTH;
            let t = &mut self.cells[values::REPORT_VALUE_FIRST_CELL + row];
            t.text.style440650(
                values::REPORT_COMMODITY_STYLE,
                values::REPORT_COMMODITY_INSET,
                scroll,
            );
            t.text.extent440900(bounds)?;
            t.text.set_font(fonts, values::REPORT_TEXT_FONT)?;
            t.clear()?;
            t.text.line_mode = 0;
            t.identifier(fonts, product.commodity_caption)?;
            for column in values::REPORT_VALUE_COLUMN_ORDER {
                self.header(
                    values::REPORT_VALUE_FIRST_CELL + column * values::REPORT_PRODUCT_ROWS + row,
                    self.regions[values::REPORT_VALUE_REGIONS[column]],
                    values::REPORT_VALUE_STYLE,
                    0,
                    scroll,
                    0,
                    &product.formatted[column - 1],
                    fonts,
                )?;
            }
        }
        for [total, slot, region] in values::REPORT_TOTAL_ORDER {
            self.header(
                slot,
                self.regions[region],
                values::REPORT_TOTAL_STYLE,
                0,
                0,
                1,
                &update.totals[total],
                fonts,
            )?;
        }
        self.cells[4].clear()
    }
    fn refresh_values(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        if Self::available(host, false)?.is_none() {
            self.hide_inner(host, group)?;
            return Ok(());
        }
        let update = host.values(self.columns.ok_or("Reports columns have no final writer")?)?;
        self.apply_values(update, fonts)
    }
    fn present(
        &mut self,
        own_rows: bool,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        if Self::available(host, true)?.is_none() {
            self.hide_inner(host, group)?;
            return Ok(());
        }
        let update = host.presentation()?;
        if update.product_count > values::REPORT_PRODUCT_ROWS {
            return Err("Reports presentation exceeds retained product controls".into());
        }
        for row in self.rows.iter_mut().filter(|r| (10..34).contains(&r.slot)) {
            row.shown = 0;
        }
        for product in (0..update.product_count).rev() {
            for first in values::REPORT_DETAIL_SLOT_STARTS {
                for side in 0..2 {
                    self.row_mut(first + product as u32 * 2 + side)?.shown = 1;
                }
            }
        }
        if own_rows {
            for row in self.rows.iter_mut().filter(|r| (10..34).contains(&r.slot)) {
                row.visual.scalars.insert(0x333, 1);
                row.visual.scalars.insert(0x335, 0);
            }
            if update.same_owner {
                for first in values::REPORT_DETAIL_SLOT_STARTS {
                    for side in 0..2 {
                        self.row_mut(first + side)?.visual.scalars.insert(0x333, 0);
                    }
                }
            }
        }
        let t = &mut self.cells[1];
        t.clear()?;
        t.text
            .literal441770_unaligned(fonts, &update.title, &mut t.x)
    }
    pub fn show(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.begin_show()? {
                if Self::available(host, true)?.is_none() {
                    self.hide_inner(host, group)?;
                    self.owner.finish_show();
                    return Ok(());
                }
                let row = self.row_mut(1)?;
                row.visual.scalars.insert(0x333, 1);
                row.visual.scalars.insert(0x335, 0);
                host.scan(
                    self.dropdown.as_mut().ok_or("Reports dropdown absent")?,
                    fonts,
                )?;
                self.refresh_values(host, fonts, group)?;
                self.present(true, host, fonts, group)?;
                host.disable_main()?;
                self.owner.finish_show();
            }
            Ok(())
        })();
        self.close_on_error(result)
    }
    fn hide_inner(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            host.queue_business_updates()?;
            host.present_main()?;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    pub fn hide(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        let result = self.hide_inner(host, group);
        self.close_on_error(result)
    }
    ///The specialized +20 clear-selection slot inherits the native RET body.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
}
impl Primary {
    pub fn show_business_reports(
        &mut self,
        host: &mut impl Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .business_reports
            .as_mut()
            .ok_or("Reports absent")?
            .show(host, fonts, self.group.as_mut().ok_or("Primary absent")?);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_business_reports(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .business_reports
            .as_mut()
            .ok_or("Reports absent")?
            .hide(host, self.group.as_mut().ok_or("Primary absent")?);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn reset_business_reports(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.business_reports
            .as_mut()
            .ok_or("Reports absent")?
            .reset()
    }
}

pub struct EventResources {
    pub price: [Vec<u8>; 2],
    pub yesterday: [Vec<u8>; 3],
    pub today: [Vec<u8>; 3],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Price { product: usize, up: bool },
    Quantity { product: usize, up: bool },
}
pub trait EventHost: Host {
    ///Apply the edit through the authoritative business operation, including
    ///native clamping/dirty state. This owner never edits a copied saved record.
    fn edit(&mut self, edit: Edit) -> Result<(), String>;
    ///Resolve the selected business, camera and main-panel selection together.
    fn select_business(&mut self, business: u32) -> Result<(), String>;
    fn tutorial(&mut self, id: u32) -> Result<(), String>;
}
impl BusinessReports {
    fn column(
        &mut self,
        column: usize,
        forward: bool,
        r: &EventResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let columns = self.columns.as_mut().ok_or("Reports column state absent")?;
        if column == 0 {
            columns[0] = columns[0].wrapping_sub(1) & 1;
        } else {
            let step = if forward {
                values::REPORT_COLUMN_FORWARD_STEP
            } else {
                values::REPORT_COLUMN_REVERSE_STEP
            };
            columns[column] =
                columns[column].wrapping_add(step) % values::REPORT_COLUMN_MODULI[column];
        }
        let index = columns[column] as usize;
        let raw = match column {
            0 => r.price.get(index),
            1 => r.yesterday.get(index),
            _ => r.today.get(index),
        }
        .ok_or("Reports column caption absent")?;
        self.header(
            values::REPORT_COLUMN_LABEL_CELLS[column],
            self.regions[values::REPORT_COLUMN_LABEL_REGIONS[column]],
            values::REPORT_TOTAL_STYLE,
            0,
            0,
            1,
            raw,
            fonts,
        )
    }
    fn select_business(
        &mut self,
        row: usize,
        host: &mut impl EventHost,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        let business = self
            .dropdown
            .as_mut()
            .ok_or("Reports dropdown absent")?
            .select(row)?;
        if Self::available(host, true)?.is_none() {
            self.hide_inner(host, group)?;
            return Ok(());
        }
        host.select_business(business)?;
        self.present(true, host, fonts, group)?;
        if Self::available(host, true)?.is_none() {
            self.hide_inner(host, group)?;
            return Ok(());
        }
        self.refresh_values(host, fonts, group)
    }
    pub fn event(
        &mut self,
        page: u32,
        sender: u32,
        value: u32,
        r: &EventResources,
        host: &mut impl EventHost,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = self.event_inner(page, sender, value, r, host, fonts, group);
        self.close_on_error(result)
    }
    fn event_inner(
        &mut self,
        page: u32,
        sender: u32,
        value: u32,
        r: &EventResources,
        host: &mut impl EventHost,
        fonts: &mut Fonts,
        group: &mut PointerGroup,
    ) -> Result<(), String> {
        let Some(building) = Self::available(host, true)? else {
            self.hide_inner(host, group)?;
            return Ok(());
        };
        match page {
            1 => {
                if self.cached_building == Some(building) {
                    return Ok(());
                }
                self.cached_building = Some(building);
                if host.active_building()?.is_none() {
                    return Ok(());
                }
                self.present(true, host, fonts, group)?;
                host.scan(
                    self.dropdown.as_mut().ok_or("Reports dropdown absent")?,
                    fonts,
                )?;
            }
            11 => {
                self.present(false, host, fonts, group)?;
                self.refresh_values(host, fonts, group)?;
            }
            12 => {
                match sender {
                    0 => {
                        self.hide_inner(host, group)?;
                        host.tutorial(values::REPORT_CLOSE_TUTORIAL)?;
                    }
                    1 => {
                        host.queue_business_updates()?;
                        let row = self.row_mut(1)?;
                        row.visual.scalars.insert(0x333, 1);
                        row.visual.scalars.insert(0x335, 0);
                    }
                    2..=7 => {
                        let column = if sender < 5 { sender - 2 } else { sender - 5 };
                        self.column(column as usize, sender >= 5, r, fonts)?;
                    }
                    8 | 9 => {
                        let d = self.dropdown.as_ref().ok_or("Reports dropdown absent")?;
                        if !d.values.is_empty() {
                            let count = d.values.len();
                            let row = if sender == 8 {
                                (d.chosen + count - 1) % count
                            } else {
                                (d.chosen + 1) % count
                            };
                            self.select_business(row, host, fonts, group)?;
                        }
                    }
                    10..=33 => {
                        let edit = if sender < 22 {
                            Edit::Price {
                                product: ((sender - 10) / 2) as usize,
                                up: sender % 2 == 1,
                            }
                        } else {
                            Edit::Quantity {
                                product: ((sender - 22) / 2) as usize,
                                up: sender % 2 == 1,
                            }
                        };
                        host.edit(edit)?;
                        self.row_mut(1)?.visual.scalars.insert(0x333, 0);
                        host.tutorial(values::REPORT_EDIT_TUTORIAL)?;
                    }
                    34..=39 => {
                        self.product = Some(sender - values::REPORT_HIGHLIGHT_SLOT);
                    }
                    _ => {}
                }
                self.refresh_values(host, fonts, group)?;
            }
            27 => {
                if value != u32::MAX {
                    self.select_business(value as usize, host, fonts, group)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
impl Primary {
    pub fn business_reports_event(
        &mut self,
        page: u32,
        sender: u32,
        value: u32,
        r: &EventResources,
        host: &mut impl EventHost,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .business_reports
            .as_mut()
            .ok_or("Reports absent")?
            .event(
                page,
                sender,
                value,
                r,
                host,
                fonts,
                self.group.as_mut().ok_or("Primary absent")?,
            );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}

#[cfg(test)]
pub(super) mod tests {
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
    pub(crate) fn resources() -> Resources {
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
    pub(crate) fn control_resources() -> ControlResources {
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
    struct World {
        active: Option<u32>,
        calls: Vec<String>,
        switch_in_link: bool,
        fail_queue: bool,
        bad_values: bool,
    }
    impl Default for World {
        fn default() -> Self {
            Self {
                active: Some(41),
                calls: Vec::new(),
                switch_in_link: false,
                fail_queue: false,
                bad_values: false,
            }
        }
    }
    impl Host for World {
        fn active_building(&mut self) -> Result<Option<u32>, String> {
            self.calls.push("active".into());
            Ok(self.active)
        }
        fn linked_business(&mut self, b: u32) -> Result<Option<u32>, String> {
            self.calls.push(format!("linked {b}"));
            if self.switch_in_link {
                self.switch_in_link = false;
                self.active = Some(73);
            }
            Ok(Some(19))
        }
        fn business_index(&mut self, b: u32) -> Result<u32, String> {
            self.calls.push(format!("index {b}"));
            Ok(b + 1)
        }
        fn classification(&mut self, b: u32) -> Result<i32, String> {
            self.calls.push(format!("class {b}"));
            Ok(0)
        }
        fn scan(&mut self, d: &mut Dropdown, f: &mut Fonts) -> Result<(), String> {
            self.calls.push("scan".into());
            d.reset_items()?;
            d.append(50, b"Orb", f)?;
            d.append(51, b"Mist", f)?;
            self.active = Some(d.select(0)?);
            Ok(())
        }
        fn values(&mut self, _: [u32; 3]) -> Result<Values, String> {
            self.calls.push("values".into());
            Ok(Values {
                products: std::array::from_fn(|row| {
                    if row == 0 {
                        Some(ProductValues {
                            commodity_caption: if self.bad_values { u32::MAX - 2 } else { 23 },
                            formatted: std::array::from_fn(|i| format!("{}q", i + 1).into_bytes()),
                        })
                    } else {
                        None
                    }
                }),
                totals: [b"72".to_vec(), b"8".to_vec(), b"9".to_vec(), b"81".to_vec()],
            })
        }
        fn presentation(&mut self) -> Result<Presentation, String> {
            self.calls.push("presentation".into());
            Ok(Presentation {
                title: b"Planet".to_vec(),
                product_count: 1,
                same_owner: true,
            })
        }
        fn disable_main(&mut self) -> Result<(), String> {
            self.calls.push("disable main".into());
            Ok(())
        }
        fn present_main(&mut self) -> Result<(), String> {
            self.calls.push("present main".into());
            Ok(())
        }
        fn queue_business_updates(&mut self) -> Result<(), String> {
            self.calls.push("queue".into());
            if self.fail_queue {
                Err("authored queue refusal".into())
            } else {
                Ok(())
            }
        }
    }
    fn complete() -> (Primary, BusinessReports, Fonts) {
        let (mut p, mut b, f, _, _) = controls();
        b.finish(&mut p.builder).unwrap();
        frontier(&mut p, 6);
        p.register_panel(&mut b.owner).unwrap();
        (p, b, f)
    }
    #[test]
    fn show_refreshes_same_labels_resamples_selection_and_preserves_reset_state() {
        let (mut p, mut b, mut f) = complete();
        let mut w = World {
            switch_in_link: true,
            ..Default::default()
        };
        let rows = b
            .rows
            .iter()
            .map(|r| &**r as *const Row)
            .collect::<Vec<_>>();
        let cells = b
            .cells
            .iter()
            .map(|t| t as *const RetainedText)
            .collect::<Vec<_>>();
        b.show(&mut w, &mut f, p.group.as_mut().unwrap()).unwrap();
        assert!(w.calls.iter().any(|c| c == "index 73"));
        let calls = w
            .calls
            .iter()
            .filter(|c| ["scan", "values", "presentation", "disable main"].contains(&c.as_str()))
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(calls, ["scan", "values", "presentation", "disable main"]);
        assert_eq!(b.dropdown.as_ref().unwrap().values, [50, 51]);
        assert_eq!(b.cells[4].text.group.count, 0);
        assert!(b.cells[28].text.group.count > 0);
        assert_eq!(b.row_mut(10).unwrap().shown, 1);
        assert_eq!(b.row_mut(12).unwrap().shown, 0);
        assert_eq!(b.row_mut(10).unwrap().visual.scalars[&0x333], 0);
        let title = b.cells[1].text.group.row(0).unwrap().to_vec();
        b.product = Some(3);
        b.columns = Some([1, 2, 1]);
        b.reset().unwrap();
        assert_eq!(b.product, Some(3));
        assert_eq!(b.columns, Some([1, 2, 1]));
        assert_eq!(b.cells[1].text.group.row(0).unwrap(), title);
        p.group.as_mut().unwrap().selected = Some(b.rows[0].id);
        b.hide(&mut w, p.group.as_mut().unwrap()).unwrap();
        assert_eq!(p.group().unwrap().selected, None);
        assert_eq!(&w.calls[w.calls.len() - 2..], ["queue", "present main"]);
        assert_eq!(
            rows,
            b.rows
                .iter()
                .map(|r| &**r as *const Row)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            cells,
            b.cells
                .iter()
                .map(|t| t as *const RetainedText)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn invalid_selection_hides_before_scan_and_failed_hide_preserves_selection() {
        let (mut p, mut b, mut f) = complete();
        let mut w = World {
            active: None,
            ..Default::default()
        };
        b.show(&mut w, &mut f, p.group.as_mut().unwrap()).unwrap();
        assert_eq!(b.owner.panel.requested, 0);
        assert!(!w.calls.iter().any(|c| c == "scan"));
        assert_eq!(&w.calls[w.calls.len() - 2..], ["queue", "present main"]);
        w.active = Some(31);
        b.show(&mut w, &mut f, p.group.as_mut().unwrap()).unwrap();
        w.fail_queue = true;
        p.group.as_mut().unwrap().selected = Some(b.rows[0].id);
        assert!(b.hide(&mut w, p.group.as_mut().unwrap()).is_err());
        assert_eq!(b.phase, ConstructionPhase::Failed);
        assert_eq!(b.owner.panel.moving, 1);
        assert!(p.group().unwrap().selected.is_some());
        let calls = w.calls.clone();
        assert!(b.reset().is_err());
        assert!(b.show(&mut w, &mut f, p.group.as_mut().unwrap()).is_err());
        assert_eq!(w.calls, calls);
    }
    #[test]
    fn failed_value_refresh_keeps_partial_writes_and_never_replays_host_calls() {
        let (mut p, mut b, mut f) = complete();
        let mut w = World {
            bad_values: true,
            ..Default::default()
        };
        assert!(b.show(&mut w, &mut f, p.group.as_mut().unwrap()).is_err());
        assert_eq!(b.phase, ConstructionPhase::Failed);
        assert_eq!(b.owner.panel.requested, 1);
        assert_eq!(b.dropdown.as_ref().unwrap().values, [50, 51]);
        assert!(!w.calls.iter().any(|c| c == "presentation"));
        let calls = w.calls.clone();
        assert!(b.show(&mut w, &mut f, p.group.as_mut().unwrap()).is_err());
        assert_eq!(w.calls, calls);
    }
    impl EventHost for World {
        fn edit(&mut self, e: Edit) -> Result<(), String> {
            self.calls.push(format!("edit {e:?}"));
            Ok(())
        }
        fn select_business(&mut self, b: u32) -> Result<(), String> {
            self.calls.push(format!("select {b}"));
            self.active = Some(b);
            Ok(())
        }
        fn tutorial(&mut self, id: u32) -> Result<(), String> {
            self.calls.push(format!("tutorial {id}"));
            Ok(())
        }
    }
    fn event_resources() -> EventResources {
        EventResources {
            price: [b"Iris".to_vec(), b"Beryl".to_vec()],
            yesterday: [b"Pearl".to_vec(), b"Opal".to_vec(), b"Topaz".to_vec()],
            today: [b"Ruby".to_vec(), b"Amber".to_vec(), b"Jade".to_vec()],
        }
    }
    #[test]
    fn column_edit_dropdown_and_highlight_events_reuse_retained_owners() {
        let (mut p, mut b, mut f) = complete();
        let mut w = World::default();
        let r = event_resources();
        b.show(&mut w, &mut f, p.group.as_mut().unwrap()).unwrap();
        let labels = b
            .cells
            .iter()
            .map(|t| t as *const RetainedText)
            .collect::<Vec<_>>();
        b.event(12, 2, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert_eq!(b.columns, Some([1, 0, 0]));
        assert!(b.cells[17].text.group.count > 0);
        b.event(12, 3, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert_eq!(b.columns, Some([1, 2, 0]));
        b.event(12, 6, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert_eq!(b.columns, Some([1, 0, 0]));
        b.event(12, 11, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert!(
            w.calls
                .iter()
                .any(|c| c == "edit Price { product: 0, up: true }")
        );
        assert_eq!(b.row_mut(1).unwrap().visual.scalars[&0x333], 0);
        b.event(12, 39, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert_eq!(b.product, Some(5));
        b.event(12, 9, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert_eq!(b.dropdown.as_ref().unwrap().chosen, 1);
        assert_eq!(w.active, Some(51));
        assert!(w.calls.iter().any(|c| c == "select 51"));
        assert_eq!(
            labels,
            b.cells
                .iter()
                .map(|t| t as *const RetainedText)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn interface_event_caches_identity_and_invalid_selection_fails_without_replay() {
        let (mut p, mut b, mut f) = complete();
        let mut w = World::default();
        let r = event_resources();
        b.show(&mut w, &mut f, p.group.as_mut().unwrap()).unwrap();
        b.event(1, 0, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        let scans = w.calls.iter().filter(|c| c.as_str() == "scan").count();
        b.event(1, 0, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
            .unwrap();
        assert_eq!(
            w.calls.iter().filter(|c| c.as_str() == "scan").count(),
            scans
        );
        assert!(
            b.event(27, 0, 88, &r, &mut w, &mut f, p.group.as_mut().unwrap())
                .is_err()
        );
        assert_eq!(b.phase, ConstructionPhase::Failed);
        let calls = w.calls.clone();
        assert!(
            b.event(11, 0, 0, &r, &mut w, &mut f, p.group.as_mut().unwrap())
                .is_err()
        );
        assert_eq!(w.calls, calls);
    }
}

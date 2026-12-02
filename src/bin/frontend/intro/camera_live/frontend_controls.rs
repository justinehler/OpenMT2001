//! Shared retained frontend row groups, ordinary rich lists and scroll arrows.
//! Resource dimensions/images come from the same caller's image owner.
use super::super::{
    case_zero::{List, ListBirth},
    case_zero_text::Fonts,
    ui_graph::WidgetId,
    visual_construction::{ImageRef, Visual},
};
use super::primary_construction::typed_panel::RetainedText;
use super::*;
use openmt2001::gameplay_values::panels as values;

pub trait RowEvents {
    fn selected(&mut self, key: u32, index: i32) -> Result<(), String>;
}
pub struct RowGroup {
    pub id: WidgetId,
    pub source_key: u32,
    pub bounds: [f32; 4],
    pub text: RetainedText,
    pub capacity: usize,
    pub field2420: Option<u32>,
    pub selected: Option<i32>,
    pub hover: Option<i32>,
    pub current: Option<i32>,
    pub count: Option<i32>,
    pub focused: Option<u8>,
    pub latched: Option<u8>,
    pub identifiers: Vec<u32>,
    pub markers: Vec<i32>,
    pub separators: Vec<u8>,
    pub icons: Vec<i32>,
    pub indicator: Option<WidgetId>,
    pub disabled: u8,
    started: bool,
    ready: bool,
}
impl RowGroup {
    pub fn new(id: WidgetId, source_key: u32, bounds: [f32; 4]) -> Self {
        Self {
            id,
            source_key,
            bounds,
            text: RetainedText::new([0.; 4]),
            capacity: 0,
            field2420: None,
            selected: None,
            hover: None,
            current: None,
            count: None,
            focused: None,
            latched: None,
            identifiers: Vec::new(),
            markers: Vec::new(),
            separators: Vec::new(),
            icons: Vec::new(),
            indicator: None,
            disabled: 0,
            started: false,
            ready: false,
        }
    }
    pub fn initialize(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.started {
            return Err("Row group initialization cannot replay".into());
        }
        self.started = true;
        self.field2420 = Some(0);
        self.capacity = 0;
        self.indicator = None;
        self.text.text.set_font(fonts, values::FRONTEND_ROW_FONT)?;
        self.text.text.gap = values::FRONTEND_ROW_GAP;
        self.text.text.inset = values::FRONTEND_ROW_INSET;
        self.text.align(fonts)?;
        self.selected = Some(-1);
        self.hover = Some(0);
        self.current = Some(0);
        self.count = Some(0);
        self.focused = Some(0);
        self.latched = Some(0);
        let [x, y] = values::FRONTEND_ROW_BOUNDS_INSET;
        self.text.text.extent440900([
            self.bounds[0] + x,
            self.bounds[1] + y,
            self.bounds[2] - x,
            self.bounds[3] - y,
        ])?;
        self.text.text.measure(fonts)?;
        self.ready = true;
        Ok(())
    }
    fn require_ready(&self) -> Result<(), String> {
        if self.ready {
            Ok(())
        } else {
            Err("Row group layout is incomplete".into())
        }
    }
    pub fn set_capacity(&mut self, fonts: &mut Fonts, rows: usize) -> Result<(), String> {
        self.require_ready()?;
        if rows > values::FRONTEND_ROW_CAPACITY_LIMIT {
            return Err("Row capacity exceeds native fixed storage".into());
        }
        self.capacity = rows;
        self.selected = Some(-1);
        self.count = Some(0);
        self.text.clear()?;
        self.identifiers.resize(rows, u32::MAX);
        self.identifiers.fill(u32::MAX);
        self.markers.resize(rows, -1);
        self.markers.fill(-1);
        self.separators.resize(rows, 0);
        self.separators.fill(0);
        self.icons.resize(rows, -1);
        self.icons.fill(-1);
        // Native clears the same text; it does not construct a replacement.
        let _ = fonts;
        Ok(())
    }
    pub fn append(&mut self, fonts: &mut Fonts, row: usize, literal: &[u8]) -> Result<(), String> {
        self.append_with_scroll(fonts, row, literal, None)
    }
    pub fn append_with_scroll(
        &mut self,
        fonts: &mut Fonts,
        row: usize,
        literal: &[u8],
        scroll: Option<&mut Scroll>,
    ) -> Result<(), String> {
        self.require_ready()?;
        if row >= self.capacity {
            return Ok(());
        }
        self.text
            .text
            .literal441770_unaligned(fonts, literal, &mut self.text.x)?;
        self.count = Some(
            self.count
                .ok_or("Row count first writer absent")?
                .wrapping_add(1),
        );
        let count = self.count.unwrap();
        if count > self.text.text.visible as i32 {
            if let Some(id) = self.indicator {
                let scroll = scroll
                    .filter(|s| s.id == id)
                    .ok_or("Appended row requires its live scroll owner")?;
                scroll.extent = count.wrapping_sub(self.text.text.visible as i32) as f32;
            }
        }
        Ok(())
    }
    pub fn identify(
        &mut self,
        fonts: &mut Fonts,
        row: usize,
        identifier: u32,
    ) -> Result<(), String> {
        self.require_ready()?;
        if row >= self.capacity {
            return Ok(());
        }
        self.identifiers[row] = identifier;
        self.text.identifier(fonts, identifier)?;
        self.count = Some(
            self.count
                .ok_or("Row count first writer absent")?
                .wrapping_add(1),
        );
        Ok(())
    }
    pub fn marker(&self, row: i32) -> i32 {
        usize::try_from(row)
            .ok()
            .and_then(|r| self.markers.get(r))
            .copied()
            .unwrap_or(-1)
    }
    pub fn set_marker(&mut self, row: usize, marker: i32) {
        if row < self.capacity {
            self.markers[row] = marker;
        }
    }
    pub fn clear_selection(&mut self) -> Result<(), String> {
        self.require_ready()?;
        self.selected = Some(-1);
        Ok(())
    }
    pub fn select(&mut self, index: i32, host: &mut impl RowEvents) -> Result<(), String> {
        self.require_ready()?;
        let row = usize::try_from(index)
            .ok()
            .filter(|&r| r < self.capacity)
            .ok_or("Row selection reaches unsupported before-table marker access")?;
        if self.markers[row] != -1 {
            self.selected = Some(index);
        }
        host.selected(self.source_key, index)
    }
    pub fn attach(&mut self, indicator: &mut Scroll) -> Result<(), String> {
        self.require_ready()?;
        self.indicator = Some(indicator.id);
        indicator.extent = 0.;
        Ok(())
    }
}

/// The genuine ordinary List constructor and reset algorithm are shared with
/// the existing main-panel port. Birth remains retained until layout succeeds.
pub struct OrdinaryList {
    pub id: WidgetId,
    pub source_key: u32,
    pub bounds: [f32; 4],
    pub product: Option<List<WidgetId>>,
    pub indicator: Option<WidgetId>,
    pub field18: u32,
    birth: Option<ListBirth<WidgetId>>,
    started: bool,
}
impl OrdinaryList {
    pub fn new(id: WidgetId, source_key: u32, bounds: [f32; 4]) -> Self {
        Self {
            id,
            source_key,
            bounds,
            product: None,
            indicator: None,
            field18: 1,
            birth: Some(ListBirth::new(id)),
            started: false,
        }
    }
    pub fn initialize(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.started {
            return Err("Ordinary list layout cannot replay".into());
        }
        self.started = true;
        self.product = Some(
            self.birth
                .as_mut()
                .ok_or("List birth absent")?
                .layout_retained(self.bounds, fonts, &mut self.field18)?,
        );
        self.birth = None;
        Ok(())
    }
    pub fn clear(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.clear_with_scroll(fonts, None)
    }
    /// The live indicator is required at the exact reached range store. A
    /// missing owner refuses after retaining the preceding list reset effects.
    pub fn clear_with_scroll(
        &mut self,
        fonts: &mut Fonts,
        scroll: Option<&mut Scroll>,
    ) -> Result<(), String> {
        let list = self.product.as_mut().ok_or("Ordinary list incomplete")?;
        list.reset(fonts, None)?;
        if let Some(id) = self.indicator {
            let scroll = scroll
                .filter(|s| s.id == id)
                .ok_or("Attached ordinary list requires its live scroll owner")?;
            scroll.extent = list.primary.group.count.max(list.secondary.group.count) as f32;
        }
        Ok(())
    }
    /// Rect2 add_pair / add_pair_text. Packed input clears the third Text first;
    /// row metadata, range callback and both column layouts precede padding.
    pub fn add_pair(
        &mut self,
        fonts: &mut Fonts,
        caption: &super::super::property_child::Caption,
        packed: bool,
        space: &[u8],
        mut scroll: Option<&mut Scroll>,
    ) -> Result<(), String> {
        use super::super::property_child::Caption;
        let list = self.product.as_mut().ok_or("Ordinary list incomplete")?;
        if packed {
            list.scratch.reset(fonts)?;
        }
        list.ensure()?;
        let old = list.primary.group.count;
        list.value = 2;
        match caption {
            Caption::Empty => list.primary.literal(fonts, b"", &[])?,
            Caption::Id(id) => list.primary.identifier(fonts, *id)?,
            Caption::Bytes(bytes) => {
                fonts.select(list.primary.font)?;
                let glyphs = fonts.map(bytes)?;
                list.primary.append_glyphs(fonts, &glyphs)?;
            }
            Caption::Glyphs(glyphs) => list.primary.append_glyphs(fonts, glyphs)?,
        }
        list.ensure()?;
        for row in old..list.primary.group.count {
            list.markers[row as usize] = list.value;
            list.primary.colors[row as usize] = 0;
        }
        if let Some(id) = self.indicator {
            let maximum = list.primary.group.count.max(list.secondary.group.count);
            if (maximum as i32).wrapping_sub(list.primary.visible as i32) >= 0 {
                scroll
                    .as_deref_mut()
                    .filter(|s| s.id == id)
                    .ok_or("Ordinary list growth requires actual indicator")?
                    .recalculate_list(&list.range())?;
            }
        }
        list.primary.clear_view(fonts)?;
        list.secondary.clear_view(fonts)?;
        let missing = list
            .primary
            .group
            .count
            .wrapping_sub(list.secondary.group.count)
            .wrapping_sub(1) as i32;
        if missing >= 0 {
            for _ in 0..missing {
                fonts.select(list.secondary.font)?;
                let glyphs = fonts.map(space)?;
                list.secondary.append_glyphs(fonts, &glyphs)?;
            }
        }
        Ok(())
    }
}

pub struct ScrollResources {
    pub metric: [i32; 2],
    pub arrow_metric: [i32; 2],
    /// Normal, pressed, highlight, disabled images in retained Visual order.
    pub previous: [ImageRef; 4],
    pub next: [ImageRef; 4],
}
pub struct Scroll {
    pub id: WidgetId,
    pub source_key: u32,
    pub track: [f32; 4],
    pub position: i32,
    pub extent: f32,
    pub vertical: bool,
    pub center: f32,
    pub pressed: u8,
    pub active: u8,
    pub disabled: u8,
    pub previous: Option<Box<Visual>>,
    pub next: Option<Box<Visual>>,
    pub attached: Option<WidgetId>,
    started: bool,
    ready: bool,
}
pub trait ScrollEvents {
    fn changed(&mut self, key: u32, value: i32) -> Result<(), String>;
}
impl Scroll {
    pub fn new(id: WidgetId, source_key: u32, vertical: bool) -> Self {
        Self {
            id,
            source_key,
            track: [0.; 4],
            position: 0,
            extent: values::FRONTEND_SCROLL_EXTENT,
            vertical,
            center: 0.,
            pressed: 0,
            active: 1,
            disabled: 0,
            previous: None,
            next: None,
            attached: None,
            started: false,
            ready: false,
        }
    }
    pub fn initialize(
        &mut self,
        x: i32,
        y: i32,
        length: i32,
        resources: &ScrollResources,
    ) -> Result<(), String> {
        if self.started {
            return Err("Scroll layout cannot replay".into());
        }
        self.started = true;
        let [w, h] = resources.metric;
        let pad = values::FRONTEND_SCROLL_TRACK_PADDING;
        let (track, first, second) = if self.vertical {
            (
                [
                    x,
                    y.wrapping_add(h).wrapping_add(pad),
                    x.wrapping_add(w),
                    y.wrapping_sub(h).wrapping_add(length).wrapping_sub(pad),
                ],
                [x, y],
                [x, y.wrapping_sub(h).wrapping_add(length)],
            )
        } else {
            (
                [
                    x.wrapping_add(w),
                    y.wrapping_add(pad),
                    x.wrapping_sub(w).wrapping_add(length),
                    y.wrapping_add(h).wrapping_sub(pad),
                ],
                [x, y],
                [x.wrapping_sub(w).wrapping_add(length), y],
            )
        };
        self.track = track.map(|v| v as f32);
        let [aw, ah] = resources.arrow_metric;
        for (slot, origin, images) in [
            (&mut self.previous, first, resources.previous),
            (&mut self.next, second, resources.next),
        ] {
            *slot = Some(Box::new(Visual::normal_fields()));
            let visual = slot.as_mut().unwrap();
            visual.initialize442600([
                origin[0] as f32,
                origin[1] as f32,
                origin[0].wrapping_add(aw) as f32,
                origin[1].wrapping_add(ah) as f32,
            ])?;
            visual.scalars.insert(
                0x13c,
                values::FRONTEND_ARROW_MODE[usize::from(self.vertical)],
            );
            for (offset, image) in values::PANEL_VISUAL_STATE_IMAGE_FIELDS
                .into_iter()
                .zip(images)
            {
                visual.images.insert(offset, image);
            }
            visual.images.insert(0x348, images[0]);
        }
        let height = self.track[3] - self.track[1];
        if height < values::FRONTEND_SCROLL_MINIMUM_HEIGHT {
            let grow =
                (values::FRONTEND_SCROLL_MINIMUM_HEIGHT - height) * values::FRONTEND_SCROLL_CENTER;
            self.track[1] -= grow;
            self.track[3] += grow;
        }
        self.ready = true;
        Ok(())
    }
    pub fn attach(&mut self, target: WidgetId) -> Result<(), String> {
        if !self.ready {
            return Err("Scroll is incomplete".into());
        }
        self.attached = Some(target);
        Ok(())
    }
    pub fn recalculate_list(
        &mut self,
        range: &super::super::property_child::ListRange,
    ) -> Result<(), String> {
        if !self.ready {
            return Err("Scroll is incomplete".into());
        }
        use super::super::property_child::{ControlEffect, selector_range_controls};
        let (extent, effect) =
            selector_range_controls(self.extent, self.active, 0., None, None, None, Some(range));
        self.extent = extent;
        if matches!(
            effect,
            ControlEffect::Disable | ControlEffect::DisableThenEnable
        ) {
            self.disabled = 1;
            for arrow in [&mut self.previous, &mut self.next] {
                let visual = arrow.as_mut().ok_or("Scroll arrow absent")?;
                visual.scalars.insert(0x1d, 1);
                visual.scalars.insert(0x333, 1);
                visual.scalars.insert(0x335, 0);
            }
        }
        if matches!(
            effect,
            ControlEffect::Enable | ControlEffect::DisableThenEnable
        ) {
            self.disabled = 0;
            for arrow in [&mut self.previous, &mut self.next] {
                let visual = arrow.as_mut().ok_or("Scroll arrow absent")?;
                visual.scalars.insert(0x1d, 0);
                visual.scalars.insert(0x333, 0);
            }
        }
        Ok(())
    }
    pub fn apply(&mut self, index: i32, host: &mut impl ScrollEvents) -> Result<(), String> {
        if !self.ready {
            return Err("Scroll is incomplete".into());
        }
        let rounded = index as f32;
        if rounded >= i32::MAX as f32 {
            return Err("Scroll position leaves signed conversion domain".into());
        }
        self.position = rounded as i32;
        let span = if self.vertical {
            self.track[3] - self.track[1]
        } else {
            self.track[2] - self.track[0]
        };
        let denominator = self.extent + 1.;
        self.center = (span / denominator) * values::FRONTEND_SCROLL_CENTER
            + (self.position as f32 / denominator) * span;
        host.changed(self.source_key, self.position)
    }
}

#[cfg(test)]
#[path = "frontend_controls_tests.rs"]
mod tests;

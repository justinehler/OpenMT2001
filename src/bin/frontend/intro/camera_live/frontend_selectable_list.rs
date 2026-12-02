//! Selectable Rect3 list. It is distinct from the ordinary Rect2 list:
//! selected and enabled bytes have separate arrays and reset behavior.
use super::super::{case_zero_text::Fonts, ui_graph::WidgetId, visual_construction::Visual};
use super::frontend_controls::Scroll;
use super::primary_construction::typed_panel::RetainedText;
use super::*;
use openmt2001::gameplay_values::panels as values;
pub struct Entry {
    pub bounds: [f32; 4],
    pub content: u32,
    pub detail: u32,
    pub choice: i32,
    pub shown: u8,
    pub visual: Option<Box<Visual>>,
}
pub struct SelectableList {
    pub id: WidgetId,
    pub source_key: u32,
    pub bounds: [f32; 4],
    pub primary: RetainedText,
    pub secondary: RetainedText,
    pub scratch: RetainedText,
    pub selected: Vec<u8>,
    pub enabled: Vec<u8>,
    pub identifiers: Vec<i32>,
    pub states: Vec<u32>,
    pub markers: Vec<u32>,
    pub entries: Vec<Box<Entry>>,
    pub capacity: usize,
    pub chosen: Option<i32>,
    pub value: Option<u32>,
    pub cursor: Option<u32>,
    pub selectable: u8,
    pub hover_enabled: u8,
    pub indicator: Option<WidgetId>,
    started: bool,
    ready: bool,
    failed: bool,
}
impl SelectableList {
    pub fn new(id: WidgetId, source_key: u32, bounds: [f32; 4]) -> Self {
        Self {
            id,
            source_key,
            bounds,
            primary: RetainedText::new([0.; 4]),
            secondary: RetainedText::new([0.; 4]),
            scratch: RetainedText::new([0.; 4]),
            selected: Vec::new(),
            enabled: Vec::new(),
            identifiers: Vec::new(),
            states: Vec::new(),
            markers: Vec::new(),
            entries: Vec::new(),
            capacity: 0,
            chosen: None,
            value: None,
            cursor: None,
            selectable: 0,
            hover_enabled: 0,
            indicator: None,
            started: false,
            ready: false,
            failed: false,
        }
    }
    pub fn initialize(&mut self) -> Result<(), String> {
        if self.started {
            return Err("Selectable list initialization cannot replay".into());
        }
        self.started = true;
        self.indicator = None;
        let result = (|| {
            self.primary.text.extent440900(self.bounds)?;
            self.secondary.text.extent440900(self.bounds)?;
            self.scratch.text.extent440900(self.bounds)?;
            self.cursor = Some(0);
            self.clear_inner()?;
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        } else {
            self.ready = true;
        }
        result
    }
    fn require_ready(&self) -> Result<(), String> {
        if self.ready && !self.failed {
            Ok(())
        } else {
            Err("Selectable list is incomplete or failed".into())
        }
    }
    fn clear_inner(&mut self) -> Result<(), String> {
        self.primary.clear()?;
        self.secondary.clear()?;
        self.chosen = Some(-1);
        self.value = Some(0);
        self.states.fill(0);
        self.enabled.fill(0);
        self.markers.fill(0);
        for (row, entry) in self.entries.iter_mut().enumerate() {
            entry.detail = 0;
            entry.content = 0;
            entry.shown = 0;
            entry.choice = -1;
            self.enabled[row] = 0;
            self.identifiers[row] = -1;
        }
        Ok(())
    }
    /// Unlike Rect2, clearing rows does not clear the selected-byte array.
    pub fn clear(&mut self) -> Result<(), String> {
        self.clear_with_scroll(None)
    }
    pub fn clear_with_scroll(&mut self, scroll: Option<&mut Scroll>) -> Result<(), String> {
        self.require_ready()?;
        let result = (|| {
            self.clear_inner()?;
            if let Some(id) = self.indicator {
                let scroll = scroll
                    .filter(|s| s.id == id)
                    .ok_or("Attached selectable list requires its live scroll owner")?;
                scroll.extent = self
                    .primary
                    .text
                    .group
                    .count
                    .max(self.secondary.text.group.count) as f32;
            }
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn clear_selection(&mut self) -> Result<(), String> {
        self.require_ready()?;
        self.selected.fill(0);
        Ok(())
    }
    pub fn first_selected(&self) -> Result<usize, String> {
        self.require_ready()?;
        Ok(self
            .selected
            .iter()
            .position(|&b| b == 1)
            .unwrap_or(self.capacity))
    }
    pub fn row_value(&self, row: i32) -> Result<i32, String> {
        self.require_ready()?;
        if row < 0 {
            return Ok(-1);
        }
        self.identifiers
            .get(row as usize)
            .copied()
            .ok_or("Selectable list identifier index outside retained storage".into())
    }
    pub fn ensure(&mut self) -> Result<(), String> {
        self.require_ready()?;
        let requested = self
            .primary
            .text
            .group
            .count
            .checked_add(1)
            .ok_or("Selectable list capacity wraps")? as usize;
        if self.capacity >= requested {
            return Ok(());
        }
        if requested > i32::MAX as usize {
            return Err("Selectable list capacity leaves signed constructor domain".into());
        }
        self.identifiers.resize(requested, -1);
        self.selected.resize(requested, 0);
        self.enabled.resize(requested, 0);
        self.states.resize(requested, 0);
        self.markers.resize(requested, 0);
        for index in self.capacity..requested {
            let top = (f64::from(self.primary.text.pitch.wrapping_mul(index as i32))
                + f64::from(self.primary.text.scroll)
                + f64::from(self.bounds[1])) as f32;
            let bounds = [
                self.bounds[0],
                top,
                self.bounds[0] + (self.bounds[2] - self.bounds[0]),
                top + values::FRONTEND_LIST_ENTRY_HEIGHT,
            ];
            self.entries.push(Box::new(Entry {
                bounds,
                content: 0,
                detail: 0,
                choice: 0,
                shown: 0,
                visual: Some(Box::new(Visual::normal_fields())),
            }));
            let visual = self.entries.last_mut().unwrap().visual.as_mut().unwrap();
            if let Err(error) = visual.initialize442600(bounds) {
                self.failed = true;
                return Err(error);
            }
            visual.scalars.insert(0x13c, values::FRONTEND_ACTION_MODE);
            visual.scalars.insert(0x2fc, 1);
        }
        self.capacity = requested;
        Ok(())
    }
    /// Fully supplied literal branch. Packed/variadic resource formatting must
    /// be resolved by the caller's actual font/resource port before this call.
    pub fn append_primary_literal(
        &mut self,
        fonts: &mut Fonts,
        literal: &[u8],
    ) -> Result<(), String> {
        self.require_ready()?;
        let result = self
            .primary
            .text
            .literal441770_unaligned(fonts, literal, &mut self.primary.x);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn add_row(
        &mut self,
        fonts: &mut Fonts,
        enabled: u8,
        caption: &super::super::property_child::Caption,
        space: &[u8],
        mut scroll: Option<&mut Scroll>,
    ) -> Result<(), String> {
        self.require_ready()?;
        let result = (|| {
            self.ensure()?;
            let first = self.primary.text.group.count as usize;
            self.value = Some(values::FRONTEND_LIST_ROW_MODE);
            self.primary.append_caption(fonts, caption)?;
            self.ensure()?;
            for row in first..self.primary.text.group.count as usize {
                self.states[row] = values::FRONTEND_LIST_ROW_MODE;
                self.primary.text.colors[row] = 0;
            }
            if let Some(id) = self.indicator {
                let scroll = scroll
                    .as_deref_mut()
                    .filter(|s| s.id == id)
                    .ok_or("Selectable row requires its live scroll owner")?;
                scroll.extent = self
                    .primary
                    .text
                    .group
                    .count
                    .max(self.secondary.text.group.count) as f32;
                scroll.recalculate_list(&super::super::property_child::ListRange {
                    limit480: self.secondary.text.group.count as i32,
                    limit2cc: self.primary.text.group.count as i32,
                    first284: self.primary.text.visible as i32,
                })?;
            }
            self.primary.clear_view(fonts)?;
            self.secondary.clear_view(fonts)?;
            let count = (self.primary.text.group.count as i32)
                .wrapping_sub(self.secondary.text.group.count as i32)
                .wrapping_sub(1);
            if count >= 0 {
                for _ in 0..count {
                    self.secondary.text.literal441770_unaligned(
                        fonts,
                        space,
                        &mut self.secondary.x,
                    )?;
                }
            }
            self.enabled[first] = enabled;
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    /// Caller immediately dispatches the returned source event before advancing
    /// the containing operation. Disabled rows produce no event.
    pub fn select_row(&mut self, index: usize) -> Result<Option<Selection>, String> {
        self.require_ready()?;
        if *self
            .enabled
            .get(index)
            .ok_or("Selectable row index outside retained storage")?
            == 0
        {
            return Ok(None);
        }
        self.selected.fill(0);
        self.selected[index] = 1;
        Ok(Some(Selection {
            key: self.source_key,
            row: index as u32,
        }))
    }
    pub fn scroll_to(
        &mut self,
        index: i32,
        mut scroll: Option<&mut Scroll>,
        host: &mut impl super::frontend_controls::ScrollEvents,
    ) -> Result<(), String> {
        self.require_ready()?;
        if self.chosen == Some(index) {
            return Ok(());
        }
        self.primary.text.first = index as u32;
        self.secondary.text.first = index as u32;
        self.chosen = Some(index);
        for (row, entry) in self.entries.iter_mut().enumerate() {
            let offset = (row as i32)
                .wrapping_sub(index)
                .wrapping_mul(self.primary.text.pitch);
            let top = (f64::from(offset)
                + f64::from(self.primary.text.scroll)
                + f64::from(self.bounds[1])) as f32;
            entry.bounds = [
                self.bounds[0],
                top,
                self.bounds[2],
                top + values::FRONTEND_LIST_ENTRY_HEIGHT,
            ];
            if (row as u32) < self.primary.text.first
                || (row as u32)
                    >= self
                        .primary
                        .text
                        .first
                        .wrapping_add(self.primary.text.visible)
            {
                entry.shown = 0;
            } else if entry.content != 0 {
                entry.shown = 1;
            }
        }
        if let Some(id) = self.indicator {
            scroll
                .as_deref_mut()
                .filter(|s| s.id == id)
                .ok_or("Selectable scroll requires actual attached indicator")?
                .apply(index, host)?;
        }
        Ok(())
    }
    pub fn associate(&mut self, row: usize, value: i32) -> Result<(), String> {
        self.require_ready()?;
        *self
            .identifiers
            .get_mut(row)
            .ok_or("Selectable list association outside retained storage")? = value;
        Ok(())
    }
    pub fn attach(&mut self, indicator: WidgetId) -> Result<(), String> {
        self.require_ready()?;
        self.indicator = Some(indicator);
        Ok(())
    }
}

#[cfg(test)]
#[path = "frontend_selectable_tests.rs"]
mod tests;

#[must_use = "Dispatch the source row-selection callback synchronously"]
pub struct Selection {
    pub key: u32,
    pub row: u32,
}

impl SelectableList {
    /// Rect3 add_line: use the third Text as the formatter owner, append its
    /// group to the secondary column, then write only the last row's styles.
    pub fn add_line(
        &mut self,
        fonts: &mut Fonts,
        caption: &super::super::property_child::Caption,
        space: &[u8],
    ) -> Result<(), String> {
        self.require_ready()?;
        let result = (|| {
            self.scratch.clear()?;
            self.scratch.append_caption(fonts, caption)?;
            let last = self
                .primary
                .text
                .group
                .count
                .checked_sub(1)
                .ok_or("Selectable line has no primary row")?;
            fonts.select(self.primary.text.font)?;
            let left = fonts.width(self.primary.text.group.row(last)?)?;
            fonts.select(self.scratch.text.font)?;
            let right = fonts.width(self.scratch.text.group.row(0)?)?;
            let width = super::super::case_zero_text::trunc(
                f64::from(self.primary.text.bounds[2])
                    - f64::from(self.primary.text.bounds[0])
                    - f64::from(self.primary.text.inset.wrapping_mul(2)),
            )?;
            if left.wrapping_add(right) > width {
                self.secondary
                    .text
                    .literal441770_unaligned(fonts, space, &mut self.secondary.x)?;
            }
            self.secondary.text.group.append(&self.scratch.text.group)?;
            let count = (self.secondary.text.group.count as i32)
                .wrapping_sub(self.primary.text.group.count as i32);
            for _ in 0..count {
                self.primary
                    .text
                    .literal441770_unaligned(fonts, space, &mut self.primary.x)?;
            }
            self.secondary
                .text
                .resize_unaligned(&mut self.secondary.x)?;
            let row = self
                .secondary
                .text
                .group
                .count
                .checked_sub(1)
                .ok_or("Selectable line has no secondary row")? as usize;
            self.secondary.text.colors[row] = values::FRONTEND_LINE_COLOR;
            self.secondary.text.blink_colors[row] = 0;
            self.secondary.text.blink[row] = 0;
            self.secondary.text.dirty = 0;
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}

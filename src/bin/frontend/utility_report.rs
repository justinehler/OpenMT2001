//! Original403b10 utility revenue projections, read-only over saved business pools.
use crate::ui;
use openmt2001::{save::SaveFile, x87::Sum};
#[path = "property_scroll.rs"]
pub mod property_scroll;
#[derive(Clone, Debug)]
pub struct Report {
    pub groups: [Vec<f32>; 4],
    pub total: [f32; 4],
    pub projections: [[f32; 4]; 4],
}
impl Report {
    pub fn from_save(
        save: &SaveFile<'_>,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        let economy = save.economy()?;
        let table = save
            .sections
            .iter()
            .find(|s| s.tag == 4)
            .ok_or("utility building table missing")?
            .payload;
        if table.len() != 0xb270 {
            return Err("utility building table size".into());
        }
        let businesses: Vec<_> = economy.businesses().map(|b| b.bytes.as_slice()).collect();
        let buildings: Vec<_> = table[..0x9600]
            .as_chunks::<64>()
            .0
            .iter()
            .map(<[u8; 64]>::as_slice)
            .collect();
        let rates = std::array::from_fn(|i| economy.utility_rates(i as u32).unwrap());
        Self::from_records(
            save.players()?.len(),
            &businesses,
            &buildings,
            &rates,
            image,
        )
    }
    pub fn from_runtime(
        world: &openmt2001::level_startup::World,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        let businesses: Vec<_> = world
            .ledgers
            .businesses
            .iter()
            .map(|b| b.as_slice())
            .collect();
        let buildings: Vec<_> = world.buildings.iter().map(|b| b.as_slice()).collect();
        let rates = std::array::from_fn(|kind| {
            std::array::from_fn(|i| {
                f32::from_le_bytes(
                    world.catalog.info.rows()[kind][0x60 + i * 4..0x64 + i * 4]
                        .try_into()
                        .unwrap(),
                )
            })
        });
        Self::from_records(
            world.ledgers.players.len(),
            &businesses,
            &buildings,
            &rates,
            image,
        )
    }
    fn from_records(
        player_count: usize,
        businesses: &[&[u8]],
        buildings: &[&[u8]],
        rates: &[[f32; 4]; 45],
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        if player_count > 6 {
            return Err("utility report exceeds original roster".into());
        }
        let mut groups: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.; player_count + 1]);
        for business in businesses {
            if business[0x21c] != 1 {
                continue;
            }
            let owner = business[0xa] as usize;
            if owner > player_count {
                return Err("utility business owner outside roster".into());
            }
            let slot = i16::from_le_bytes(business[8..10].try_into().unwrap());
            if !(0..600).contains(&slot) {
                return Err("utility business building outside pool".into());
            }
            let b = buildings
                .get(slot as usize)
                .ok_or("utility building missing")?;
            let scalar = (i32::from(b[7]) - i32::from(b[5]) + 1)
                .wrapping_mul(i32::from(b[6]) - i32::from(b[4]) + 1)
                .wrapping_mul(i32::from(b[8]));
            let kind = u32::from_le_bytes(business[4..8].try_into().unwrap()) as usize;
            let rates = rates.get(kind).ok_or("utility report business type")?;
            for (i, rate) in [rates[2], rates[3], rates[1], rates[0]]
                .into_iter()
                .enumerate()
            {
                let mut amount = Sum::from_f32(Sum::from_i32(scalar).to_f32())?;
                amount.mul_f32(rate)?;
                amount.add_f32(groups[i][owner])?;
                groups[i][owner] = amount.to_f32();
            }
        }
        let mut total = [0.; 4];
        let mut projections = [[0.; 4]; 4];
        let source_factors = image
            .game_data()?
            .get(openmt2001::game_data::panels::UTILITY_PROJECTIONS)
            .map_err(|e| e.to_string())?
            .factors;
        let factors = [source_factors[0], source_factors[1], source_factors[2], 1.];
        for i in 0..4 {
            let mut amount = Sum::from_f32(groups[i][0])?;
            for &v in &groups[i][1..] {
                amount.add_f32(v)?;
            }
            total[i] = amount.to_f32();
            for (j, factor) in factors.iter().enumerate() {
                let mut v = Sum::from_f32(total[i])?;
                v.mul_f32(*factor)?;
                projections[i][j] = v.to_f32();
            }
        }
        Ok(Self {
            groups,
            total,
            projections,
        })
    }
    pub fn amounts(&self, utility: usize, details: bool, owner: usize) -> Result<Vec<f32>, String> {
        let groups = self.groups.get(utility).ok_or("utility index")?;
        let own = *groups.get(owner).ok_or("utility landlord outside roster")?;
        if !details {
            return Ok(self.projections[utility].to_vec());
        }
        let mut result = groups
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(i, _)| *i != owner)
            .map(|(_, v)| *v)
            .collect::<Vec<_>>();
        if owner != 0 {
            result.push(groups[0]);
        }
        let mut other = Sum::from_f32(self.total[utility])?;
        other.add(Sum::from_f32(own)?.negated());
        result.extend([other.to_f32(), own]);
        Ok(result)
    }
}
#[derive(Clone)]
pub struct Railroads {
    pub totals: [f32; 4],
    pub freight: f32,
}
impl Railroads {
    pub fn amounts(&self, station: usize, details: bool) -> Result<Vec<f32>, String> {
        let total = *self.totals.get(station).ok_or("railroad report station")?;
        let rounded = Sum::from_i32(Sum::from_f32(total)?.ftol_low_word()).to_f32();
        if details {
            let mut tickets = Sum::from_f32(total)?;
            tickets.add(Sum::from_f32(self.freight)?.negated());
            Ok(vec![self.freight, tickets.to_f32(), rounded])
        } else {
            [0.25, 0.5, 0.75, 1.]
                .into_iter()
                .map(|factor| {
                    let mut value = Sum::from_f32(rounded)?;
                    value.mul_f32(factor)?;
                    Ok(value.to_f32())
                })
                .collect()
        }
    }
}
/// Original405620 utility list: font3 in both columns, one/three-pixel
/// horizontal insets and three-pixel vertical inset. At draw time 4406a0
/// measures font3's nine-pixel W plus the gap2 set at 4056ae/4056b8.
pub struct Layout {
    pub bounds: [f32; 4],
}
impl Layout {
    pub fn new([l, t, r, b]: [f32; 4]) -> Self {
        Self {
            bounds: [l, t + 38., r - 2., b],
        }
    }
    pub fn line(&self, row: usize, right: bool) -> [f32; 4] {
        let [l, t, r, _] = self.bounds;
        let inset = if right { 3. } else { 1. };
        let y = t + 3. + row as f32 * crate::locator::report_text::ROW_PITCH;
        [l + inset, y, r - inset, y + 10.]
    }
    pub fn heading(&self, row: usize) -> [f32; 4] {
        let [l, t, r, b] = self.line(row, false);
        // 430ee8..430f55 draws a ten-unit band ending at the next row.
        let offset = crate::locator::report_text::ROW_PITCH - 10.;
        [l, t + offset, r, b + offset]
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropertyRequest {
    pub category: u32,
    pub panel: openmt2001::property_offer::Panel,
    pub submit: bool,
    pub initialize_amount: bool,
}
/// Original Rights mode2 inspection /4050d0 activation handoff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RightsRequest {
    pub category: u32,
    pub panel_mode: u8,
    pub activate: bool,
}
/// Local title-child identity; the original publishes no tutorial event here.
pub const PROPERTY_TITLE_CONTROL: u32 = 103;
#[derive(Default)]
pub struct View {
    category: Option<usize>,
    special: bool,
    selection_caption: Option<u32>,
    pub details: bool,
    pub scroll: usize,
    pub report_scroll: property_scroll::Input,
    pub row_hover: Option<usize>,
    row_pressed: Option<usize>,
    pub requested_slot: Option<usize>,
    property_reselect: Option<usize>,
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    pub dirty: bool,
    tutorial_activated: Option<u32>,
    pub property_tab: usize,
    pub property_tab_count: usize,
    pub previous_profit: bool,
    pub previous_efficiency: bool,
    report_tick: u32,
    property_rights_open: bool,
    property_rights_mode: u8,
    rights_inspection: Option<openmt2001::property_rights::Inspection>,
    rights_request: Option<RightsRequest>,
    rights_open_category: Option<usize>,
    property_offer_open: bool,
    property_inspection: Option<openmt2001::session::property::Inspection>,
    property_panel: openmt2001::property_offer::Panel,
    property_request: Option<PropertyRequest>,
    property_error: Option<String>,
    pub property_control_hover: Option<u32>,
    property_control_pressed: Option<u32>,
    property_amount_repeat: ui::ButtonRepeat,
    /// The central 50 Hz counter (0x4ba580) at the last redraw or press, and
    /// the value the held amount arrow was last serviced at.
    pub ui_tick: u32,
    amount_service_tick: u32,
    property_decrement_disabled: bool,
    property_amount_initialized: bool,
}
impl View {
    pub fn click_target(&self) -> Option<usize> {
        self.property_control_hover
            .map(|id| id as usize)
            .or_else(|| self.row_hover.map(|slot| 1000 + slot))
            .or_else(|| self.hover.map(|tab| 15 + tab))
    }
    /// 4419f0 alternates accented values at (822d40 & 31) > 16.
    /// Invalidate the retained panel only when that visible phase changes.
    pub fn observe_report_tick(&mut self, tick: u32) {
        if (tick & 31 > 16) != (self.report_tick & 31 > 16)
            && self.category.is_some()
            && matches!(self.property_tab, 2 | 3)
            && !self.property_offer_open
            && !self.property_rights_open
            && self.selection_caption.is_none()
        {
            self.dirty = true;
        }
        self.report_tick = tick;
    }
    pub fn report_tick(&self) -> u32 {
        self.report_tick
    }
    pub fn select(&mut self, category: Option<usize>) {
        if self.category != category {
            self.category = category;
            self.selection_caption = None;
            self.report_scroll.cancel();
            self.row_hover = None;
            self.row_pressed = None;
            self.requested_slot = None;
            self.property_reselect = None;
            self.hover = None;
            self.pressed = None;
            self.tutorial_activated = None;
            self.rights_inspection = None;
            self.rights_request = None;
            self.rights_open_category = None;
            self.property_inspection = None;
            self.property_request = None;
            self.property_error = None;
            self.property_panel.visible = 0;
            self.property_panel.amount_visible = 0;
            self.property_panel.action_visible = 0;
            self.property_control_hover = None;
            self.property_control_pressed = None;
            self.property_amount_repeat.cancel();
            // 4021f8..402214 starts the Offer Price at the new block's guide
            // price whenever the selected block changes.
            self.property_amount_initialized = false;
            if category.is_some() {
                self.refresh_property_offer();
            }
            self.dirty = true;
        }
    }
    /// 4024b0 retains compatible report/mode choices on selection. Native
    /// report 5 is represented by tab 1 only on the special property pages.
    pub fn enter_property(&mut self, category: usize, special: bool, information_only: bool) {
        let incompatible_report = self.property_tab != 0
            && (self.special != special || special && self.property_tab != 1);
        self.select(Some(category));
        self.special = special;
        if incompatible_report
            || information_only
                && (self.property_tab != 0 || self.property_offer_open || self.property_rights_open)
        {
            self.property_tab = 0;
            self.details = false;
            self.close_property_offer();
            self.close_property_rights();
        }
    }
    /// Apply the authoritative 41ed10 status projection after selection and
    /// every session update, including rejected admission and auction cleanup.
    pub fn apply_property_status(&mut self, locked_categories: &[usize]) {
        let caption =
            openmt2001::property_status::selection_caption(self.category, locked_categories);
        if self.selection_caption != caption {
            self.selection_caption = caption;
            self.dirty = true;
            if caption.is_some() {
                // 4053a0 exits the offer/rights submode while retaining the
                // selected report tab. Planning/adjustment exit in Intro.
                self.property_offer_open = false;
                self.property_rights_open = false;
                self.property_inspection = None;
                self.rights_inspection = None;
                self.property_request = None;
                self.rights_request = None;
                self.rights_open_category = None;
                self.property_control_hover = None;
                self.property_control_pressed = None;
                self.report_scroll.cancel();
                self.property_amount_repeat.cancel();
            }
        }
    }
    pub fn selection_caption(&self) -> Option<u32> {
        self.selection_caption
    }
    pub fn pointer(&mut self, point: Option<[i32; 2]>, buttons: &[[f32; 4]]) {
        let hover = point.and_then(|[x, y]| {
            let (x, y) = (x as f32 * 0.5, y as f32 * 0.5);
            buttons
                .iter()
                .take(if self.property_tab_count == 0 {
                    2
                } else {
                    self.property_tab_count
                })
                .position(|&[l, t, r, b]| x >= l && x <= r && y >= t && y <= b)
        });
        self.dirty |= hover != self.hover;
        self.hover = hover;
    }
    pub fn mouse(&mut self, down: bool) -> bool {
        self.mouse_with_rights_admission(down, true)
    }
    /// Native 43e800 excludes disabled children from hit testing. Tutorial
    /// control 91 owns the Activate Building Rights child; a visible message
    /// alone does not enable its click after DisableAllControls.
    pub fn mouse_with_rights_admission(&mut self, down: bool, rights_enabled: bool) -> bool {
        if !down {
            self.property_amount_repeat.cancel();
        }
        if self.report_scroll.mouse(down, &mut self.scroll) {
            self.dirty = true;
            return true;
        }
        if !rights_enabled {
            if self.property_control_hover == Some(102) {
                self.property_control_hover = None;
            }
            if self.property_control_pressed == Some(102) {
                self.property_control_pressed = None;
            }
        }
        if self.property_control_hover.is_some() || self.property_control_pressed.is_some() {
            if down {
                self.property_control_pressed = self.property_control_hover;
                if self.property_control_pressed == Some(PROPERTY_TITLE_CONTROL) {
                    // The title keeps 442600's mode 2: 443360 publishes on
                    // press. Dragging outside cannot cancel this selection.
                    self.property_reselect = self.category;
                    self.refresh_property_offer();
                }
                if let Some(control @ (100 | 101)) = self.property_control_pressed {
                    self.property_amount_repeat.press();
                    self.amount_service_tick = self.ui_tick;
                    self.adjust_property_amount(control == 101);
                }
            } else if let Some(control) = self.property_control_pressed.take()
                && self.property_control_hover == Some(control)
            {
                match control {
                    9 => {
                        self.close_property_offer();
                        self.close_property_rights();
                    }
                    11 => {
                        if self.property_rights_open {
                            self.close_property_rights();
                        } else if let Some(category) = self.category {
                            self.open_property_rights(category, 0);
                        }
                    }
                    102 => self.activate_property_rights(),
                    10 => {
                        if self.property_offer_open {
                            self.close_property_offer();
                        } else if let Some(category) = self.category {
                            self.open_property_offer(category);
                        }
                    }
                    33 | 34 => {
                        if self.property_tab == 2 {
                            self.previous_profit = !self.previous_profit;
                        }
                        if self.property_tab == 3 {
                            self.previous_efficiency = !self.previous_efficiency;
                        }
                        self.scroll = 0;
                    }
                    35 => self.submit_property_offer(),
                    _ => (),
                }
                // 0x41fc80 publishes mode/report events9..19 and period
                // events33/34. Confirm35 only submits the offer (0x41ffdf);
                // the prepared announcement later publishes61 (0x41d794).
                if matches!(control, 9..=19 | 33 | 34) {
                    self.tutorial_activated = Some(control);
                }
            }
            self.dirty = true;
            return true;
        }
        if self.row_hover.is_some() || self.row_pressed.is_some() {
            if down {
                self.row_pressed = self.row_hover;
            } else if self.row_pressed.take() == self.row_hover {
                self.requested_slot = self.row_hover;
                if self.requested_slot.is_some() {
                    self.tutorial_activated = Some(6);
                }
            }
            self.dirty = true;
            return true;
        }
        let consumed = self.hover.is_some() || self.pressed.is_some();
        if down {
            self.pressed = self.hover;
        } else if let Some(button) = self.pressed.take()
            && self.hover == Some(button)
        {
            self.details = button == 1;
            self.property_tab = button;
            self.scroll = 0;
            self.report_scroll.cancel();
            // Original41ffc4 dispatches MPP_INFO1 + the selected tab.
            self.tutorial_activated = Some(15 + button as u32);
        }
        self.dirty |= consumed;
        consumed
    }
    pub fn tutorial_control_pressed(&self) -> bool {
        self.report_scroll.pressed.is_some()
            || self.pressed.is_some()
            || self.row_pressed.is_some()
            || self.property_control_pressed.is_some()
    }
    pub fn take_tutorial_control(&mut self) -> Option<u32> {
        self.tutorial_activated.take()
    }
    pub fn take_property_reselect(&mut self) -> Option<usize> {
        self.property_reselect.take()
    }
    pub fn cancel_press(&mut self) {
        self.cancel_amount_press();
        self.property_control_pressed = None;
        self.row_pressed = None;
        self.pressed = None;
    }
    /// Stop a held amount arrow at release, wherever that release is routed.
    pub fn end_amount_repeat(&mut self) {
        self.property_amount_repeat.cancel();
    }
    pub fn cancel_amount_press(&mut self) {
        self.property_amount_repeat.cancel();
        if matches!(self.property_control_pressed, Some(100 | 101)) {
            self.property_control_pressed = None;
            self.dirty = true;
        }
    }
    /// The property spinner's children use mode 4 (42ec20/443360). While one
    /// is held, 0x43c8e0 keeps it as the target (0x443350), so dragging off
    /// does not stop it; release or losing the panel cancels it.
    pub fn held_update(&mut self) {
        if !self.property_offer_open
            || self.property_panel.visible == 0
            || self.property_panel.amount_visible == 0
        {
            self.property_amount_repeat.cancel();
        } else if let Some(control @ (100 | 101)) = self.property_control_pressed
            && self.property_amount_repeat.held()
        {
            self.adjust_property_amount(control == 101);
        }
    }
    /// The held amount arrow is serviced by the central 50 Hz counter, as in
    /// the original, not once per redraw: replay the ticks elapsed since the
    /// last service (bounded, so a stalled frame cannot run the amount away).
    pub fn service_held(&mut self) {
        let ticks = self
            .ui_tick
            .wrapping_sub(self.amount_service_tick)
            .min(ui::HELD_CATCH_UP_TICKS);
        self.amount_service_tick = self.ui_tick;
        if ticks == 0 {
            // No tick elapsed: only the loss-of-panel cancellation applies.
            if !self.property_offer_open
                || self.property_panel.visible == 0
                || self.property_panel.amount_visible == 0
            {
                self.property_amount_repeat.cancel();
            }
            return;
        }
        for _ in 0..ticks {
            self.held_update();
        }
    }
    /// Original402390 toggles the Lease/Sell mode without reconstructing the
    /// numeric widget. Native404d90 then refreshes its retained amount/ranges.
    pub fn open_property_offer(&mut self, category: usize) {
        self.select(Some(category));
        self.close_property_rights();
        self.report_scroll.cancel();
        self.property_offer_open = true;
        self.property_error = None;
        // Original402d10 hides both children before404d90 and401300 display.
        self.property_panel.visible = 0;
        self.property_panel.amount_visible = 0;
        self.property_panel.action_visible = 0;
        self.property_request = Some(PropertyRequest {
            category: category as u32,
            panel: self.property_panel,
            submit: false,
            initialize_amount: !self.property_amount_initialized,
        });
        self.dirty = true;
    }
    /// 0x424600 explicitly restores mode zero through 0x404b50 after a
    /// successful build or Cancel, preserving the selected report tab.
    pub fn restore_property_information(&mut self) {
        self.close_property_offer();
        self.close_property_rights();
        self.property_error = None;
    }
    pub fn close_property_offer(&mut self) {
        self.property_amount_repeat.cancel();
        self.property_offer_open = false;
        self.property_request = None;
        self.dirty = true;
    }
    pub fn open_property_rights(&mut self, category: usize, panel_mode: u8) {
        self.select(Some(category));
        self.close_property_offer();
        self.report_scroll.cancel();
        self.property_rights_open = true;
        self.property_rights_mode = panel_mode;
        self.rights_inspection = None;
        self.rights_open_category = None;
        self.property_error = None;
        self.rights_request = Some(RightsRequest {
            category: category as u32,
            panel_mode,
            activate: false,
        });
        self.dirty = true;
    }
    pub fn close_property_rights(&mut self) {
        self.property_rights_open = false;
        self.rights_request = None;
        self.rights_open_category = None;
        self.dirty = true;
    }
    pub fn property_rights_open(&self) -> bool {
        self.property_rights_open
    }
    pub fn property_rights_state(&self) -> Option<&openmt2001::property_rights::Inspection> {
        self.rights_inspection.as_ref()
    }
    pub fn take_rights_request(&mut self) -> Option<RightsRequest> {
        self.rights_request.take()
    }
    pub fn take_rights_open(&mut self) -> Option<usize> {
        let category = self.rights_open_category.take();
        if category.is_some() {
            self.close_property_rights();
        }
        category
    }
    pub fn apply_rights_inspection(
        &mut self,
        category: u32,
        result: Result<openmt2001::property_rights::Inspection, String>,
    ) {
        if self.category != Some(category as usize) || !self.property_rights_open {
            return;
        }
        match result {
            Ok(inspection) => {
                self.rights_open_category = inspection.open.then_some(category as usize);
                self.rights_inspection = Some(inspection);
                self.property_error = None;
            }
            Err(error) => self.property_error = Some(error),
        }
        self.dirty = true;
    }
    fn activate_property_rights(&mut self) {
        if self.property_rights_open
            && self.rights_inspection.is_some_and(|i| i.activate_visible)
            && let Some(category) = self.category
        {
            self.rights_request = Some(RightsRequest {
                category: category as u32,
                panel_mode: self.property_rights_mode,
                activate: true,
            });
        }
    }
    pub fn refresh_property_offer(&mut self) {
        if self.rights_request.is_none()
            && self.property_rights_open
            && let Some(category) = self.category
        {
            self.rights_request = Some(RightsRequest {
                category: category as u32,
                panel_mode: self.property_rights_mode,
                activate: false,
            });
        }
        if self.property_request.is_none()
            && self.property_offer_open
            && let Some(category) = self.category
        {
            self.property_request = Some(PropertyRequest {
                category: category as u32,
                panel: self.property_panel,
                submit: false,
                initialize_amount: !self.property_amount_initialized,
            });
        }
    }
    pub fn property_offer_open(&self) -> bool {
        self.property_offer_open
    }
    pub fn property_panel_state(&self) -> Option<&openmt2001::session::property::Inspection> {
        self.property_inspection.as_ref()
    }
    pub fn take_property_request(&mut self) -> Option<PropertyRequest> {
        self.property_request.take()
    }
    /// Responses carry the request identity, so switching blocks during a
    /// worker operation cannot apply its panel or error to the new selection.
    pub fn apply_property_inspection(
        &mut self,
        category: u32,
        result: Result<openmt2001::session::property::Inspection, String>,
    ) {
        if self.category != Some(category as usize) || !self.property_offer_open {
            return;
        }
        match result {
            Ok(mut inspection) if inspection.category == category => {
                // A reply may describe an earlier pulse. Keep newer local
                // steps (or the queued submit) while accepting refreshed limits.
                if let Some(request) = &mut self.property_request
                    && !request.initialize_amount
                {
                    if inspection.panel.visible != 0 && inspection.panel.amount_visible != 0 {
                        inspection.panel.amount =
                            self.property_panel.amount.max(inspection.panel.minimum);
                    }
                    request.panel = inspection.panel;
                }
                self.property_panel = inspection.panel;
                self.property_inspection = Some(inspection);
                self.property_error = None;
                self.property_amount_initialized = true;
            }
            Ok(_) => return,
            Err(error) => self.property_error = Some(error),
        }
        self.dirty = true;
    }
    pub fn property_error(&self) -> Option<&str> {
        self.property_error.as_deref()
    }
    pub fn property_control_enabled(&self, control: u32) -> bool {
        control != 100 || !self.property_decrement_disabled
    }
    pub fn property_control_pointer(&mut self, control: Option<u32>) {
        let control = control.filter(|&id| self.property_control_enabled(id));
        self.dirty |= self.property_control_hover != control;
        self.property_control_hover = control;
        if control.is_some() || self.property_offer_open {
            self.hover = None;
            self.row_hover = None;
        }
    }
    pub fn property_control_selected(&self, control: u32) -> bool {
        self.property_control_pressed == Some(control)
    }
    pub fn adjust_property_amount(&mut self, increase: bool) {
        if !self.property_offer_open
            || self.property_panel.visible == 0
            || self.property_panel.amount_visible == 0
            || (!self.property_control_enabled(if increase { 101 } else { 100 })
                && self.property_control_pressed != Some(100))
        {
            return;
        }
        let panel = &mut self.property_panel;
        let delta = if increase { panel.step } else { -panel.step };
        panel.amount = if increase {
            (panel.amount + delta).min(panel.maximum)
        } else {
            (panel.amount + delta).max(panel.minimum)
        };
        if increase {
            self.property_decrement_disabled = false;
        } else if panel.amount <= panel.minimum {
            // 0x42efe0 disables new hits and changes the image; 0x443350
            // retains an already captured child until its release.
            self.property_decrement_disabled = true;
            if self.property_control_hover == Some(100) {
                self.property_control_hover = None;
            }
        }
        if let Some(inspection) = &mut self.property_inspection {
            inspection.panel = *panel;
        }
        if let Some(category) = self.category {
            self.property_request = Some(PropertyRequest {
                category: category as u32,
                panel: *panel,
                submit: false,
                initialize_amount: false,
            });
        }
        self.dirty = true;
    }
    pub fn submit_property_offer(&mut self) {
        if let Some(inspection) = self.property_inspection
            && inspection.panel.visible != 0
            && inspection.panel.action_visible != 0
            && let Some(category) = self.category
        {
            self.property_request = Some(PropertyRequest {
                category: category as u32,
                panel: self.property_panel,
                submit: true,
                initialize_amount: false,
            });
            self.dirty = true;
        }
    }
    pub fn title(&self, utility: Option<usize>) -> usize {
        if self.details {
            utility.map_or(1812, |utility| 1806 + utility)
        } else {
            28
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn planning_exit_restores_information_and_preserves_selected_report() {
        for offer in [false, true] {
            let mut view = super::View::default();
            view.select(Some(3));
            view.property_tab = 2;
            if offer {
                view.open_property_offer(3);
            } else {
                view.open_property_rights(3, 0);
            }
            view.restore_property_information();
            assert!(!view.property_offer_open());
            assert!(!view.property_rights_open());
            assert!(view.take_property_request().is_none());
            assert!(view.take_rights_request().is_none());
            view.apply_property_inspection(3, Err("Synthetic refusal".into()));
            view.apply_rights_inspection(3, Err("Synthetic refusal".into()));
            assert!(view.property_error.is_none());
            assert_eq!(view.category, Some(3));
            assert_eq!(view.property_tab, 2);
            assert!(view.dirty);
        }
    }

    #[test]
    fn city_press_click_property_tabs_controls_and_links_only() {
        let mut view = super::View::default();
        assert_eq!(view.click_target(), None);
        for id in [9, 10, 11, 33, 34, 35, 100, 101, 102] {
            view.property_control_pointer(Some(id));
            assert_eq!(view.click_target(), Some(id as usize));
        }
        view.property_control_pointer(None);
        for tab in 0..5 {
            view.hover = Some(tab);
            assert_eq!(view.click_target(), Some(15 + tab));
        }
        view.hover = None;
        view.row_hover = Some(23);
        assert_eq!(view.click_target(), Some(1023));
        view.select(Some(2));
        assert_eq!(
            view.click_target(),
            None,
            "new selection clears old controls"
        );
    }

    use super::*;

    #[test]
    fn block_report_blink_invalidates_retained_panel_at_phase_boundaries() {
        for tab in 0..5 {
            let mut view = View::default();
            view.select(Some(2));
            view.property_tab = tab;
            for (tick, changed) in [
                (0, false),
                (16, false),
                (17, true),
                (18, false),
                (31, false),
                (32, true),
            ] {
                view.dirty = false;
                view.observe_report_tick(tick);
                assert_eq!(view.report_tick(), tick);
                assert_eq!(view.dirty, changed && matches!(tab, 2 | 3));
            }
            for overlay in 0..3 {
                view.property_offer_open = overlay == 0;
                view.property_rights_open = overlay == 1;
                view.selection_caption = (overlay == 2).then_some(58);
                view.dirty = false;
                view.observe_report_tick(17);
                assert!(!view.dirty);
                view.observe_report_tick(32);
                assert!(!view.dirty);
            }
            view.select(None);
            view.dirty = false;
            view.observe_report_tick(17);
            assert!(!view.dirty);
        }
    }

    fn offer_view() -> View {
        let mut view = View::default();
        view.open_property_offer(0);
        view.take_property_request();
        view.apply_property_inspection(
            0,
            Ok(openmt2001::session::property::Inspection {
                category: 0,
                owned: false,
                panel: openmt2001::property_offer::Panel {
                    visible: 1,
                    amount_visible: 1,
                    action_visible: 1,
                    amount: 2000.,
                    ..Default::default()
                },
                submitted: false,
            }),
        );
        view
    }
    /// Hold the amount's increase arrow with a fake 50 Hz clock; `frames` are
    /// the redraw times in ms. Returns the steps taken before and after release.
    fn held_amount_run(frames: &[u32], release_ms: u32) -> (u32, u32) {
        let mut view = offer_view();
        view.property_panel.step = 1.;
        view.property_panel.minimum = 0.;
        view.property_panel.maximum = 1.0e9;
        view.property_panel.amount = 1000.;
        let base = 5000u32;
        view.ui_tick = base;
        view.property_control_pointer(Some(101));
        assert!(view.mouse(true));
        let (mut before, mut released) = (0, false);
        for &now in frames {
            if now >= release_ms && !released {
                released = true;
                view.mouse(false);
            }
            view.ui_tick = base + now / 20;
            view.service_held();
            if !released {
                before = (view.property_panel.amount - 1000.) as u32;
            }
        }
        (before, (view.property_panel.amount - 1000.) as u32)
    }

    #[test]
    fn held_amount_arrow_steps_follow_ticks_not_frames() {
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        for frame_ms in [20, 40, 100, 167, 250, 333] {
            let frames: Vec<u32> = (1..=7000 / frame_ms).map(|n| n * frame_ms).collect();
            let last_before = *frames.iter().rev().find(|&&t| t < 3000).unwrap();
            let (before, after) = held_amount_run(&frames, 3000);
            // The press step plus one step per held tick after the delay.
            assert_eq!(
                before,
                1 + (last_before / 20).saturating_sub(pause),
                "{frame_ms} ms frames: steps in a 3 s hold"
            );
            assert_eq!(
                before, after,
                "{frame_ms} ms frames: release ends the repeat"
            );
        }
    }

    #[test]
    fn stalled_frame_cannot_run_a_held_amount_arrow_away() {
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        let mut frames: Vec<u32> = (1..=50).map(|n| n * 20).collect();
        frames.push(31_000);
        let (before, _) = held_amount_run(&frames, 40_000);
        let normal = 1 + 50 - pause;
        assert!(
            before > normal && before <= normal + ui::HELD_CATCH_UP_TICKS,
            "a 30 s stall adds at most one bounded catch-up, got {before}"
        );
    }

    #[test]
    fn property_amount_above_maximum_keeps_directional_clamps_and_pending_reply() {
        let mut view = offer_view();
        let mut reply = *view.property_panel_state().unwrap();
        reply.panel.minimum = 287_600.;
        reply.panel.amount = 288_200.;
        view.apply_property_inspection(0, Ok(reply));
        view.property_control_pointer(Some(100));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, 288_100.);
        // An older response keeps the newer amount, above the arrow maximum.
        view.apply_property_inspection(0, Ok(reply));
        assert_eq!(view.property_panel.amount, 288_100.);
        assert_eq!(view.property_request.unwrap().panel.amount, 288_100.);
        for _ in 0..20 {
            view.held_update();
        }
        assert_eq!(view.property_panel.amount, 287_600.);
        view.mouse(false);
        view.property_control_pointer(Some(101));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, reply.panel.maximum);
        view.mouse(false);
        // A decrement jumps back to the minimum without clamping to maximum.
        view.property_control_pointer(Some(100));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, 287_600.);
        view.mouse(false);
        view.property_control_pointer(Some(35));
        view.mouse(true);
        view.mouse(false);
        let submitted = view.take_property_request().unwrap();
        assert!(submitted.submit);
        assert_eq!(submitted.panel.amount, 287_600.);
    }

    #[test]
    fn property_decrement_disables_new_hits_but_keeps_its_captured_repeat() {
        let mut view = offer_view();
        view.property_panel.amount = 1100.;
        view.property_control_pointer(Some(100));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, 1000.);
        view.take_property_request().unwrap();
        for _ in 0..30 {
            view.held_update();
        }
        assert_eq!(view.take_property_request().unwrap().panel.amount, 1000.);
        assert!(view.property_control_selected(100));
        view.mouse(false);
        view.held_update();
        assert!(
            view.take_property_request().is_none(),
            "release ends repeat"
        );
        view.property_control_pointer(Some(100));
        assert_eq!(
            view.property_control_hover, None,
            "disabled child is not hoverable"
        );
        assert!(!view.mouse(true));
        view.mouse(false);
        view.property_control_pointer(Some(101));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, 1100.);
        view.mouse(false);
        view.property_control_pointer(Some(100));
        assert_eq!(view.property_control_hover, Some(100));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, 1000.);
    }

    #[test]
    fn property_decrement_keeps_an_assigned_minimum_above_the_upper_bound() {
        let mut view = offer_view();
        view.property_panel.amount = 176500.;
        view.property_panel.minimum = 176500.;
        view.property_panel.maximum = 100000.;
        view.property_control_pointer(Some(100));
        assert!(view.mouse(true));
        assert_eq!(view.property_panel.amount, 176500.);
        view.mouse(false);
        view.property_control_pointer(Some(35));
        view.mouse(true);
        view.mouse(false);
        let request = view.take_property_request().unwrap();
        assert!(request.submit);
        assert_eq!(request.panel.amount, 176500.);
    }

    #[test]
    fn property_amount_arrows_press_repeat_and_release() {
        for (control, delta) in [(100, -100.), (101, 100.)] {
            let mut view = offer_view();
            view.property_control_pointer(Some(control));
            assert!(view.mouse(true));
            assert_eq!(view.property_panel.amount, 2000. + delta);
            assert!(!view.take_property_request().unwrap().submit);
            for _ in 0..10 {
                view.held_update();
                assert_eq!(view.property_panel.amount, 2000. + delta);
                assert!(view.take_property_request().is_none());
            }
            view.held_update();
            view.held_update();
            assert_eq!(view.property_panel.amount, 2000. + 3. * delta);
            assert_eq!(
                view.take_property_request().unwrap().panel,
                view.property_panel
            );
            view.mouse(false);
            view.held_update();
            assert_eq!(view.property_panel.amount, 2000. + 3. * delta);
            assert!(view.take_property_request().is_none());
            assert!(view.take_tutorial_control().is_none());
        }
    }
    #[test]
    fn property_amount_hold_keeps_stepping_off_arrow_and_cancels_with_panel() {
        let mut view = offer_view();
        view.property_control_pointer(Some(101));
        view.mouse(true);
        for _ in 0..10 {
            view.held_update();
        }
        assert_eq!(view.property_panel.amount, 2100.);
        // The pressed arrow stays captured over nothing, the other arrow and
        // the submit button, and keeps its own direction.
        for (step, hover) in [None, Some(100), Some(35)].into_iter().enumerate() {
            view.property_control_pointer(hover);
            view.held_update();
            assert_eq!(view.property_panel.amount, 2200. + 100. * step as f32);
        }
        view.property_control_pointer(None);
        view.mouse(false);
        view.property_control_pointer(Some(101));
        view.held_update();
        assert_eq!(view.property_panel.amount, 2400.);
        // A release another panel consumes still ends the repeat.
        let mut view = offer_view();
        view.property_control_pointer(Some(101));
        view.mouse(true);
        view.end_amount_repeat();
        for _ in 0..20 {
            view.held_update();
        }
        assert_eq!(view.property_panel.amount, 2100.);
        for cancel in 0..4 {
            let mut view = offer_view();
            view.property_control_pointer(Some(101));
            view.mouse(true);
            match cancel {
                0 => view.cancel_press(),
                1 => view.close_property_offer(),
                2 => view.select(Some(1)),
                _ => view.apply_property_status(&[0]),
            }
            for _ in 0..20 {
                view.held_update();
            }
            assert_eq!(view.property_panel.amount, 2100.);
        }
    }
    #[test]
    fn property_amount_repeat_retains_clamps_and_queued_submit_across_reply() {
        for (control, start, limit) in [(100, 1100., 1000.), (101, 99900., 100000.)] {
            let mut view = offer_view();
            view.property_panel.amount = start;
            view.property_control_pointer(Some(control));
            view.mouse(true);
            for _ in 0..20 {
                view.held_update();
            }
            assert_eq!(view.property_panel.amount, limit);
            view.mouse(false);
        }
        let mut view = offer_view();
        view.property_control_pointer(Some(101));
        view.mouse(true);
        let first = view.take_property_request().unwrap();
        for _ in 0..12 {
            view.held_update();
        }
        view.mouse(false);
        view.property_control_pointer(Some(35));
        view.mouse(true);
        assert!(
            !view.property_request.unwrap().submit,
            "submit waits for release"
        );
        view.mouse(false);
        let mut reply = *view.property_panel_state().unwrap();
        reply.panel = first.panel;
        view.apply_property_inspection(0, Ok(reply));
        assert_eq!(view.property_panel.amount, 2300.);
        let submit = view.take_property_request().unwrap();
        assert!(submit.submit);
        assert_eq!(submit.panel.amount, 2300.);
        assert!(view.take_tutorial_control().is_none());
    }
    #[test]
    #[ignore = "private original railroad report oracle"]
    fn matches_native_railroad_report() {
        let b = std::fs::read(openmt2001::fixtures::path("NATIVE_RAILROAD_REPORT")).unwrap();
        assert_eq!(&b[..8], b"MTRAILR1");
        let mut at = 8;
        let word = |at: &mut usize| {
            let n = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            n
        };
        for _ in 0..word(&mut at) {
            let station = word(&mut at) as usize;
            let total = f32::from_bits(word(&mut at));
            let freight = f32::from_bits(word(&mut at));
            let details = word(&mut at) != 0;
            let expected = (0..word(&mut at))
                .map(|_| word(&mut at))
                .collect::<Vec<_>>();
            let mut report = Railroads {
                totals: [0.; 4],
                freight,
            };
            report.totals[station] = total;
            assert_eq!(
                report
                    .amounts(station, details)
                    .unwrap()
                    .into_iter()
                    .map(f32::to_bits)
                    .collect::<Vec<_>>(),
                expected,
                "{station} {total} {freight} {details}"
            );
        }
        assert_eq!(at, b.len());
    }
    #[test]
    #[ignore = "private original utility controls oracle"]
    fn matches_native_utility_controls() {
        let b = std::fs::read(openmt2001::fixtures::path("NATIVE_UTILITY_CONTROLS")).unwrap();
        assert_eq!(&b[..8], b"MTUPCTRL");
        let mut at = 8;
        let word = |at: &mut usize| {
            let n = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            n
        };
        for _ in 0..word(&mut at) {
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let dimensions = std::array::from_fn(|_| word(&mut at));
            let layout = crate::ui::mpp_modes(bounds, dimensions).unwrap();
            assert_eq!(word(&mut at), 6);
            for rect in layout.buttons[..5]
                .iter()
                .chain(std::iter::once(&layout.header))
                .chain(layout.icons[..2].iter())
            {
                assert_eq!(
                    rect.map(f32::to_bits),
                    std::array::from_fn(|_| word(&mut at))
                );
            }
            assert_eq!(
                [291, 1157, 301, 1806],
                std::array::from_fn(|_| word(&mut at))
            );
        }
        for _ in 0..word(&mut at) {
            let utility = word(&mut at) as usize;
            let button = word(&mut at) as usize;
            let mode = word(&mut at);
            let details = word(&mut at);
            let title = word(&mut at);
            let mut view = View::default();
            view.select(Some(utility));
            let layout = crate::ui::mpp_modes([30., 29., 190., 300.], [25, 25]).unwrap();
            let [l, t, r, b] = layout.buttons[button];
            view.pointer(Some([(l + r) as i32, (t + b) as i32]), &layout.buttons);
            assert!(view.mouse(true));
            assert!(view.mouse(false));
            assert_eq!(view.take_tutorial_control(), Some(15 + button as u32));
            assert_eq!(view.details, details != 0);
            assert_eq!(
                if view.details {
                    if utility == 8 { 1 } else { 5 }
                } else {
                    0
                },
                mode
            );
            assert_eq!(
                if utility == 8 && view.details {
                    1402
                } else {
                    view.title((utility < 4).then_some(utility)) as u32
                },
                title
            );
            view.mouse(true);
            view.pointer(None, &layout.buttons);
            view.mouse(false);
            assert_eq!(view.take_tutorial_control(), None);
            assert_eq!(
                view.details,
                details != 0,
                "release outside cannot change report"
            );
            view.select(Some(utility + 1));
            assert_eq!(view.details, details != 0);
        }
        assert_eq!(at, b.len());
    }
    #[test]
    fn property_scroll_capture_consumes_mouse_without_selecting_rows_or_tabs() {
        use property_scroll::{Control, Layout};
        let mut view = View::default();
        view.select(Some(1));
        view.property_tab = 1;
        view.details = true;
        let layout = Layout::new([30., 40., 190., 320.], 16., false, 60);
        view.report_scroll
            .pointer(Some(layout), 1, Some([182., 312.]), &mut view.scroll);
        // A linked row beneath an indicator must never receive its click.
        view.row_hover = Some(123);
        assert!(view.mouse(true));
        assert_eq!(view.scroll, 1);
        assert!(view.tutorial_control_pressed());
        view.report_scroll
            .pointer(Some(layout), 1, Some([500., 500.]), &mut view.scroll);
        assert!(view.mouse(false));
        assert_eq!(view.report_scroll.pressed, None);
        assert_eq!(view.requested_slot, None);
        assert_eq!(view.take_tutorial_control(), None);
        assert_eq!(view.property_tab, 1);
        view.row_hover = None;
        view.report_scroll
            .pointer(Some(layout), 1, Some([182., 200.]), &mut view.scroll);
        assert_eq!(view.report_scroll.hover, Some(Control::Track));
        view.mouse(true);
        view.select(Some(2));
        assert_eq!(view.report_scroll.pressed, None);
        assert_eq!(view.scroll, 1);
    }
    #[test]
    fn utility_owner_section_keeps_the_full_font3_row_pitch() {
        let layout = Layout::new([31., 32., 187., 320.]);
        assert_eq!(layout.line(0, false), [32., 73., 184., 83.]);
        assert_eq!(layout.line(1, true), [34., 84., 182., 94.]);
        // A three-line explanation puts the four projections on rows 8 through 11
        // and the Utility Owners band on row 13, ending at row 14's origin.
        assert_eq!(layout.heading(13), [32., 217., 184., 227.]);
        assert_eq!(layout.line(14, false)[1], 227.);
    }
    #[test]
    #[ignore = "private original utility widget setup/draw oracle"]
    fn matches_native_utility_style() {
        let b = std::fs::read(openmt2001::fixtures::path("NATIVE_UTILITY_STYLE")).unwrap();
        assert_eq!(&b[..8], b"MTUSTYL1");
        let mut at = 8;
        let word = |at: &mut usize| {
            let n = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            n
        };
        for _ in 0..word(&mut at) {
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let layout = Layout::new(bounds);
            assert_eq!(
                layout.bounds.map(f32::to_bits),
                std::array::from_fn(|_| word(&mut at))
            );
            // Font, horizontal inset, vertical inset, alignment for each column.
            assert_eq!(
                [3, 1, 3, 0, 3, 3, 3, 2],
                std::array::from_fn(|_| word(&mut at))
            );
            for _ in 0..3 {
                let next_row = word(&mut at) as usize;
                let mut expected: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
                // This setup oracle stubs 4406a0 and injects pitch10 before
                // 430e60 draws its headings. Real font3 layout uses pitch11.
                let advance = next_row as f32;
                expected[1] += advance;
                expected[3] += advance;
                assert_eq!(layout.heading(next_row - 1), expected);
                assert_eq!(word(&mut at), 0.5f32.to_bits());
                assert_eq!([0xff01762f; 4], std::array::from_fn(|_| word(&mut at)));
            }
        }
        assert_eq!(at, b.len());
    }
    #[test]
    #[ignore = "private original utility report oracle"]
    fn matches_native_utility_report() {
        let path = openmt2001::fixtures::path("NATIVE_UTILITY_REPORT");
        let b = std::fs::read(&path).unwrap();
        assert_eq!(&b[..8], b"MTUTILR1");
        let exe = std::fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let mut at = 8;
        let word = |at: &mut usize| {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v
        };
        let count = word(&mut at);
        for _ in 0..count {
            let n = word(&mut at) as usize;
            let name = std::str::from_utf8(&b[at..at + n]).unwrap();
            at += n + 32;
            let file = ["OPENMT2001_SAVE_ONE", "OPENMT2001_SAVE_TWO"]
                .into_iter()
                .map(openmt2001::fixtures::path)
                .find(|p| p.file_name().unwrap() == name)
                .unwrap_or_else(|| path.parent().unwrap().join(name));
            let save = std::fs::read(file).unwrap();
            let report = Report::from_save(&SaveFile::parse(&save).unwrap(), &image).unwrap();
            let utility = word(&mut at) as usize;
            let details = word(&mut at) != 0;
            let owner = word(&mut at) as usize;
            let n = word(&mut at);
            let expected = (0..n).map(|_| word(&mut at)).collect::<Vec<_>>();
            let actual = report
                .amounts(utility, details, owner)
                .unwrap()
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{name} {utility} {details} {owner}");
        }
        assert_eq!(at, b.len());
    }
    #[test]
    fn property_title_reselects_same_category_and_refreshes_retained_mode() {
        for mode in 0..3 {
            let mut view = View::default();
            view.select(Some(7));
            view.property_tab = 3;
            view.previous_efficiency = true;
            if mode == 1 {
                view.open_property_offer(7);
                view.take_property_request();
            } else if mode == 2 {
                view.open_property_rights(7, 0);
                view.take_rights_request();
            }
            for _ in 0..2 {
                view.dirty = false;
                view.property_control_pointer(Some(PROPERTY_TITLE_CONTROL));
                assert!(view.mouse(true));
                assert_eq!(view.take_property_reselect(), Some(7));
                assert!(view.mouse(false));
                assert_eq!(view.take_property_reselect(), None);
                assert!(view.dirty);
                assert_eq!(view.property_tab, 3);
                assert!(view.previous_efficiency);
                assert_eq!(view.property_offer_open(), mode == 1);
                assert_eq!(view.property_rights_open(), mode == 2);
                assert_eq!(view.take_tutorial_control(), None);
                if mode == 1 {
                    let request = view.take_property_request().unwrap();
                    assert_eq!(request.category, 7);
                    assert!(!request.submit);
                } else if mode == 2 {
                    let request = view.take_rights_request().unwrap();
                    assert_eq!(request.category, 7);
                    assert!(!request.activate);
                }
            }
        }
    }
    #[test]
    fn property_title_press_reselects_before_release_outside_or_selection_change() {
        let mut view = View::default();
        view.select(Some(7));
        view.property_control_pointer(Some(PROPERTY_TITLE_CONTROL));
        assert!(view.mouse(true));
        view.property_control_pointer(None);
        assert!(view.mouse(false));
        assert_eq!(view.take_property_reselect(), Some(7));
        assert_eq!(view.take_property_reselect(), None);
        view.property_control_pointer(Some(PROPERTY_TITLE_CONTROL));
        assert!(view.mouse(true));
        assert_eq!(view.take_property_reselect(), Some(7));
        view.select(Some(2));
        view.property_control_pointer(Some(PROPERTY_TITLE_CONTROL));
        assert!(view.mouse(false));
        assert_eq!(view.take_property_reselect(), None);
    }
    #[test]
    fn property_controls_only_publish_original_tutorial_events() {
        for control in 0..=35 {
            let mut view = View::default();
            view.select(Some(0));
            view.property_control_hover = Some(control);
            assert!(view.mouse(true));
            assert!(view.mouse(false));
            let expected = matches!(control, 9..=19 | 33 | 34).then_some(control);
            assert_eq!(view.take_tutorial_control(), expected, "control{control}");
        }
        let mut view = View::default();
        view.open_property_offer(0);
        view.take_property_request();
        view.apply_property_inspection(
            0,
            Ok(openmt2001::session::property::Inspection {
                category: 0,
                owned: false,
                panel: openmt2001::property_offer::Panel {
                    visible: 1,
                    action_visible: 1,
                    ..Default::default()
                },
                submitted: false,
            }),
        );
        view.property_control_hover = Some(35);
        assert!(view.mouse(true));
        assert!(
            view.tutorial_control_pressed(),
            "confirmation remains an admitted control"
        );
        assert!(view.mouse(false));
        assert!(view.take_property_request().unwrap().submit);
        assert_eq!(view.take_tutorial_control(), None);
    }
    #[test]
    fn tutorial_rights_child_requires_its_enabled_control() {
        let mut view = View::default();
        view.open_property_rights(0, 0);
        assert!(!view.take_rights_request().unwrap().activate);
        view.apply_rights_inspection(
            0,
            Ok(openmt2001::property_rights::Inspection {
                message: Some(1202),
                activate_visible: true,
                open: false,
            }),
        );
        view.property_control_hover = Some(102);
        view.mouse_with_rights_admission(true, false);
        view.property_control_hover = Some(102);
        view.mouse_with_rights_admission(false, false);
        assert!(
            view.take_rights_request().is_none(),
            "disabled original tutorial control 91 accepted local child 102"
        );
        view.property_control_hover = Some(102);
        view.mouse_with_rights_admission(true, true);
        view.property_control_hover = Some(102);
        view.mouse_with_rights_admission(false, true);
        assert_eq!(
            view.take_rights_request(),
            Some(RightsRequest {
                category: 0,
                panel_mode: 0,
                activate: true,
            })
        );
        view.property_control_hover = Some(102);
        view.mouse_with_rights_admission(true, true);
        view.property_control_hover = Some(102);
        view.mouse_with_rights_admission(false, false);
        assert!(
            view.take_rights_request().is_none(),
            "a rights child disabled between press and release must not activate"
        );
    }
}

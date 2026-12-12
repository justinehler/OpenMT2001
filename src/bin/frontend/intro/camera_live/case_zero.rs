//! Concrete A child0; all field mutations reach actual retained owners.
//! Exact lifecycle:40a910 exit,40a850 enter,40a7c0 activate,40a9b0 reset,
//! 40a9d0 refresh-when-clear,40aa90 show. No operations.select(None).
use super::case_zero_text::{Fonts, Literals, Text};
use super::property_child::{ListRange, Selector};
use super::{owner::Owner, ui_selection::Selected};

#[derive(Clone, Debug)]
pub enum FlagByte {
    Unwritten,
    // Retained byte value asserted by list construction/reset tests.
    Byte(#[allow(dead_code)] u8),
}
#[derive(Clone, Debug)]
pub struct Entry {
    #[allow(dead_code)] // Native entry bounds stored on list row growth.
    pub bounds: [f32; 5],
    pub shown: u8,
    pub content: u32,
    pub detail: u32,
    pub choice: i32,
}
impl Entry {
    fn pair(&mut self, first: u32, second: u32) {
        self.detail = second;
        self.content = first;
        self.shown = if first != 0 {
            1
        } else {
            u8::from(self.choice != 0 && self.choice != -1)
        };
    }
    fn choice(&mut self, choice: i32) {
        self.choice = choice;
        self.shown = if choice == -1 {
            u8::from(self.content != 0)
        } else {
            1
        };
    }
}
#[derive(Clone, Debug)]
pub struct List<K = u32> {
    #[allow(dead_code)] // Native node identity asserted by tests.
    pub key: K,
    pub bounds: [f32; 4],
    pub shown: u8,
    pub disabled: u8,
    #[allow(dead_code)] // Native selectable-list flag asserted by tests.
    pub flag67c: u8,
    /// Native+13c and+2f0. The native count/stride/window fields alias these
    /// text owners (+2cc,+480,+27c,+284,+2e0); no duplicate list counters.
    pub primary: Text,
    pub secondary: Text,
    pub scratch: Text,
    pub flags: Vec<FlagByte>,
    pub slots: Vec<i32>,
    pub markers: Vec<u32>,
    pub states: Vec<u32>,
    pub entries: Vec<Entry>,
    pub chosen: i32,
    pub value: u32,
}
impl<K: Clone> List<K> {
    pub fn range(&self) -> ListRange {
        ListRange {
            limit480: self.secondary.group.count as i32,
            limit2cc: self.primary.group.count as i32,
            first284: self.primary.visible as i32,
        }
    }
    fn check(&self) -> Result<(), String> {
        let n = self.entries.len();
        if self.flags.len() != n
            || self.slots.len() != n
            || self.markers.len() != n
            || self.states.len() != n
        {
            return Err("case0 actual list capacity arrays disagree".into());
        }
        if n > i32::MAX as usize {
            return Err("case0 list capacity outside signed native loop domain".into());
        }
        Ok(())
    }
    ///42fe90 exact requested=count+1, no geometric growth. The native does
    ///not initialize new flag bytes; Unwritten records that real boundary.
    ///No admitted case0 consumer reads those bytes while flag67c is zero.
    pub(super) fn ensure(&mut self) -> Result<(), String> {
        self.check()?;
        let requested = self
            .primary
            .group
            .count
            .checked_add(1)
            .ok_or("case0 list requested wraps")? as usize;
        if self.entries.len() >= requested {
            return Ok(());
        }
        let old = self.entries.len();
        self.slots.resize(requested, -1);
        self.flags.resize(requested, FlagByte::Unwritten);
        self.markers.resize(requested, 0);
        self.states.resize(requested, 0);
        for row in old..requested {
            let pos = self.primary.pitch.wrapping_mul(row as i32);
            let top = (f64::from(pos) + f64::from(self.primary.scroll) + f64::from(self.bounds[1]))
                as f32;
            let width = self.bounds[2] - self.bounds[0];
            let right = self.bounds[0] + width;
            self.entries.push(Entry {
                bounds: [self.bounds[0], top, right, top + 10., 0.5],
                shown: 0,
                content: 0,
                detail: 0,
                choice: 0,
            });
        }
        Ok(())
    }
    fn sync_selector(&self, selector: &mut Selector) -> Result<(), String> {
        //41f750 always attaches this exact list at selector+15c. Other
        //sources are real nulls written431dd0 and left null by this factory.
        if selector.simple.is_some()
            || selector.text_list.is_some()
            || selector.last_list.is_some()
            || selector.first_list.is_none()
        {
            return Err("case0 selector attachments differ from actual41f750 list binding".into());
        }
        selector.first_list = Some(self.range());
        Ok(())
    }
    ///42f510. The selector's range gets a direct max-count store; no
    ///recalculate call occurs here and the visible/disabled bits are retained.
    pub(super) fn reset(
        &mut self,
        font: &mut Fonts,
        selector: Option<&mut Selector>,
    ) -> Result<(), String> {
        reset_fields(
            &mut self.primary,
            &mut self.secondary,
            &mut self.flags,
            &mut self.slots,
            &mut self.markers,
            &mut self.states,
            &mut self.entries,
            ResetTargets::Installed {
                chosen: &mut self.chosen,
                value: &mut self.value,
            },
            font,
            selector,
        )
    }

    ///4305b0: markers and FIRST text color-array writes, then conditional
    ///metric recomputation, then primary/secondary clear-view in that order.
    fn adjust(
        &mut self,
        font: &mut Fonts,
        old: u32,
        selector: Option<&mut Selector>,
    ) -> Result<(), String> {
        self.ensure()?;
        for row in old..self.primary.group.count {
            self.markers[row as usize] = self.value;
            let color = match self.value {
                0 | 3 => Some(10),
                1 => Some(16),
                2 => Some(0),
                _ => None,
            };
            if let Some(color) = color {
                *self
                    .primary
                    .colors
                    .get_mut(row as usize)
                    .ok_or("case0 marker color capacity")? = color;
            }
        }
        if let Some(selector) = selector {
            let max = (self.primary.group.count as i32).max(self.secondary.group.count as i32);
            if max.wrapping_sub(self.primary.visible as i32) >= 0 {
                self.sync_selector(selector)?;
                selector.recalculate();
            }
        }
        self.primary.clear_view(font)?;
        self.secondary.clear_view(font)
    }
    ///4303d0 (packed) and430340 (literal). Both are actual two-column
    ///producers. Alternative resets only the scratch+4a4 text owner first.
    fn two(
        &mut self,
        font: &mut Fonts,
        literals: &Literals,
        id: Option<u32>,
        selector: Option<&mut Selector>,
    ) -> Result<(), String> {
        if id.is_some() {
            self.scratch.reset(font)?;
        }
        self.ensure()?;
        let old = self.primary.group.count;
        self.value = 2;
        if let Some(id) = id {
            self.primary.append_packed(font, id)?;
        } else {
            self.primary
                .literal(font, &literals.version, &literals.version_numbers)?;
        }
        self.adjust(font, old, selector)?;
        let remaining = self
            .primary
            .group
            .count
            .wrapping_sub(self.secondary.group.count)
            .wrapping_sub(1);
        if remaining as i32 >= 0 {
            for _ in 0..remaining {
                self.secondary.literal(font, &literals.space, &[])?;
            }
        }
        Ok(())
    }
    ///430210 appends one real space row to each existing column. It clears
    ///neither list nor group; that ordering separates version and body rows.
    fn clear_columns(&mut self, font: &mut Fonts, literals: &Literals) -> Result<(), String> {
        self.primary.literal(font, &literals.space, &[])?;
        self.secondary.literal(font, &literals.space, &[])
    }
}
///42f3d0 constructor product before containing42fdf0. It owns exactly
///three Texts; chosen/value have no invented constructor value. The wrapper
///binds its outer node before consuming this through the real layout/reset.
pub(super) struct ListBirth<K> {
    key: K,
    primary: Text,
    secondary: Text,
    scratch: Text,
}
impl<K: Clone> ListBirth<K> {
    pub(super) fn new(key: K) -> Self {
        Self {
            key,
            primary: Text::normal_fields(),
            secondary: Text::normal_fields(),
            scratch: Text::normal_fields(),
        }
    }
    pub(super) fn layout(
        mut self,
        bounds: [f32; 4],
        font: &mut Fonts,
        field18: &mut u32,
    ) -> Result<List<K>, String> {
        self.primary.extent440900(bounds)?;
        self.secondary.extent440900(bounds)?;
        self.scratch.extent440900(bounds)?;
        *field18 = 0; //42fe76, before the actual42f510 reset
        let mut flags = Vec::new();
        let mut slots = Vec::new();
        let mut markers = Vec::new();
        let mut states = Vec::new();
        let mut entries = Vec::new();
        let mut chosen = None;
        let mut value = None;
        reset_fields(
            &mut self.primary,
            &mut self.secondary,
            &mut flags,
            &mut slots,
            &mut markers,
            &mut states,
            &mut entries,
            ResetTargets::Birth {
                chosen: &mut chosen,
                value: &mut value,
            },
            font,
            None,
        )?;
        Ok(List {
            key: self.key,
            bounds,
            shown: 1,
            disabled: 0,
            flag67c: 0,
            primary: self.primary,
            secondary: self.secondary,
            scratch: self.scratch,
            flags,
            slots,
            markers,
            states,
            entries,
            chosen: chosen.ok_or("42f510 chosen first writer missing")?,
            value: value.ok_or("42f510 value first writer missing")?,
        })
    }
}
///Private typed first-writer targets, not a caller-supplied callback.
///Birth None is Unknown until the reached scalar stores in42f510.
enum ResetTargets<'a> {
    Installed {
        chosen: &'a mut i32,
        value: &'a mut u32,
    },
    Birth {
        chosen: &'a mut Option<i32>,
        value: &'a mut Option<u32>,
    },
}
///Single42f510 finite algorithm shared by retained raw and typed birth
///products. Scalar first writers precede row/storage and selector stores.
#[allow(clippy::too_many_arguments)]
fn reset_fields(
    primary: &mut Text,
    secondary: &mut Text,
    flags: &mut [FlagByte],
    slots: &mut [i32],
    markers: &mut [u32],
    states: &mut [u32],
    entries: &mut [Entry],
    targets: ResetTargets<'_>,
    font: &mut Fonts,
    selector: Option<&mut Selector>,
) -> Result<(), String> {
    primary.reset(font)?;
    secondary.reset(font)?;
    match targets {
        ResetTargets::Installed { chosen, value } => {
            *chosen = -1;
            *value = 0;
        }
        ResetTargets::Birth { chosen, value } => {
            *chosen = Some(-1);
            *value = Some(0);
        }
    }
    markers.fill(0);
    for f in flags {
        *f = FlagByte::Byte(0)
    }
    states.fill(0);
    for row in 0..entries.len() {
        entries[row].pair(0, 0);
        entries[row].choice(-1);
        slots[row] = -1;
    }
    if let Some(selector) = selector {
        selector.extent = (primary.group.count as i32).max(secondary.group.count as i32) as f32;
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub struct State {
    pub state: u32,
    pub list: Option<List>,
    pub indicator: Option<Selector>,
    pub literals: Literals,
}
impl State {
    fn set_indicator(&mut self, value: u8) -> Result<(), String> {
        if let Some(indicator) = &mut self.indicator {
            self.list
                .as_ref()
                .ok_or("actual case0 selector requires attached list")?
                .sync_selector(indicator)?;
            indicator.show(value);
        }
        Ok(())
    }
    fn reset_list(&mut self, font: &mut Fonts) -> Result<(), String> {
        self.list
            .as_mut()
            .ok_or("actual case0 mandatory list missing")?
            .reset(font, self.indicator.as_mut())
    }
    fn two(&mut self, font: &mut Fonts, id: Option<u32>) -> Result<(), String> {
        self.list
            .as_mut()
            .ok_or("actual case0 mandatory list missing")?
            .two(font, &self.literals, id, self.indicator.as_mut())
    }
    fn clear_columns(&mut self, font: &mut Fonts) -> Result<(), String> {
        self.list
            .as_mut()
            .ok_or("actual case0 mandatory list missing")?
            .clear_columns(font, &self.literals)
    }
    #[cfg(test)]
    fn reset_local(&mut self) -> Result<(), String> {
        self.state = 0;
        if let Some(list) = &mut self.list {
            list.shown = 0;
        }
        self.set_indicator(0)
    }
    ///Preflight runs actual finite operations on disposable typed state, not
    ///on live UI or Host. It validates all glyphs, ranges, mandatory owners,
    ///native conversion domains and prospective text counts before mutation.
    fn show_check(&self, header: &Text, font: &Fonts) -> Result<(), String> {
        let mut s = self.clone();
        let mut header = header.clone();
        let mut font = font.clone();
        s.show_local(&mut header, &mut font)
    }
    fn show_local(&mut self, header: &mut Text, font: &mut Fonts) -> Result<(), String> {
        header.reset(font)?;
        self.reset_list(font)?;
        header.identifier(font, 0x589)?;
        self.set_indicator(1)?;
        self.two(font, Some(0x58a))?;
        self.two(font, None)?;
        self.clear_columns(font)?;
        self.two(font, Some(0x58c))
    }
}
fn state(view: &impl super::main_panel::Access) -> Result<&State, String> {
    Ok(&view.main()?.case_zero)
}
pub fn exit_check(
    view: &impl super::main_panel::Access,
    _: &Owner,
    _: Option<Selected>,
) -> Result<(), String> {
    let mut copy = state(view)?.clone();
    let mut font = view.fonts()?.clone();
    let mut header = view.main()?.notice_text.clone();
    header.reset(&mut font)?;
    copy.set_indicator(0)
}
pub fn exit(view: &mut impl super::main_panel::Access, owner: &mut Owner) -> Result<(), String> {
    // This transaction copies/tests nullness only; no Selected field is read.
    let current = owner.ui_selection()?.current;
    super::main_panel::transact(view, current, exit_owned)
}
pub fn enter_check(
    view: &impl super::main_panel::Access,
    _: &Owner,
    _: Option<Selected>,
) -> Result<(), String> {
    let mut copy = state(view)?.clone();
    let mut font = view.fonts()?.clone();
    let mut header = view.main()?.notice_text.clone();
    header.reset(&mut font)?;
    copy.set_indicator(0)?;
    copy.show_local(&mut header, &mut font)
}
pub fn enter(view: &mut impl super::main_panel::Access, owner: &mut Owner) -> Result<(), String> {
    // This transaction copies/tests nullness only; no Selected field is read.
    let current = owner.ui_selection()?.current;
    super::main_panel::transact(view, current, enter_owned)
}
pub fn activate_check(
    view: &impl super::main_panel::Access,
    _: &Owner,
    current: Option<Selected>,
) -> Result<(), String> {
    if current.is_none() || state(view)?.state != 0 {
        return Ok(());
    }
    state(view)?.show_check(&view.main()?.notice_text, view.fonts()?)
}
pub fn activate(
    view: &mut impl super::main_panel::Access,
    owner: &mut Owner,
) -> Result<(), String> {
    // This transaction copies/tests nullness only; no Selected field is read.
    let current = owner.ui_selection()?.current;
    super::main_panel::transact(view, current, activate_owned)
}
#[cfg(test)]
pub fn reset_check(
    view: &impl super::main_panel::Access,
    _: &Owner,
    _: Option<Selected>,
) -> Result<(), String> {
    let mut copy = state(view)?.clone();
    copy.reset_local()
}
#[cfg(test)]
pub fn reset(view: &mut impl super::main_panel::Access, owner: &mut Owner) -> Result<(), String> {
    // This transaction copies/tests nullness only; no Selected field is read.
    let current = owner.ui_selection()?.current;
    super::main_panel::transact(view, current, reset_owned)
}
#[cfg(test)]
pub fn refresh_check(
    view: &impl super::main_panel::Access,
    _: &Owner,
    _: Option<Selected>,
) -> Result<(), String> {
    if state(view)?.state != 0 {
        return Ok(());
    }
    let mut copy = state(view)?.clone();
    let mut font = view.fonts()?.clone();
    let mut header = view.main()?.notice_text.clone();
    header.reset(&mut font)?;
    copy.reset_local()?;
    copy.show_local(&mut header, &mut font)
}
#[cfg(test)]
pub fn refresh_when_clear(
    view: &mut impl super::main_panel::Access,
    owner: &mut Owner,
) -> Result<(), String> {
    // This transaction copies/tests nullness only; no Selected field is read.
    let current = owner.ui_selection()?.current;
    super::main_panel::transact(view, current, refresh_when_clear_owned)
}
#[cfg(test)]
pub fn show_check(
    view: &impl super::main_panel::Access,
    _: &Owner,
    _: Option<Selected>,
) -> Result<(), String> {
    state(view)?.show_check(&view.main()?.notice_text, view.fonts()?)
}
#[cfg(test)]
pub fn show(view: &mut impl super::main_panel::Access, owner: &mut Owner) -> Result<(), String> {
    // This transaction copies/tests nullness only; no Selected field is read.
    let current = owner.ui_selection()?.current;
    super::main_panel::transact(view, current, show_owned)
}
/// The finite algorithms shared by public transactions and parent plans.
/// All Text writes share the same prospective manager in native order.
pub(super) fn exit_owned(view: &mut super::main_panel::Prospective) -> Result<(), String> {
    exit_finite(&mut OwnedExit { view })
}
///40a910's finite sequence; each view borrows actual retained resources.
pub(super) trait ExitView {
    fn clear_notice(&mut self) -> Result<(), String>;
    fn restore_colors(&mut self) -> Result<(), String>;
    fn hide_list(&mut self) -> Result<(), String>;
    fn hide_selector(&mut self) -> Result<(), String>;
}
pub(super) fn exit_finite(view: &mut impl ExitView) -> Result<(), String> {
    view.clear_notice()?;
    view.restore_colors()?;
    view.hide_list()?;
    view.hide_selector()
}
struct OwnedExit<'a> {
    view: &'a mut super::main_panel::Prospective,
}
impl ExitView for OwnedExit<'_> {
    fn clear_notice(&mut self) -> Result<(), String> {
        super::main_panel::clear_notice(self.view)
    }
    fn restore_colors(&mut self) -> Result<(), String> {
        let m = &mut self.view.main;
        m.property.colors = m.case_zero.literals.colors;
        Ok(())
    }
    fn hide_list(&mut self) -> Result<(), String> {
        if let Some(l) = &mut self.view.main.case_zero.list {
            l.shown = 0;
        }
        Ok(())
    }
    fn hide_selector(&mut self) -> Result<(), String> {
        self.view.main.case_zero.set_indicator(0)
    }
}
pub(super) fn show_owned(view: &mut super::main_panel::Prospective) -> Result<(), String> {
    super::main_panel::clear_notice(view)?;
    let m = &mut view.main;
    let font = &mut view.fonts;
    m.case_zero.reset_list(font)?;
    m.notice_text.identifier(font, 0x589)?;
    m.notice_caption = Some(0x589);
    m.case_zero.set_indicator(1)?;
    m.case_zero.two(font, Some(0x58a))?;
    m.case_zero.two(font, None)?;
    m.case_zero.clear_columns(font)?;
    m.case_zero.two(font, Some(0x58c))
}
pub(super) fn enter_owned(view: &mut super::main_panel::Prospective) -> Result<(), String> {
    for info in &mut view.main.property.infos {
        info.shown = 0;
        info.set_selected(0);
        info.disabled = 0;
    }
    exit_owned(view)?;
    show_owned(view)
}
pub(super) fn activate_owned(view: &mut super::main_panel::Prospective) -> Result<(), String> {
    if view.current.is_none() || view.main.case_zero.state != 0 {
        return Ok(());
    }
    show_owned(view)
}
#[cfg(test)]
pub(super) fn reset_owned(view: &mut super::main_panel::Prospective) -> Result<(), String> {
    view.main.case_zero.reset_local()
}
#[cfg(test)]
pub(super) fn refresh_when_clear_owned(
    view: &mut super::main_panel::Prospective,
) -> Result<(), String> {
    if view.main.case_zero.state != 0 {
        return Ok(());
    }
    exit_owned(view)?;
    view.main.case_zero.state = 0;
    show_owned(view)
}
pub fn child() -> super::main_panel::Child {
    use super::main_panel::{Child, Step};
    Child {
        exit: Step {
            check: process_exit_check,
            apply: process_exit,
        },
        enter: Step {
            check: process_enter_check,
            apply: process_enter,
        },
        activate: Step {
            check: process_activate_check,
            apply: process_activate,
        },
    }
}
///Input is captured at the actual acknowledged UI transaction; no camera,
///display Hit, saved-index topology or default mouse point is a producer.
#[cfg(test)]
pub struct Input {
    pub placement: [f32; 2],
    pub tick: u32,
}

//Concrete stored callback ABI; forwards once to the same finite owned transaction.
fn process_exit_check(
    view: &super::main_panel::ProcessTextAccess<'_>,
    owner: &Owner,
    current: Option<Selected>,
) -> Result<(), String> {
    exit_check(view, owner, current)
}
fn process_exit(
    view: &mut super::main_panel::ProcessTextAccess<'_>,
    owner: &mut Owner,
) -> Result<(), String> {
    exit(view, owner)
}
fn process_enter_check(
    view: &super::main_panel::ProcessTextAccess<'_>,
    owner: &Owner,
    current: Option<Selected>,
) -> Result<(), String> {
    enter_check(view, owner, current)
}
fn process_enter(
    view: &mut super::main_panel::ProcessTextAccess<'_>,
    owner: &mut Owner,
) -> Result<(), String> {
    enter(view, owner)
}
fn process_activate_check(
    view: &super::main_panel::ProcessTextAccess<'_>,
    owner: &Owner,
    current: Option<Selected>,
) -> Result<(), String> {
    activate_check(view, owner, current)
}
fn process_activate(
    view: &mut super::main_panel::ProcessTextAccess<'_>,
    owner: &mut Owner,
) -> Result<(), String> {
    activate(view, owner)
}
#[cfg(test)]
mod version_tests {
    use super::super::main_panel::regression_tests as fixture;
    use super::*;

    /// The glyph row 0x40a850 shows for its version line, for given integers.
    fn version_row(numbers: [i32; 2]) -> Vec<u8> {
        let mut state = State {
            state: 0,
            list: Some(fixture::list(0x610000)),
            indicator: Some(fixture::selector()),
            literals: fixture::literals(),
        };
        state.literals.version_numbers = numbers;
        let mut font = fixture::fonts();
        state.two(&mut font, None).unwrap();
        let list = state.list.unwrap();
        list.primary.group.row(0).unwrap().to_vec()
    }

    #[test]
    fn version_row_shows_the_executables_own_numbers() {
        let rows = [[1, 0], [1, 2], [1, 3], [1, 4]].map(version_row);
        for (at, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), rows[0].len());
            for other in &rows[..at] {
                assert_ne!(row, other, "each version prints its own number");
            }
        }
        assert_eq!(version_row([1, 3]), rows[2]);
    }
}

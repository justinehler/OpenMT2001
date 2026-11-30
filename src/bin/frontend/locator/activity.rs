//! Modern C presentation consumer of the existing 0x4baa10 activity timer.
use super::*;
use std::sync::{Arc, Mutex, Weak};

pub use openmt2001::strategic_inputs::activity::{Activity, Page, Sample};

#[derive(Clone, Default)]
pub(super) struct View {
    pub(super) shared: Arc<Mutex<Activity>>,
    watched: bool,
    pub(super) pointer: Option<[i32; 2]>,
    pub(super) refreshed: bool,
    input: Option<Arc<strategic::Inputs>>,
}

impl Assets {
    /// 0x43bc70 uses the full parent while open or moving and the named
    /// closed strip otherwise. The modern panel switches frames immediately.
    pub fn report_contains(&self, state: &Locator, pointer: Option<[i32; 2]>) -> bool {
        pointer.is_some_and(|p| {
            openmt2001::ui_mesh::parent_hit(
                self.report_bounds[usize::from(!state.body_open())],
                p.map(|v| v as f32 * 0.5),
                [0.; 2],
            )
        })
    }
}

impl Locator {
    pub fn world_frame(
        &mut self,
        visible: bool,
        pointer: openmt2001::strategic_inputs::activity::WorldPointer,
    ) -> Result<(), String> {
        let refreshed = std::mem::take(&mut self.activity.refreshed);
        let report_admitted = visible && self.body_open();
        let mut activity = self
            .activity
            .shared
            .lock()
            .map_err(|_| "C activity poisoned")?;
        activity.world.visible = visible;
        activity.world.pointer = pointer;
        if refreshed && report_admitted {
            activity.world.report_message();
        }
        let category = activity.world.category;
        let bracket_visible = activity.world.messages <= 20;
        if self.world_hover_category != category || self.bracket_visible != bracket_visible {
            self.world_hover_category = category;
            self.bracket_visible = bracket_visible;
            self.dirty = true;
        }
        // 0x42a980 resets only when the brackets are actually rendered. A
        // retained transparent surface still needs that reset after message 40.
        self.dirty |= activity.world.messages > 40
            && self.bracket_category().is_some_and(|id| {
                self.prestige
                    .as_ref()
                    .is_some_and(|report| report.overlay_categories.contains(&id))
            });
        Ok(())
    }

    pub fn poll_info_visible(&self) -> bool {
        self.poll_info
    }

    pub fn report_cache_category(
        &self,
        assets: &Assets,
        pointer: Option<[i32; 2]>,
    ) -> Option<usize> {
        if !self.city_info || !(self.prestige_mode || self.ownership_mode) {
            return None;
        }
        // 0x430a10 reads pointer Y, not the clicked-row flags. Horizontal
        // admission belongs to C's parent rectangle (0x41193a).
        let y = pointer?[1] as f32 * 0.5;
        let top = assets.city_report_layout().list.bounds[1] + 3.;
        let row = ((y - top) / report_text::ROW_PITCH).trunc() as i32;
        let row = usize::try_from(row + self.ownership_scroll as i32).ok()?;
        match navigator_report::city_rows(self).get(row) {
            Some(navigator_report::CityRow::Block(category)) => Some(*category),
            _ => None,
        }
    }

    pub fn activity_watched(&self) -> bool {
        self.activity.watched && self.strategic_state.is_none()
    }

    pub(super) fn bracket_category(&self) -> Option<usize> {
        if self.activity_watched() {
            self.world_hover_category
        } else {
            // Static asset previews have no worker/controller subscription.
            self.poll_category
        }
    }

    fn activity_page(&self) -> Page {
        if self.city_info {
            if self.prestige_mode {
                Page::Prestige
            } else if self.ownership_mode {
                Page::Ownership
            } else if self.rights_mode {
                Page::Other
            } else {
                Page::People
            }
        } else if self.player_info {
            Page::Finance
        } else if !self.poll_info && self.my_business {
            Page::Owned
        } else {
            Page::Other
        }
    }

    /// The view owns the subscription across scene replacements. Native graph
    /// owners continue to use their synchronous callbacks and writeback path.
    pub fn activity_frame(
        &mut self,
        admitted: bool,
        buildings: &[InspectionBuilding],
    ) -> Result<Option<Weak<Mutex<Activity>>>, String> {
        let admitted = admitted && self.body_open() && self.strategic_state.is_none();
        let update = {
            let mut activity = self
                .activity
                .shared
                .lock()
                .map_err(|_| "C activity poisoned")?;
            activity.admitted = admitted;
            activity.page = self.activity_page();
            activity.update.take()
        };
        if admitted && let Some(update) = update {
            self.apply_activity(update?, buildings)?;
        }
        if !self.activity.watched && self.strategic_state.is_none() {
            self.activity.watched = true;
            return Ok(Some(Arc::downgrade(&self.activity.shared)));
        }
        Ok(None)
    }

    fn apply_activity(
        &mut self,
        sample: Sample,
        buildings: &[InspectionBuilding],
    ) -> Result<(), String> {
        let input = sample.input;
        self.apply_financial_snapshot(input.financial.clone())?;
        // 0x411874..0x411939 validates the player page after rebuilding it.
        // The modern financial owner remaps an eliminated selected roster slot;
        // no available player falls back to the City tab without a click.
        let fallback = self.player_info && input.scan_enable == 0;
        if fallback {
            self.player_info = false;
            self.city_info = true;
            self.prestige_mode = false;
            self.ownership_mode = false;
            self.rights_mode = false;
        }
        if (sample.page == self.activity_page() || fallback)
            && let Some(report) = sample.people
        {
            self.city_people = Some(report);
        }
        if sample.page == self.activity_page() {
            if sample.page == Page::Prestige {
                self.city_selection[0] = None;
                self.prestige = Some(crate::city_prestige::Prestige::from_categories(
                    &input.categories,
                )?);
            }
            if sample.page == Page::Ownership {
                self.city_selection[1] = None;
                self.ownership = Some(crate::city_ownership::Ownership::from_categories(
                    &input.categories,
                    &input.financial.records,
                )?);
            }
        }
        self.polls = Some(std::array::from_fn(|i| openmt2001::consumer_poll::Poll {
            counts: input.poll_queries[i][..32].try_into().unwrap(),
            residents: input.poll_queries[i][32],
        }));
        self.activity.input = Some(input);
        self.refresh_activity_owned(buildings);
        self.ownership_scroll = self.ownership_scroll.min(
            navigator_report::city_rows(self)
                .len()
                .saturating_sub(self.city_visible_rows),
        );
        // 0x411945 refreshes cached selection, 0x411956 clears owned hover.
        // The normal pointer pass immediately re-hits the rebuilt controls.
        self.hover = None;
        self.activity.refreshed = true;
        self.dirty = true;
        Ok(())
    }

    pub(super) fn refresh_activity_owned(&mut self, buildings: &[InspectionBuilding]) -> bool {
        let Some(input) = &self.activity.input else {
            return false;
        };
        let mut rows = Vec::new();
        let mut category = None;
        for owned in &input.owned {
            if category != Some(owned.category) {
                if category.is_some() {
                    rows.push(OwnedRow {
                        label: u32::MAX,
                        building: None,
                    });
                }
                category = Some(owned.category);
                rows.push(OwnedRow {
                    label: 0x8000_0000 | owned.category as u32,
                    building: None,
                });
            }
            rows.push(OwnedRow {
                label: owned.label,
                building: buildings
                    .iter()
                    .position(|b| b.runtime_slot.or(b.saved_slot) == Some(owned.building_slot)),
            });
        }
        rows.push(OwnedRow {
            label: if category.is_some() { u32::MAX } else { 1136 },
            building: None,
        });
        if self.owned_rows != rows {
            self.dirty = true;
            self.owned_rows = rows;
        }
        self.owned_scroll = self
            .owned_scroll
            .min(self.owned_rows.len().saturating_sub(1));
        true
    }

    pub(super) fn activity_owned_reference(&self, slot: usize) -> Option<u32> {
        self.activity
            .input
            .as_ref()?
            .owned
            .iter()
            .find(|owned| owned.building_slot == slot)
            .map(|owned| owned.building_reference)
    }

    pub(super) fn activity_colors(&self) -> Option<&[u32; 600]> {
        self.activity
            .input
            .as_ref()
            .map(|input| &input.owner_colors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_previews_keep_selection_while_live_brackets_use_the_hover_cache() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        locator.select_poll_category(Some(2));
        locator.world_hover_category = Some(7);
        assert_eq!(locator.bracket_category(), Some(2));
        assert!(locator.activity_frame(false, &[]).unwrap().is_some());
        assert_eq!(locator.bracket_category(), Some(7));
    }

    fn sample(page: Page) -> Sample {
        let state = strategic::selector_boundary_tests::state_fixture(
            crate::compatibility::Mode::Modern,
            strategic::EnabledBufferProvenance::Unrepresented,
        );
        Sample {
            input: state.input,
            people: None,
            page,
        }
    }

    fn deliver(locator: &mut Locator, sample: Sample) {
        locator.activity.shared.lock().unwrap().update = Some(Ok(sample));
        locator.activity_frame(true, &[]).unwrap();
    }

    #[test]
    fn strategic_world_clock_and_hover_survive_scene_replacement() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        let pointer = openmt2001::strategic_inputs::activity::WorldPointer {
            strategic: true,
            property: Some(7),
            ..Default::default()
        };
        locator.select_poll_category(Some(2));
        locator.world_frame(true, pointer).unwrap();
        assert!(locator.activity_frame(false, &[]).unwrap().is_some());
        {
            let mut activity = locator.activity.shared.lock().unwrap();
            activity.world.controller(true);
            activity.world.message(21);
        }
        locator.world_frame(true, pointer).unwrap();
        assert_eq!(locator.world_hover_category, Some(7));
        assert_eq!(locator.poll_category, Some(2));
        assert!(!locator.bracket_visible);
        locator.dirty = false;
        locator.world_frame(true, pointer).unwrap();
        assert!(!locator.dirty, "preparing a frame does not advance D");
        locator.world_frame(false, pointer).unwrap();
        locator.activity.shared.lock().unwrap().world.message(100);
        locator.world_frame(true, pointer).unwrap();
        assert_eq!(
            locator.activity.shared.lock().unwrap().world.messages,
            21,
            "hidden primary HUD suppresses delivery and showing preserves the phase"
        );
        let mut replacement = super::super::refresh_ui_tests::fresh();
        replacement
            .retain_refresh_ui_from(&locator, [19; 2], &[], &[])
            .unwrap();
        assert_eq!(replacement.world_hover_category, Some(7));
        assert_eq!(
            replacement.activity.shared.lock().unwrap().world.messages,
            21
        );
        assert!(Arc::ptr_eq(
            &replacement.activity.shared,
            &locator.activity.shared
        ));
        replacement
            .activity
            .shared
            .lock()
            .unwrap()
            .world
            .message(20);
        replacement.world_frame(false, pointer).unwrap();
        assert_eq!(
            replacement.activity.shared.lock().unwrap().world.messages,
            41
        );
        replacement.dirty = false;
        replacement.world_frame(true, pointer).unwrap();
        assert!(
            !replacement.dirty,
            "no eligible bracket row needs a render reset"
        );
        replacement.prestige = Some(crate::city_prestige::Prestige {
            rows: vec![],
            values: [0.; 52],
            overlay_categories: vec![7],
        });
        replacement.world_frame(true, pointer).unwrap();
        assert!(replacement.dirty, "message 41 must reach the render reset");
    }

    #[test]
    fn strategic_activity_refreshes_visible_people_prestige_and_ownership() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        locator.open = true;
        locator.city_info = true;
        let mut people = sample(Page::People);
        people.people = Some(crate::city_people::Report {
            initialized: true,
            markers: vec![],
            rows: vec![crate::city_people::Row {
                style: 0,
                label: 1,
                value: 87,
            }],
        });
        deliver(&mut locator, people);
        assert_eq!(locator.city_people.as_ref().unwrap().rows[0].value, 87);
        assert!(locator.city_info && !locator.player_info);

        locator.prestige_mode = true;
        locator.city_selection[0] = Some(3);
        let mut prestige = sample(Page::Prestige);
        let input = Arc::make_mut(&mut prestige.input);
        input.categories[3][4] = 1;
        input.categories[3][0x84..0x88].copy_from_slice(&5f32.to_le_bytes());
        input.categories[3][0x8c..0x90].copy_from_slice(&3u32.to_le_bytes());
        input.owner_colors[0] = 0xffabcdef;
        deliver(&mut locator, prestige);
        assert!(
            locator
                .prestige
                .as_ref()
                .unwrap()
                .rows
                .contains(&crate::city_prestige::Row::Block(3))
        );
        assert_eq!(locator.city_selection[0], None);
        assert_eq!(locator.activity_colors().unwrap()[0], 0xffabcdef);
        // Refreshing Prestige does not overwrite the hidden People report.
        assert_eq!(locator.city_people.as_ref().unwrap().rows[0].value, 87);

        locator.prestige_mode = false;
        locator.ownership_mode = true;
        let mut ownership = sample(Page::Ownership);
        let input = Arc::make_mut(&mut ownership.input);
        input.categories[4][0x74] = 1;
        input.financial.records[0][0x174 + 4] = 1;
        deliver(&mut locator, ownership);
        assert_eq!(locator.ownership.as_ref().unwrap().groups, vec![vec![4]]);
    }

    #[test]
    fn strategic_activity_refreshes_finance_and_falls_back_after_elimination() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        locator.open = true;
        locator.player_info = true;
        let mut finance = sample(Page::Finance);
        Arc::make_mut(&mut finance.input).financial.records[0][0x40..0x44]
            .copy_from_slice(&1250f32.to_le_bytes());
        deliver(&mut locator, finance);
        assert!(locator.player_info);
        assert_eq!(locator.player.records[0][0x40..0x44], 1250f32.to_le_bytes());
        locator.player.today = false;
        let mut removed = sample(Page::Finance);
        let input = Arc::make_mut(&mut removed.input);
        input.financial.records[0][0xc] = 0;
        input.scan_enable = 0;
        deliver(&mut locator, removed);
        assert!(locator.city_info && !locator.player_info && locator.open);
        assert!(!locator.player.today);
        assert!(locator.player.players.is_empty());
        assert!(locator.tutorial_activated.is_none());
    }

    #[test]
    fn strategic_activity_rebuilds_owned_rows_without_a_scene_snapshot() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        locator.open = true;
        let mut owned = sample(Page::Owned);
        Arc::make_mut(&mut owned.input)
            .owned
            .push(openmt2001::strategic_inputs::Owned {
                category: 3,
                label: 75,
                building_slot: 8,
                building_reference: 0x591318 + 8 * 916,
            });
        deliver(&mut locator, owned);
        assert_eq!(
            locator
                .owned_rows
                .iter()
                .map(|r| r.label)
                .collect::<Vec<_>>(),
            vec![0x8000_0003, 75, u32::MAX]
        );
        assert_eq!(
            locator.activity_owned_reference(8),
            Some(0x591318 + 8 * 916)
        );
        assert_eq!(locator.activity_owned_reference(0), None);
        locator.hover = Some(Action::OwnedBusiness(0));
        deliver(&mut locator, sample(Page::Owned));
        assert_eq!(
            locator.owned_rows,
            vec![OwnedRow {
                label: 1136,
                building: None
            }]
        );
        assert!(locator.hover.is_none());
    }

    #[test]
    fn strategic_activity_preserves_subscription_across_refresh_and_retires_on_close() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        locator.open = true;
        let weak = locator.activity_frame(true, &[]).unwrap().unwrap();
        assert!(weak.upgrade().unwrap().lock().unwrap().admitted);
        assert!(locator.activity_frame(true, &[]).unwrap().is_none());
        let mut replacement = super::super::refresh_ui_tests::fresh();
        replacement
            .retain_refresh_ui_from(&locator, [19; 2], &[], &[])
            .unwrap();
        drop(locator);
        assert!(weak.upgrade().is_some());
        assert!(replacement.activity_frame(true, &[]).unwrap().is_none());
        replacement.open = false;
        replacement.activity_frame(true, &[]).unwrap();
        assert!(!weak.upgrade().unwrap().lock().unwrap().admitted);
        drop(replacement);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn strategic_activity_discards_a_hidden_or_changed_page_update() {
        let mut locator = super::super::refresh_ui_tests::fresh();
        locator.activity.shared.lock().unwrap().update = Some(Err("stale hidden sample".into()));
        locator.activity_frame(false, &[]).unwrap();
        locator.open = true;
        locator.city_info = true;
        locator.prestige_mode = true;
        let mut old_page = sample(Page::People);
        old_page.people = Some(crate::city_people::Report {
            initialized: true,
            rows: vec![],
            markers: vec![],
        });
        deliver(&mut locator, old_page);
        assert!(locator.city_people.is_none());
    }
}

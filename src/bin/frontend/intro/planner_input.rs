//! Planner adapters used by the live inspection wheel and button routes.
use super::*;

impl State {
    pub fn input_scroll(&mut self, point: Option<[i32; 2]>, buttons: [bool; 2], delta: i32) {
        // 0x43c8e0 dispatches wheel phases only to the selected control,
        // with neither mouse button held. 0x431c90 links this list's slider.
        let point = point.map(|p| p.map(|v| v as f32 * 0.5));
        if !buttons.into_iter().any(|down| down)
            && !self.button_down
            && self.message.is_none()
            && !self.close
            && !self.placement_choices_pending
            && self.placement_pending.is_none()
            && point.is_some_and(|p| hit(BUSINESS_LIST, p) || hit(BUSINESS_SCROLL, p))
        {
            self.scroll(delta);
        }
    }

    pub fn input_mouse(&mut self, point: Option<[i32; 2]>, down: bool) -> bool {
        self.pointer(point);
        self.mouse(down)
    }
}

#[cfg(test)]
impl State {
    pub(crate) fn widget_test_fixture(kind: u32, count: usize) -> Self {
        planner_widget_tests::planner_with_businesses(kind, count)
    }
    pub(crate) fn widget_test_design() -> Self {
        planner_widget_tests::design_planner(false, 1)
    }
    pub(crate) fn widget_test_use_list() -> Self {
        let mut state = Self::widget_test_fixture(0, 24);
        state.input_mouse(Some([200, 100]), true);
        assert!(state.service_held());
        state.input_mouse(Some([200, 100]), false);
        assert_eq!(state.step, 1);
        state
    }
    pub(crate) fn widget_test_scroll(&self) -> usize {
        self.scroll
    }
    pub(crate) fn widget_test_slider_captured(&self) -> bool {
        self.slider_capture.is_some()
    }
}

#[cfg(test)]
mod planner_widget_tests {
    use super::*;

    pub(super) fn planner() -> State {
        planner_with_businesses(0, 24)
    }

    pub(super) fn planner_with_businesses(kind: u32, count: usize) -> State {
        let mut rows = [[0; openmt2001::business_pool::BUSINESS_INFO_SIZE];
            openmt2001::business_pool::BUSINESS_INFO_COUNT];
        let first = if kind == 2 { rows.len() - 1 } else { 0 };
        for row in rows.iter_mut().skip(first).take(count) {
            row[0x0c..0x10].copy_from_slice(&kind.to_le_bytes());
            row[0x30] = 1;
            row[0x5c] = 9;
            row[0x44..0x48].copy_from_slice(&5u32.to_le_bytes());
            row[0x48..0x4c].copy_from_slice(&2u32.to_le_bytes());
        }
        let mut category_record = [0; 0x17c];
        category_record[5] = 1;
        category_record[0x78..0x7c].copy_from_slice(&2u32.to_le_bytes());
        let context = Context {
            category: 0,
            category_record,
            catalog: openmt2001::business_pool::BusinessCatalog::from_rows(rows),
            products: [[[0; 2]; 6]; 45],
            commodities: [[0; 0x1c]; 32],
            current_owner: 1,
            player_active: true,
            category_owners: [0; 52],
            players: Vec::new(),
            era: 0,
        };
        let mut assets = Assets::routing_test_fixture();
        assets.order = std::array::from_fn(|id| id as u32);
        assets.styles = vec![Styles::default()];
        assets.open(context).unwrap()
    }

    fn point(bounds: [f32; 4]) -> Option<[i32; 2]> {
        Some([
            (bounds[0] + bounds[2]) as i32,
            (bounds[1] + bounds[3]) as i32,
        ])
    }

    #[test]
    fn wheel_targets_only_the_live_use_list_and_scrollbar() {
        let mut state = planner();
        state.step = 1;
        state.display_rows = (0..24).map(BusinessRow::Business).collect();
        for target in [
            BUSINESS_LIST,
            BUSINESS_UP,
            BUSINESS_DOWN,
            ui::slider_track(BUSINESS_SCROLL, true),
        ] {
            let before = state.scroll;
            state.input_scroll(point(target), [false; 2], -1);
            assert_eq!(state.scroll, before + 1);
        }
        let before = state.scroll;
        for target in [
            None,
            Some([900, 500]),
            point(STEP_TITLES[1]),
            point(CANCEL),
            point(STEPS[0]),
        ] {
            state.input_scroll(target, [false; 2], -1);
            assert_eq!(state.scroll, before);
        }
        for buttons in [[true, false], [false, true], [true; 2]] {
            state.input_scroll(point(BUSINESS_LIST), buttons, -1);
            assert_eq!(state.scroll, before);
        }
        state.input_mouse(point(BUSINESS_LIST), true);
        state.input_scroll(point(BUSINESS_LIST), [false; 2], -1);
        assert_eq!(
            state.scroll, before,
            "planner capture suppresses wheel input"
        );
        state.input_mouse(point(BUSINESS_LIST), false);
        state.step = 2;
        state.input_scroll(point(BUSINESS_LIST), [false; 2], -1);
        assert_eq!(state.scroll, before);
    }

    #[test]
    fn use_back_controls_reset_the_live_list_and_candidate() {
        for stage in [2, 3] {
            for target in [STEPS[1], STEP_BACK[1], STEP_CHOICES[1]] {
                let mut state = planner();
                state.input_mouse(Some([200, 100]), true);
                assert!(state.service_held());
                state.input_mouse(None, false);
                assert_eq!(state.step, 1);
                state.input_scroll(point(BUSINESS_LIST), [false; 2], -6);
                assert_eq!(state.scroll, 6);
                let row = Some([100, 200]);
                state.input_mouse(row, true);
                assert!(state.service_held());
                state.input_mouse(row, false);
                assert_eq!(state.step, 2);
                assert!(state.business.is_some());
                let retained_business = state.business;
                assert!(state.preview_business.is_some());
                state.take_tutorial_control();
                state.step = stage;
                state.rectangle = Some([0, 0, 1, 1]);
                state.input_mouse(point(target), true);
                assert!(state.input_mouse(point(target), false));
                assert_eq!(state.step, 1);
                assert_eq!(state.scroll, 0);
                // 0x420d00 clears the list selection while retaining the
                // chosen catalog ID for subsequent controller operations.
                assert_eq!(state.business, retained_business);
                assert_eq!(state.preview_business, None);
                assert_eq!(state.rectangle, None);
                assert_eq!(state.take_tutorial_control(), None);
            }
        }
    }

    #[test]
    fn single_use_auto_advances_on_first_entry_and_every_back_control() {
        for kind in [1, 2] {
            let business = if kind == 2 {
                openmt2001::business_pool::BUSINESS_INFO_COUNT as u32 - 1
            } else {
                0
            };
            for stage in [2, 3] {
                for target in [STEPS[1], STEP_BACK[1], STEP_CHOICES[1]] {
                    let mut state = planner_with_businesses(kind, 1);
                    state.input_mouse(point(type_row_bounds(kind as usize)), true);
                    assert!(state.service_held());
                    state.input_mouse(None, false);
                    assert_eq!(
                        (state.kind, state.business, state.step),
                        (kind, Some(business), 2)
                    );
                    state.take_tutorial_control();
                    state.step = stage;
                    state.scroll = 4;
                    state.preview_business = Some(7);
                    state.rectangle = Some([0, 0, 1, 1]);
                    state.plate_cells = PlateCells { first: 3, last: 9 };
                    state.input_mouse(point(target), true);
                    assert!(state.input_mouse(point(target), false));
                    assert_eq!((state.step, state.business), (2, Some(business)));
                    assert_eq!(state.scroll, 0);
                    assert_eq!(state.preview_business, None);
                    assert_eq!(state.rectangle, None);
                    assert_eq!(state.plate_cells.first, 0);
                    assert_eq!(state.plate_cells.last, 0);
                    assert_eq!(state.take_tutorial_control(), None);
                }
            }
        }
    }

    pub(super) fn design_planner(floor_range: bool, styles: usize) -> State {
        let mut state = planner();
        state.step = 3;
        state.business = Some(0);
        state.height = 2;
        state.model_variants = 1;
        state.styles.qualities = std::array::from_fn(|_| vec![17; styles]);
        if !floor_range {
            state.context.catalog.row_mut(0).unwrap()[0x44..0x48]
                .copy_from_slice(&2u32.to_le_bytes());
        }
        state
    }

    #[test]
    fn zero_range_design_controls_reject_live_press_capture_cue_and_release() {
        for styles in [0, 1] {
            for bounds in [FLOOR_SLIDER, STYLE_SLIDER] {
                for target in slider_arrows(bounds)
                    .into_iter()
                    .chain([slider_track(bounds)])
                {
                    let mut state = design_planner(false, styles);
                    let before = (state.height, state.choices);
                    state.pointer(point(target));
                    assert!(!state.enabled_cursor_hover());
                    assert!(!state.input_mouse(point(target), true));
                    assert_eq!(state.slider_capture, None);
                    assert!(!state.pointer_click_cue());
                    assert!(!state.enabled_cursor_hover());
                    state.pointer(Some([900, 700]));
                    assert!(!state.input_mouse(point(target), false));
                    assert_eq!((state.height, state.choices), before);
                }
            }
        }
    }

    #[test]
    fn nonzero_design_ranges_and_quality_controls_keep_live_input() {
        for (slider, bounds) in [FLOOR_SLIDER, STYLE_SLIDER].into_iter().enumerate() {
            let mut state = design_planner(true, 3);
            let arrow = point(slider_arrows(bounds)[1]);
            state.pointer(arrow);
            assert!(state.enabled_cursor_hover());
            state.input_mouse(arrow, true);
            assert!(state.pointer_click_cue());
            assert!(state.input_mouse(arrow, false));
            assert_eq!(
                if slider == 0 {
                    state.height
                } else {
                    state.choices[0]
                },
                if slider == 0 { 3 } else { 1 }
            );
            let track = point(slider_track(bounds));
            state.input_mouse(track, true);
            assert_eq!(state.slider_capture, Some(slider));
            assert!(!state.pointer_click_cue());
            assert!(!state.input_mouse(None, false));
            assert_eq!(state.slider_capture, None);
        }
        let mut state = design_planner(false, 1);
        assert!(state.input_mouse(point(QUALITY[1]), true));
        assert!(state.pointer_click_cue());
        state.input_mouse(None, false);
        assert_eq!(state.quality, 1);
    }

    #[test]
    fn enabled_slider_tracks_request_the_hand_and_zero_range_tracks_do_not() {
        for (slider, bounds) in [FLOOR_SLIDER, STYLE_SLIDER].into_iter().enumerate() {
            let mut state = design_planner(true, 3);
            let track = point(slider_track(bounds));
            state.pointer(track);
            assert!(state.enabled_cursor_hover(), "slider {slider} track hovers");
            // The track press is silent and the drag keeps the hand off-track.
            state.input_mouse(track, true);
            assert!(!state.pointer_click_cue());
            state.pointer(Some([900, 700]));
            assert!(state.enabled_cursor_hover(), "drag retains the hand");
            state.pointer(None);
            assert!(state.enabled_cursor_hover());
            state.input_mouse(None, false);
            assert!(!state.enabled_cursor_hover());
            state.pointer(track);
            state.message = Some(7);
            assert!(!state.enabled_cursor_hover());
        }
        // A one-choice style bank leaves its slider disabled while the floor
        // slider (range present) stays enabled.
        let mut state = design_planner(true, 1);
        state.pointer(point(slider_track(STYLE_SLIDER)));
        assert!(!state.enabled_cursor_hover());
        state.pointer(point(slider_track(FLOOR_SLIDER)));
        assert!(state.enabled_cursor_hover());
    }

    #[test]
    fn use_list_scrollbar_track_requests_the_hand_only_when_it_can_scroll() {
        let track = point(ui::slider_track(BUSINESS_SCROLL, true));
        let mut state = planner();
        state.step = 1;
        state.display_rows = (0..24).map(BusinessRow::Business).collect();
        state.pointer(track);
        assert!(state.enabled_cursor_hover());
        state.input_mouse(track, true);
        assert!(!state.pointer_click_cue());
        state.pointer(Some([900, 700]));
        assert!(state.enabled_cursor_hover(), "drag retains the hand");
        state.input_mouse(None, false);
        assert!(!state.enabled_cursor_hover());
        // A list that fits has zero extent: the scrollbar is disabled.
        state.display_rows = (0..2).map(BusinessRow::Business).collect();
        state.pointer(track);
        assert!(!state.enabled_cursor_hover());
        // Other steps have no such scrollbar.
        state.display_rows = (0..24).map(BusinessRow::Business).collect();
        state.step = 0;
        assert!(!state.enabled_cursor_hover());
    }

    #[test]
    fn use_arrow_capture_counts_outside_and_repeats_in_its_original_direction() {
        let arrows = [BUSINESS_UP, BUSINESS_DOWN];
        for (index, delta) in [(0, -1isize), (1, 1)] {
            let mut state = planner();
            state.step = 1;
            state.display_rows = (0..24).map(BusinessRow::Business).collect();
            state.input_scroll(point(BUSINESS_LIST), [false; 2], -6);
            let origin = point(arrows[index]);
            let opposite = point(arrows[1 - index]);
            assert!(state.input_mouse(origin, true));
            assert_eq!(state.scroll, (6 + delta) as usize);
            state.pointer(None);
            for _ in 0..openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS {
                state.held_update();
            }
            assert_eq!(state.scroll, (6 + delta) as usize);
            state.pointer(opposite);
            state.held_update();
            assert_eq!(state.scroll, (6 + 2 * delta) as usize);
            state.pointer(point(ui::slider_track(BUSINESS_SCROLL, true)));
            state.held_update();
            assert_eq!(state.scroll, (6 + 2 * delta) as usize);
            state.pointer(origin);
            state.held_update();
            assert_eq!(state.scroll, (6 + 3 * delta) as usize);
            state.input_mouse(opposite, false);
            state.held_update();
            assert_eq!(state.scroll, (6 + 3 * delta) as usize);
            state.input_mouse(origin, true);
            let before_cancel = state.scroll;
            state.cancel_press();
            state.pointer(opposite);
            for _ in 0..=openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS {
                state.held_update();
            }
            assert_eq!(state.scroll, before_cancel);
        }
    }
}

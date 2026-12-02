use super::*;

fn layout() -> navigator_report::Layout {
    navigator_report::Layout {
        list: report_text::Layout {
            bounds: [30., 70., 174., 180.],
        },
        scrollbar: [178., 72., 194., 185.],
    }
}
fn service(state: &mut Locator, layout: &navigator_report::Layout, action: Action, y: i32) {
    if let Some(action) = state.list_input.service(action) {
        state.apply_list_action(layout, 50, action, Some([372, y]));
    }
}
fn press(state: &mut Locator, layout: &navigator_report::Layout, action: Action) {
    if let Some(action) = state.mouse_action(action, true) {
        state.apply_list_action(layout, 50, action, None);
    }
}
fn offset(state: &Locator) -> usize {
    if state.city_info {
        state.ownership_scroll
    } else if state.player_info {
        state.player.scroll
    } else if state.my_business {
        state.owned_scroll
    } else {
        state.scroll
    }
}
fn page(index: usize) -> Locator {
    let mut state = refresh_ui_tests::fresh();
    state.open = true;
    state.my_business = index == 2;
    state.commodity = index == 1;
    state.city_info = matches!(index, 3 | 4);
    state.prestige_mode = index == 3;
    state.ownership_mode = index == 4;
    state.player_info = index == 5;
    state
}

#[test]
fn both_selectors_select_on_first_held_service_and_keep_selection_after_drag_off() {
    for commodity in [false, true] {
        let mut state = page(usize::from(commodity));
        let layout = layout();
        state.rows = vec![Row { label: 10, kind: 7 }, Row { label: 11, kind: 9 }];
        state.selected = Some(7);
        press(&mut state, &layout, Action::Select(9));
        assert_eq!(state.selected, Some(7), "press precedes the held service");
        service(&mut state, &layout, Action::Select(9), 160);
        assert_eq!(state.selected, Some(9));
        assert_eq!(state.take_tutorial_control(), Some(31));
        // Move over a disabled heading, then outside the list, before release.
        service(&mut state, &layout, Action::None, 150);
        service(&mut state, &layout, Action::None, 500);
        assert_eq!(state.mouse_action(Action::None, false), None);
        assert_eq!(state.selected, Some(9));
        service(&mut state, &layout, Action::Select(7), 160);
        assert_eq!(state.selected, Some(9), "release ends held sampling");
        press(&mut state, &layout, Action::Select(7));
        assert_eq!(state.mouse_action(Action::Select(7), false), None);
        assert_eq!(state.selected, Some(9), "release alone never selects");
    }
}

#[test]
fn all_six_lists_pulse_arrows_on_press_then_after_ten_held_services() {
    let layout = layout();
    for index in 0..6 {
        let mut state = page(index);
        press(&mut state, &layout, Action::Scroll(1));
        assert_eq!(offset(&state), 1, "page {index}: press pulse");
        for _ in 0..10 {
            service(&mut state, &layout, Action::Scroll(1), 360);
        }
        assert_eq!(offset(&state), 1, "page {index}: repeat delay");
        for expected in 2..=3 {
            service(&mut state, &layout, Action::Scroll(1), 360);
            assert_eq!(offset(&state), expected, "page {index}: held repeat");
        }
        service(&mut state, &layout, Action::None, 500);
        assert_eq!(offset(&state), 3, "leaving the arrow stops scrolling");
        assert_eq!(state.mouse_action(Action::Scroll(1), false), None);
        service(&mut state, &layout, Action::Scroll(1), 360);
        assert_eq!(offset(&state), 3, "release adds no pulse");
        // A new press may choose the opposite direction with a fresh counter.
        press(&mut state, &layout, Action::Scroll(-1));
        assert_eq!(offset(&state), 2);
        for _ in 0..60 {
            service(&mut state, &layout, Action::Scroll(-1), 150);
        }
        assert_eq!(offset(&state), 0, "top clamp");
        state.mouse_action(Action::Scroll(-1), false);
        press(&mut state, &layout, Action::Scroll(1));
        for _ in 0..100 {
            service(&mut state, &layout, Action::Scroll(1), 360);
        }
        assert_eq!(offset(&state), layout.maximum(50), "bottom clamp");
    }
}

#[test]
fn all_six_tracks_sample_during_hold_and_ignore_release_position() {
    let layout = layout();
    let track = ui::slider_track(layout.scrollbar, true);
    for index in 0..6 {
        let mut state = page(index);
        press(&mut state, &layout, Action::ScrollTrack);
        assert_eq!(offset(&state), 0);
        for fraction in [0.25, 0.75, 0., 1.] {
            let y = ((track[1] + (track[3] - track[1]) * fraction) * 2.) as i32;
            service(&mut state, &layout, Action::ScrollTrack, y);
            assert_eq!(offset(&state), layout.selection(y as f32 * 0.5, 50));
        }
        let selected = offset(&state);
        assert!(selected > 0);
        assert_eq!(state.mouse_action(Action::ScrollTrack, false), None);
        service(
            &mut state,
            &layout,
            Action::ScrollTrack,
            (track[1] * 2.) as i32,
        );
        assert_eq!(offset(&state), selected);
    }
}

#[test]
fn tabs_tokens_periods_and_linked_rows_still_require_matching_release() {
    for action in [
        Action::City,
        Action::Player,
        Action::Toggle,
        Action::Poll,
        Action::CityMode(1),
        Action::Mode(2),
        Action::PeopleStep(true),
        Action::PlayerSelect {
            player: 1,
            position: 0,
        },
        Action::PeriodStep(true),
        Action::OwnedBusiness(4),
        Action::OwnershipBlock(2),
    ] {
        let mut state = page(0);
        assert_eq!(state.mouse_action(action, true), None);
        for _ in 0..20 {
            assert_eq!(state.list_input.service(action), None);
        }
        assert_eq!(state.mouse_action(action, false), Some(action));
        assert_eq!(state.mouse_action(action, true), None);
        assert_eq!(state.mouse_action(Action::None, false), None);
    }
    let mut state = page(0);
    press(&mut state, &layout(), Action::Scroll(1));
    state.cancel_press();
    service(&mut state, &layout(), Action::Scroll(1), 360);
    assert_eq!(offset(&state), 1, "cancel retires held input");
}

#[test]
fn captured_track_keeps_sampling_across_rows_and_outside_the_panel() {
    let mut assets = super::people_entry_tests::synthetic_assets();
    let layout = layout();
    assets.list = layout.list.bounds;
    assets.scrollbar = layout.scrollbar;
    let track = ui::slider_track(assets.scrollbar, true);
    let press = [(track[0] + track[2]) as i32, (track[1] + track[3]) as i32];
    for index in 0..2 {
        let mut state = page(index);
        state.rows = (0..50).map(|kind| Row { label: kind, kind }).collect();
        state.selected = Some(7);
        assert_eq!(assets.hit(&state, press), Action::ScrollTrack);
        state.mouse_input(&assets, Some(press), true);
        state.service_held(&assets, Some(press)); // first held sample captures track
        // Crossing the row column must scroll the indicator, never select a row.
        let row = [100, 300];
        assert!(matches!(assets.hit(&state, row), Action::Select(_)));
        for point in [row, [800, 280], [800, 600], [800, 0]] {
            state.service_held(&assets, Some(point));
            assert_eq!(state.scroll, layout.selection(point[1] as f32 * 0.5, 50));
            assert_eq!(state.selected, Some(7));
        }
        state.mouse_input(&assets, Some([800, 0]), false);
        state.service_held(&assets, Some(row));
        assert_eq!(state.scroll, 0, "release retires the indicator capture");
        assert_eq!(state.selected, Some(7));
    }
}

#[test]
fn public_pointer_capture_keeps_arrow_direction_and_delays_track_capture() {
    let mut assets = super::people_entry_tests::synthetic_assets();
    let layout = layout();
    assets.list = layout.list.bounds;
    assets.scrollbar = layout.scrollbar;
    let scene = Scene::routing_test_fixture();
    let center = |b: [f32; 4]| [(b[0] + b[2]) as i32, (b[1] + b[3]) as i32];
    let arrows = ui::slider_arrows(assets.scrollbar, true);
    let (up, down) = (center(arrows[0]), center(arrows[1]));
    let track = center(ui::slider_track(assets.scrollbar, true));
    let row = [100, 180];
    let pause = openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS;
    for index in 0..2 {
        let mut state = page(index);
        state.rows = (0..50).map(|kind| Row { label: kind, kind }).collect();
        state.selected = Some(7);
        assert_eq!(assets.hit(&state, down), Action::Scroll(1));
        state.pointer(&assets, Some(down));
        state.mouse(&assets, &scene, Some(down), true);
        assert_eq!(state.scroll, 1);
        assert!(matches!(assets.hit(&state, row), Action::Select(_)));
        state.pointer(&assets, Some(row));
        for _ in 0..pause + 2 {
            state.service_held(&assets, Some(row));
        }
        assert_eq!(state.scroll, 1, "physical row suppresses scrolling");
        assert_eq!(state.selected, Some(7), "captured arrow cannot select rows");
        state.pointer(&assets, Some(up));
        state.service_held(&assets, Some(up));
        assert_eq!(
            state.scroll, 2,
            "opposite arrow preserves captured direction and elapsed delay"
        );
        state.mouse(&assets, &scene, Some(up), false);
        state.service_held(&assets, Some(up));
        assert_eq!(state.scroll, 2, "release ends repeat");
        state.mouse(&assets, &scene, Some(up), true);
        assert_eq!(state.scroll, 1, "new press changes direction");
        state.mouse(&assets, &scene, Some(up), false);

        state.scroll = 0;
        state.mouse(&assets, &scene, Some(track), true);
        assert_eq!(state.scroll, 0, "press does not sample track");
        state.pointer(&assets, Some(row));
        state.service_held(&assets, Some(row));
        assert_eq!(state.scroll, 0, "uncaptured track can repick a row");
        assert_ne!(state.selected, Some(7));
        state.mouse(&assets, &scene, Some(row), false);
        let selected = state.selected;
        state.mouse(&assets, &scene, Some(track), true);
        state.service_held(&assets, Some(track));
        assert!(state.scroll > 0);
        state.pointer(&assets, Some(row));
        state.service_held(&assets, Some(row));
        assert_eq!(state.scroll, layout.selection(row[1] as f32 * 0.5, 50));
        assert_eq!(
            state.selected, selected,
            "captured track cannot select rows"
        );
        let last = state.scroll;
        state.mouse(&assets, &scene, Some([800, 0]), false);
        state.service_held(&assets, Some([800, 0]));
        assert_eq!(state.scroll, last, "release does not sample track");
    }
}

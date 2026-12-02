//! Invented resources through the same strategic input route as the window.
use super::*;
#[path = "../intro/locator_input.rs"]
mod live_route;
use live_route::Route;

fn fixture() -> (Assets, Locator, Scene) {
    let mut assets = people_entry_tests::synthetic_assets();
    assets.scrollbar = [179., 80., 195., 295.];
    assets.tab = ui::synthetic_text_font(5, 7);
    assets.fonts = vec![Surface::solid()];
    assets.city_header = [35., 47., 190., 60.];
    assets.strings = vec![vec![33]; 2300];
    assets.strings[1446] = vec![b'%' - 32, b's' - 32];
    assets.text_palette = [0xffffffff; 18];
    for (i, button) in assets.player_buttons[0].iter_mut().enumerate() {
        button.pixels = vec![100 + i as u8, 0, 0, 255];
    }
    for arrows in &mut assets.people_arrows {
        for (i, arrow) in arrows.iter_mut().enumerate() {
            arrow.pixels = vec![200 + i as u8, 0, 0, 255];
        }
    }
    let mut record = [0; 440];
    record[0xc] = 1;
    let mut state = refresh_ui_tests::fresh();
    state.player = crate::player_info::State::new(&[record, record]).unwrap();
    state
        .player
        .set_visible_rows(assets.finance_layout().list.visible_rows());
    state.player_info = true;
    state.open = true;
    state.city_visible_rows = assets.city_report_layout().list.visible_rows();
    (assets, state, Scene::routing_test_fixture())
}
fn center([l, t, r, b]: [f32; 4]) -> [i32; 2] {
    [(l + r) as i32, (t + b) as i32]
}
fn route<'a>(state: &'a mut Locator, assets: &'a Assets, point: [i32; 2]) -> Route<'a> {
    Route {
        locator: state,
        assets,
        point: Some(point),
        enabled: true,
        right_held: false,
    }
}
fn images(assets: &Assets, state: &Locator) -> Vec<u8> {
    let mut fonts = [Surface::solid()];
    assets
        .player_report(state, &mut fonts)
        .unwrap()
        .iter()
        .filter_map(|s| s.pixels.first().copied())
        .collect()
}

#[test]
fn finance_pointer_uses_hover_images_and_keeps_the_selected_portrait() {
    let (assets, mut state, scene) = fixture();
    for rect in assets.player_period_rects() {
        let point = center(rect);
        route(&mut state, &assets, point).pointer();
        assert!(matches!(state.hover, Some(Action::PeriodStep(_))));
        assert!(images(&assets, &state).contains(&201));
        let today = state.player.today;
        route(&mut state, &assets, point).button(&scene, true);
        assert_eq!(state.player.today, today);
        assert!(images(&assets, &state).contains(&202));
        route(&mut state, &assets, point).button(&scene, false);
        assert_ne!(state.player.today, today);
    }
    for (position, expected) in [(0, 103), (1, 101)] {
        let point = center(assets.city_modes.buttons[position]);
        route(&mut state, &assets, point).pointer();
        assert!(
            matches!(state.hover, Some(Action::PlayerSelect { position: p, .. }) if p == position)
        );
        let painted = images(&assets, &state);
        assert_eq!(painted.iter().filter(|&&v| v == expected).count(), 1);
    }
    route(&mut state, &assets, [1000, 800]).pointer();
    assert_eq!(state.hover, None);
    assert!(!images(&assets, &state).contains(&101));
}

fn click(state: &mut Locator, assets: &Assets, scene: &Scene, point: [i32; 2]) {
    route(state, assets, point).pointer();
    assert_eq!(route(state, assets, point).button(scene, true), Some(None));
    assert_eq!(route(state, assets, point).button(scene, false), Some(None));
}

#[test]
fn all_side_tabs_keep_selection_and_leave_parent_visibility_independent() {
    let (assets, mut state, scene) = fixture();
    state.city_people = Some(crate::city_people::Report {
        initialized: true,
        markers: vec![],
        rows: vec![],
    });
    state.saved_panels = true;
    state.polls = Some(std::array::from_fn(|_| openmt2001::consumer_poll::Poll {
        counts: [0; 32],
        residents: 0,
    }));
    for (point, action) in [
        ([32, 178], Action::Player),
        ([32, 130], Action::City),
        ([32, 226], Action::Toggle),
        ([32, 274], Action::Poll),
        ([32, 178], Action::Player),
    ] {
        click(&mut state, &assets, &scene, point);
        assert!(state.body_open());
        assert_eq!(
            (state.city_info, state.player_info, state.poll_info),
            (
                action == Action::City,
                action == Action::Player,
                action == Action::Poll
            )
        );
        state.people_mode = 2;
        state.player.scroll = 2;
        state.player.today = false;
        for _ in 0..2 {
            click(&mut state, &assets, &scene, point);
            assert!(state.body_open());
            assert_eq!(state.people_mode, 2);
            assert_eq!(state.player.scroll, 2);
            assert!(!state.player.today);
            assert_eq!(
                state.take_tutorial_control(),
                None,
                "0x411860 returns before a duplicate parent notification"
            );
        }
        // Emulate the separate parent owner (0x43bf70) closing/reopening it.
        // A child tab action must neither perform nor undo that transition.
        state.open = false;
        click(&mut state, &assets, &scene, point);
        assert!(!state.open);
        state.open = true;
        click(&mut state, &assets, &scene, point);
        assert!(state.open);
    }
}

#[test]
fn wheel_follows_the_current_list_target_without_a_click_and_respects_right_override() {
    let (assets, mut state, scene) = fixture();
    state.player.rows = vec![
        crate::player_info::Row {
            style: 0,
            label: 1,
            amount: 123f32.to_bits()
        };
        40
    ];
    let list = center(assets.finance_layout().list.bounds);
    let scrollbar = center(assets.finance_layout().scrollbar);
    route(&mut state, &assets, list).pointer();
    route(&mut state, &assets, list).wheel(2);
    assert_eq!(state.player.scroll, 2, "no preceding click is required");
    click(&mut state, &assets, &scene, [32, 178]);
    for point in [
        center(assets.player_period_rects()[0]),
        center(assets.city_modes.buttons[1]),
        center(assets.city_header),
        [32, 178],
        [1000, 800],
    ] {
        route(&mut state, &assets, point).pointer();
        route(&mut state, &assets, point).wheel(1);
        assert_eq!(
            state.player.scroll, 2,
            "wheel over {point:?} must not reach the list"
        );
    }
    route(&mut state, &assets, scrollbar).wheel(1);
    assert_eq!(state.player.scroll, 3);
    let mut input = route(&mut state, &assets, list);
    input.right_held = true;
    input.pointer();
    input.wheel(1);
    assert_eq!(state.player.scroll, 3);
    let mut input = route(&mut state, &assets, list);
    input.enabled = false;
    input.wheel(1);
    assert_eq!(state.player.scroll, 3);
    state.open = false;
    route(&mut state, &assets, list).wheel(1);
    assert_eq!(state.player.scroll, 3);

    state.open = true;
    state.city_info = true;
    state.player_info = false;
    state.prestige_mode = true;
    state.prestige = Some(crate::city_prestige::Prestige {
        rows: (0..40).map(crate::city_prestige::Row::Block).collect(),
        values: [0.; 52],
        overlay_categories: vec![],
    });
    let list = center(assets.city_report_layout().list.bounds);
    route(&mut state, &assets, list).pointer();
    route(&mut state, &assets, list).wheel(2);
    assert_eq!(state.city_scroll(), 2);
    route(&mut state, &assets, center(assets.city_modes.buttons[0])).wheel(1);
    assert_eq!(state.city_scroll(), 2);
    for point in [center(assets.city_header), [32, 130]] {
        route(&mut state, &assets, point).pointer();
        route(&mut state, &assets, point).wheel(1);
        assert_eq!(state.city_scroll(), 2, "header and side tab are inert");
    }
    route(&mut state, &assets, [1000, 800]).wheel(1);
    assert_eq!(state.city_scroll(), 2);
    let mut input = route(&mut state, &assets, list);
    input.right_held = true;
    input.wheel(1);
    assert_eq!(state.city_scroll(), 2);
}

fn ledger_record() -> [u8; 440] {
    let mut record = [0; 440];
    record[0xc] = 1;
    for bank in 0..2 {
        for offset in (0x10..0xa8).step_by(4) {
            let at = offset + bank * 152;
            record[at..at + 4].copy_from_slice(&7f32.to_le_bytes());
        }
    }
    record
}

#[test]
fn finance_selections_retain_scroll_and_clamp_a_shorter_report() {
    let (assets, mut state, scene) = fixture();
    let rich = ledger_record();
    let mut shorter = rich;
    shorter[0xa8..0x140].fill(0);
    state.player = crate::player_info::State::new(&[rich, shorter]).unwrap();
    state
        .player
        .set_visible_rows(assets.finance_layout().list.visible_rows());
    let list = center(assets.finance_layout().list.bounds);
    route(&mut state, &assets, list).wheel(3);
    assert_eq!(state.player.scroll, 3);
    click(
        &mut state,
        &assets,
        &scene,
        center(assets.player_period_rects()[0]),
    );
    assert!(!state.player.today);
    assert_eq!(
        state.player.scroll, 3,
        "changing period retains the list origin"
    );
    click(
        &mut state,
        &assets,
        &scene,
        center(assets.city_modes.buttons[1]),
    );
    assert_eq!(state.player.selected, 1);
    assert_eq!(
        state.player.scroll,
        assets.finance_layout().maximum(state.player.line_count())
    );
    assert!(state.player.scroll < 3, "shorter replacement clamps");
    click(
        &mut state,
        &assets,
        &scene,
        center(assets.player_period_rects()[1]),
    );
    route(&mut state, &assets, list).wheel(3);
    assert_eq!(state.player.scroll, 3);
    click(
        &mut state,
        &assets,
        &scene,
        center(assets.city_modes.buttons[0]),
    );
    assert_eq!(state.player.selected, 0);
    assert_eq!(
        state.player.scroll, 3,
        "changing player retains the list origin"
    );
    state.city_people = Some(crate::city_people::Report {
        initialized: true,
        markers: vec![],
        rows: vec![],
    });
    click(&mut state, &assets, &scene, [32, 130]);
    click(&mut state, &assets, &scene, [32, 178]);
    assert_eq!(
        state.player.scroll, 3,
        "reopening finance uses the same list"
    );
}

fn prestige_report(count: usize) -> crate::city_prestige::Prestige {
    crate::city_prestige::Prestige {
        rows: (0..count).map(crate::city_prestige::Row::Block).collect(),
        values: [0.; 52],
        overlay_categories: vec![],
    }
}
fn ownership_report(count: usize) -> crate::city_ownership::Ownership {
    crate::city_ownership::Ownership {
        groups: vec![(0..count).collect()],
        badges: [crate::ownership_badges::Badge {
            character: None,
            remaining: 0,
        }; 52],
    }
}

#[test]
fn city_pages_keep_independent_scroll_positions_and_clamp_hidden_lists() {
    let (assets, mut state, scene) = fixture();
    state.attach_people(crate::city_people::Report {
        initialized: true,
        markers: vec![],
        rows: vec![],
    });
    state.attach_prestige(Some(prestige_report(40)));
    state.attach_ownership(Some(ownership_report(35)));
    let list = center(assets.city_report_layout().list.bounds);
    let select = |state: &mut Locator, page: usize| {
        click(
            state,
            &assets,
            &scene,
            center(assets.city_modes.buttons[page]),
        );
    };
    select(&mut state, 1);
    route(&mut state, &assets, list).wheel(4);
    assert_eq!(state.city_scroll(), 4);
    select(&mut state, 3);
    assert_eq!(state.city_scroll(), 0);
    route(&mut state, &assets, list).wheel(7);
    select(&mut state, 0);
    select(&mut state, 1);
    assert_eq!(state.city_scroll(), 4);
    select(&mut state, 1);
    assert_eq!(
        state.city_scroll(),
        4,
        "reselecting a list retains its position"
    );
    select(&mut state, 3);
    assert_eq!(state.city_scroll(), 7);
    select(&mut state, 0);
    state.attach_prestige(Some(prestige_report(state.city_visible_rows + 2)));
    state.attach_ownership(Some(ownership_report(1)));
    select(&mut state, 1);
    assert_eq!(
        state.city_scroll(),
        3,
        "hidden prestige list clamps when shorter"
    );
    select(&mut state, 3);
    assert_eq!(
        state.city_scroll(),
        0,
        "hidden ownership list clamps when shorter"
    );

    state.attach_prestige(Some(prestige_report(40)));
    state.attach_ownership(Some(ownership_report(35)));
    select(&mut state, 1);
    route(&mut state, &assets, list).wheel(3);
    select(&mut state, 3);
    route(&mut state, &assets, list).wheel(6);
    select(&mut state, 0);
    let (_, mut next, _) = fixture();
    next.city_people = state.city_people.clone();
    next.prestige = state.prestige.clone();
    next.ownership = state.ownership.clone();
    next.retain_refresh_ui_from(&state, [19; 2], &[], &[])
        .unwrap();
    select(&mut next, 1);
    assert_eq!(next.city_scroll(), 6);
    select(&mut next, 3);
    assert_eq!(
        next.city_scroll(),
        6,
        "scene replacement retains both hidden lists"
    );
}

#[test]
fn city_block_pointer_hover_pulses_and_selection_overrides_it() {
    let (mut assets, mut state, scene) = fixture();
    let encoded = |text: &str| text.bytes().map(|b| b - 32).collect::<Vec<_>>();
    assets.short_labels = std::array::from_fn(|_| encoded("Alpha Street"));
    assets.ownership_report_labels = std::array::from_fn(|_| encoded("Alpha District"));
    assets.text_palette[9] = 0xff13579b;
    assets.text_palette[3] = 0xff753159;
    state.attach_people(crate::city_people::Report {
        initialized: true,
        markers: vec![],
        rows: vec![],
    });
    state.attach_prestige(Some(prestige_report(1)));
    state.attach_ownership(Some(ownership_report(1)));
    let layout = assets.city_report_layout();
    let painted_alpha = |state: &Locator, palette: usize| {
        let rgb =
            [16, 8, 0].map(|shift| ((assets.text_palette[palette] >> shift) & 255) as f32 / 255.);
        let output = assets.city_report(state, &mut [Surface::solid()]).unwrap();
        output[0]
            .vertices
            .iter()
            .zip(&output[0].alpha)
            .filter_map(|(vertex, &alpha)| (vertex[3..6] == rgb).then_some(alpha))
            .collect::<Vec<_>>()
    };
    for (page, row) in [(1, 0), (3, 1)] {
        click(
            &mut state,
            &assets,
            &scene,
            center(assets.city_modes.buttons[page]),
        );
        let point = [
            ((layout.list.bounds[0] + 10.) * 2.) as i32,
            ((layout.list.bounds[1] + 4. + row as f32 * report_text::ROW_PITCH) * 2.) as i32,
        ];
        route(&mut state, &assets, point).pointer();
        assert_eq!(state.hover, Some(Action::OwnershipBlock(0)));
        for tick in [4, 12] {
            state.dirty = false;
            state.observe_animation_ticks(tick, tick);
            assert!(state.dirty, "animation invalidates the hovered list");
            assert_eq!(
                painted_alpha(&state, 9),
                vec![openmt2001::frontend_list::pulse_alpha(tick); 6]
            );
        }
        route(&mut state, &assets, [1000, 800]).pointer();
        assert!(painted_alpha(&state, 9).is_empty());
        click(&mut state, &assets, &scene, point);
        assert_eq!(state.city_selection[usize::from(page == 3)], Some(0));
        assert_eq!(painted_alpha(&state, 3), vec![255; 6]);
        assert!(painted_alpha(&state, 9).is_empty());
        route(&mut state, &assets, [1000, 800]).pointer();
        assert_eq!(painted_alpha(&state, 3), vec![255; 6]);
    }
    // Ownership headings are inert and never receive the block's hover band.
    route(
        &mut state,
        &assets,
        [100, ((layout.list.bounds[1] + 4.) * 2.) as i32],
    )
    .pointer();
    assert_eq!(state.hover, None);
    assert!(painted_alpha(&state, 9).is_empty());
}

#[test]
fn rich_lists_reach_the_terminal_viewport_with_wheel_arrows_and_track_bins() {
    for page in 0..6 {
        let (mut assets, mut state, scene) = fixture();
        // A whole-pitch height exposes the old extra viewport inset.
        assets.list = [30., 80., 174., 190.];
        state.player_info = page == 5;
        state.city_info = matches!(page, 3 | 4);
        state.prestige_mode = page == 3;
        state.ownership_mode = page == 4;
        state.my_business = page == 2;
        state.commodity = page == 1;
        state.rows = (0..37).map(|kind| Row { label: kind, kind }).collect();
        state.owned_rows = (0..37)
            .map(|label| OwnedRow {
                label,
                building: None,
            })
            .collect();
        state.prestige = Some(prestige_report(37));
        state.ownership = Some(ownership_report(36)); // includes one heading
        state.player.rows = vec![
            crate::player_info::Row {
                style: 0,
                label: 1,
                amount: 7f32.to_bits(),
            };
            37
        ];
        let (layout, count) = assets.active_list(&state).unwrap();
        assert_eq!(count, 37);
        let visible = ((layout.list.bounds[3] - layout.list.bounds[1]) / 11.) as usize;
        assert_eq!(layout.list.visible_rows(), visible);
        let maximum = 38 - visible;
        let list = center(layout.list.bounds);
        let offset = |state: &Locator| match page {
            2 => state.owned_scroll,
            3 | 4 => state.city_scroll(),
            5 => state.player.scroll,
            _ => state.scroll,
        };
        route(&mut state, &assets, list).wheel(1000);
        assert_eq!(offset(&state), maximum, "page {page}: terminal offset");
        assert_eq!(count - offset(&state), visible - 1, "one blank slot");
        route(&mut state, &assets, list).wheel(-1000);
        assert_eq!(offset(&state), 0);
        if page == 2 {
            // Retained reports refresh owned rows in their callback, rather
            // than rebuilding this invented list from the empty scene.
            state.strategic_state = Some(strategic::selector_boundary_tests::state_fixture(
                crate::compatibility::Mode::Modern,
                strategic::EnabledBufferProvenance::Unrepresented,
            ));
        }
        let arrows = ui::slider_arrows(layout.scrollbar, true);
        let down = center(arrows[1]);
        route(&mut state, &assets, down).button(&scene, true);
        for _ in 0..80 {
            state.service_held(&assets, Some(down));
        }
        assert_eq!(offset(&state), maximum, "page {page}: held bottom clamp");
        route(&mut state, &assets, down).button(&scene, false);
        let track = ui::slider_track(layout.scrollbar, true);
        // Halfway maps to the upper middle bin with the terminal slot.
        let mut middle = center(track);
        middle[1] = ((track[1] + track[3]) * 0.5).ceil() as i32 * 2;
        route(&mut state, &assets, middle).button(&scene, true);
        state.service_held(&assets, Some(middle));
        assert_eq!(
            offset(&state),
            maximum.div_ceil(2),
            "page {page}: track bin"
        );
        let bottom = [middle[0], ((track[3] - 1.) * 2.) as i32];
        state.service_held(&assets, Some(bottom));
        assert_eq!(offset(&state), maximum);
        route(&mut state, &assets, middle).button(&scene, false);
        state.service_held(&assets, Some(middle));
        assert_eq!(offset(&state), maximum, "release retires track capture");
    }
}

#[test]
fn full_rich_viewport_enables_the_terminal_slot_but_short_lists_do_not() {
    let (mut assets, mut state, scene) = fixture();
    assets.list = [30., 80., 174., 190.];
    state.player_info = false;
    state.my_business = false;
    for (count, expected) in [(0, 0), (9, 0), (10, 1), (11, 2)] {
        state.rows = (0..count).map(|kind| Row { label: kind, kind }).collect();
        route(&mut state, &assets, [100, 180]).wheel(100);
        assert_eq!(state.scroll, expected);
        let down = center(ui::slider_arrows(assets.scrollbar, true)[1]);
        assert_eq!(
            assets.hit(&state, down),
            if expected == 0 {
                Action::None
            } else {
                Action::Scroll(1)
            }
        );
        if expected > 0 {
            let last_slot = [100, (83. * 2. + 9. * 22.) as i32];
            assert_eq!(assets.hit(&state, last_slot), Action::None);
            route(&mut state, &assets, last_slot).button(&scene, true);
            state.service_held(&assets, Some(last_slot));
            route(&mut state, &assets, last_slot).button(&scene, false);
            assert_eq!(state.selected, None);
        }
    }
}

#[test]
fn pressed_locator_buttons_keep_ownership_across_rows_arrows_and_track() {
    for side_tab in [false, true] {
        let (mut assets, mut state, scene) = fixture();
        assets.list = [30., 80., 174., 190.];
        state.player_info = false;
        state.my_business = false;
        state.saved_panels = true;
        state.rows = (0..50).map(|kind| Row { label: kind, kind }).collect();
        state.selected = Some(7);
        let origin = if side_tab {
            [32, 224]
        } else {
            center(assets.city_modes.buttons[1])
        };
        let expected = if side_tab {
            Action::Toggle
        } else {
            Action::Mode(1)
        };
        assert_eq!(assets.hit(&state, origin), expected);
        let row = [100, 170];
        let down = center(ui::slider_arrows(assets.scrollbar, true)[1]);
        let track = center(ui::slider_track(assets.scrollbar, true));
        assert_eq!(assets.hit(&state, row), Action::Select(0));
        for release in [row, origin] {
            route(&mut state, &assets, origin).button(&scene, true);
            for point in [row, down, track, [1000, 800], origin] {
                route(&mut state, &assets, point).pointer();
                for _ in 0..20 {
                    state.service_held(&assets, Some(point));
                }
                route(&mut state, &assets, point).wheel(3);
                assert_eq!(state.selected, Some(7), "button cannot select a row");
                assert_eq!(state.scroll, 0, "button cannot acquire the indicator");
                assert!(state.open, "button acts only on matching release");
            }
            route(&mut state, &assets, release).button(&scene, false);
            // 0x411860 returns before parent effects for the active side tab.
            assert!(state.open);
            assert_eq!(
                state.take_tutorial_control(),
                (!side_tab && release == origin).then_some(25)
            );
            state.service_held(&assets, Some(row));
            assert_eq!(state.selected, Some(7), "release ends ownership");
            state.open = true;
        }
        route(&mut state, &assets, row).button(&scene, true);
        state.service_held(&assets, Some(row));
        assert_eq!(state.selected, Some(0), "a fresh row press still selects");
        route(&mut state, &assets, row).button(&scene, false);
        route(&mut state, &assets, origin).button(&scene, true);
        state.cancel_press();
        state.service_held(&assets, Some(down));
        assert_eq!(state.scroll, 0, "cancellation retires the captured button");
        route(&mut state, &assets, row).wheel(3);
        assert_eq!(state.scroll, 3, "wheel resumes after cancellation");
    }
}

#[test]
fn scene_replacement_keeps_numeric_hidden_city_origins_after_reordering_or_removal() {
    let (assets, mut state, scene) = fixture();
    state.attach_people(crate::city_people::Report {
        initialized: true,
        markers: vec![],
        rows: vec![],
    });
    state.attach_prestige(Some(prestige_report(40)));
    state.attach_ownership(Some(ownership_report(35)));
    let list = center(assets.city_report_layout().list.bounds);
    for (page, offset) in [(1, 3), (3, 6)] {
        click(
            &mut state,
            &assets,
            &scene,
            center(assets.city_modes.buttons[page]),
        );
        route(&mut state, &assets, list).wheel(offset);
    }
    click(
        &mut state,
        &assets,
        &scene,
        center(assets.city_modes.buttons[0]),
    );
    assert_eq!([state.prestige_scroll, state.ownership_scroll], [3, 6]);
    for remove in [false, true] {
        let (_, mut next, _) = fixture();
        next.city_people = state.city_people.clone();
        let mut prestige = prestige_report(40);
        prestige.rows.reverse();
        if remove {
            prestige
                .rows
                .retain(|row| *row != crate::city_prestige::Row::Block(3));
        }
        next.prestige = Some(prestige);
        let mut ownership = ownership_report(35);
        ownership.groups[0].reverse();
        if remove {
            ownership.groups[0].retain(|&id| id != 5);
        }
        next.ownership = Some(ownership);
        next.retain_refresh_ui_from(&state, [19; 2], &[], &[])
            .unwrap();
        assert_eq!([next.prestige_scroll, next.ownership_scroll], [3, 6]);
        next.attach_prestige(Some(prestige_report(2)));
        next.attach_ownership(Some(ownership_report(1)));
        assert_eq!([next.prestige_scroll, next.ownership_scroll], [0, 0]);
    }
}

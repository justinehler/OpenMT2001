use super::scroll_test_support::{synthetic_assets, view};
use super::*;

fn service_tick(view: &mut View, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
    view.ui_tick = view.ui_tick.wrapping_add(1);
    view.service_held(assets, pointer)
}

#[test]
fn save_as_buttons_cue_on_entry_and_reentry_without_activating_on_release_off() {
    let assets = synthetic_assets();
    for (index, bounds) in NAME_BUTTONS.into_iter().enumerate() {
        let point = Some([(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5]);
        let mut view = View {
            visible: true,
            modal: Some(Modal::Name),
            name: "Trial".into(),
            ..View::default()
        };
        assert!(
            !view.pointer_click_cue(&assets, point),
            "idle hover is silent"
        );
        assert!(view.mouse(&assets, point, true).is_none());
        assert!(view.pointer_click_cue(&assets, point));
        assert!(
            !view.pointer_click_cue(&assets, point),
            "stationary hold is silent"
        );
        assert!(!view.pointer_click_cue(&assets, None));
        assert!(
            view.pointer_click_cue(&assets, point),
            "held re-entry clicks"
        );
        assert!(view.mouse(&assets, None, false).is_none());
        assert!(!view.pointer_click_cue(&assets, None));
        assert_eq!(
            view.modal,
            Some(Modal::Name),
            "release off cancels either action"
        );
        assert!(view.mouse(&assets, point, true).is_none());
        assert!(view.pointer_click_cue(&assets, point));
        let action = view.mouse(&assets, point, false);
        assert_eq!(
            action,
            (index == 0).then(|| Action::NewName("Trial".into()))
        );
        assert_eq!(view.modal, None);
        assert!(!view.pointer_click_cue(&assets, point), "release is silent");
    }
    let center = |b: [f32; 4]| Some([(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5]);
    let mut view = View {
        visible: true,
        modal: Some(Modal::Name),
        ..View::default()
    };
    let save = center(NAME_BUTTONS[0]);
    let cancel = center(NAME_BUTTONS[1]);
    view.mouse(&assets, save, true);
    assert!(
        !view.pointer_click_cue(&assets, save),
        "empty-name Save is silent"
    );
    assert!(
        view.pointer_click_cue(&assets, cancel),
        "Cancel remains enabled"
    );
    view.busy = true;
    assert!(!view.pointer_click_cue(&assets, cancel));
    view.busy = false;
    view.visible = false;
    assert!(!view.pointer_click_cue(&assets, cancel));
}

#[test]
fn save_as_buttons_cue_on_entry_and_reentry_without_activating_on_release_off() {
    let assets = synthetic_assets();
    for (index, bounds) in NAME_BUTTONS.into_iter().enumerate() {
        let point = Some([(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5]);
        let mut view = View {
            visible: true,
            modal: Some(Modal::Name),
            name: "Trial".into(),
            ..View::default()
        };
        assert!(
            !view.pointer_click_cue(&assets, point),
            "idle hover is silent"
        );
        assert!(view.mouse(&assets, point, true).is_none());
        assert!(view.pointer_click_cue(&assets, point));
        assert!(
            !view.pointer_click_cue(&assets, point),
            "stationary hold is silent"
        );
        assert!(!view.pointer_click_cue(&assets, None));
        assert!(
            view.pointer_click_cue(&assets, point),
            "held re-entry clicks"
        );
        assert!(view.mouse(&assets, None, false).is_none());
        assert!(!view.pointer_click_cue(&assets, None));
        assert_eq!(
            view.modal,
            Some(Modal::Name),
            "release off cancels either action"
        );
        assert!(view.mouse(&assets, point, true).is_none());
        assert!(view.pointer_click_cue(&assets, point));
        let action = view.mouse(&assets, point, false);
        assert_eq!(
            action,
            (index == 0).then(|| Action::NewName("Trial".into()))
        );
        assert_eq!(view.modal, None);
        assert!(!view.pointer_click_cue(&assets, point), "release is silent");
    }
    let center = |b: [f32; 4]| Some([(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5]);
    let mut view = View {
        visible: true,
        modal: Some(Modal::Name),
        ..View::default()
    };
    let save = center(NAME_BUTTONS[0]);
    let cancel = center(NAME_BUTTONS[1]);
    view.mouse(&assets, save, true);
    assert!(
        !view.pointer_click_cue(&assets, save),
        "empty-name Save is silent"
    );
    assert!(
        view.pointer_click_cue(&assets, cancel),
        "Cancel remains enabled"
    );
    view.busy = true;
    assert!(!view.pointer_click_cue(&assets, cancel));
    view.busy = false;
    view.visible = false;
    assert!(!view.pointer_click_cue(&assets, cancel));
}

#[test]
fn save_final_scroll_step_and_pointer_bins_include_the_empty_bottom_slot() {
    let assets = synthetic_assets();
    assert_eq!(assets.list_layout.visible_rows(), 21);
    for (rows, maximum) in [(0, 0), (20, 0), (21, 1), (22, 2), (40, 20)] {
        let mut view = view(rows);
        view.scroll(&assets, 100);
        assert_eq!(view.first, maximum);
        if maximum > 0 {
            assert_eq!(assets.list_hit([40., 338.], view.first, rows), None);
            assert_eq!(
                assets.list_hit([40., 326.], view.first, rows),
                Some(rows - 1)
            );
        }
        view.scroll(&assets, -100);
        assert_eq!(view.first, 0);
        // Bottom arrow reaches the same limit as wheel input.
        for _ in 0..maximum + 2 {
            view.mouse(&assets, Some([311., 374.]), true);
            view.mouse(&assets, Some([311., 374.]), false);
        }
        assert_eq!(view.first, maximum);
        // 0x432260 truncates the pointer to integer pixels before dividing
        // the 113..364 track into maximum+1 bins.
        for y in 113..=364 {
            view.mouse(&assets, Some([311., y as f32]), true);
            let expected = (((y - 113) as usize * (maximum + 1)) / 251).min(maximum);
            assert_eq!(view.first, expected, "rows={rows}, y={y}");
            view.mouse(&assets, None, false);
        }
    }
}

#[test]
fn save_hover_pulses_on_unselected_rows_and_selection_keeps_its_color() {
    let assets = synthetic_assets();
    let mut view = view(22);
    view.first = 1;
    view.selected = Some(1);
    for tick in 0..32 {
        view.ui_tick = tick;
        let surfaces = assets.surfaces(&view, Some([40., 114.]), 255).unwrap();
        let rects = solid_rects(&surfaces[0]);
        assert!(rects.contains(&(assets.list_layout.highlight(0), 0xff288be1)));
        assert!(rects.contains(&(
            assets.list_layout.highlight(1),
            openmt2001::frontend_list::hover_color(tick),
        )));
        let surfaces = assets.surfaces(&view, Some([40., 102.]), 255).unwrap();
        assert!(
            !solid_rects(&surfaces[0])
                .iter()
                .any(|(_, c)| c & 0x00ff_ffff == 0x006e_d1e1)
        );
    }
    for pointer in [None, Some([400., 114.]), Some([40., 358.])] {
        let surfaces = assets.surfaces(&view, pointer, 255).unwrap();
        assert!(
            !solid_rects(&surfaces[0])
                .iter()
                .any(|(_, c)| c & 0x00ff_ffff == 0x006e_d1e1)
        );
    }
    view.mouse(&assets, Some([311., 240.]), true);
    let surfaces = assets.surfaces(&view, Some([700., 700.]), 255).unwrap();
    let rects = solid_rects(&surfaces[1]);
    assert!(rects[2..5].iter().all(|(_, c)| *c == 0xff104790));
    assert!(rects[5..8].iter().all(|(_, c)| *c == 0xff90c0e0));
    view.mouse(&assets, None, false);
    let surfaces = assets.surfaces(&view, None, 255).unwrap();
    let rects = solid_rects(&surfaces[1]);
    assert!(rects[2..5].iter().all(|(_, c)| *c == 0xff90c0e0));
    assert!(rects[5..8].iter().all(|(_, c)| *c == 0xff104790));
}

#[test]
fn save_held_scroll_arrows_repeat_pause_clamp_and_stay_inert_without_overflow() {
    let assets = synthetic_assets();
    let arrows = ui::slider_arrows(LIST_SCROLL, true);
    let center = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
    let up = center(arrows[0]);
    let down = center(arrows[1]);
    let off = [400., 200.];

    let mut view = view(30);
    let maximum = assets.scroll_maximum(&view, 0);
    assert_eq!(maximum, 10);

    // Press steps immediately (count 0 -> 1).
    view.mouse(&assets, Some(down), true);
    assert_eq!(view.first, 1);
    // Pointer move while staying on the arrow does not advance repeat ticks.
    assert!(!view.drag(&assets, Some(down)));
    assert_eq!(view.first, 1);
    // Counts 1..=4 produce no step.
    for _ in 1..=4 {
        assert!(!service_tick(&mut view, &assets, Some(down)));
        assert_eq!(view.first, 1);
    }
    // Moving off the arrow pauses the counter without resetting it.
    for _ in 0..5 {
        assert!(!service_tick(&mut view, &assets, Some(off)));
        assert_eq!(view.first, 1);
    }
    // Re-entering the arrow on pointer move does not pulse or skip ticks.
    assert!(!view.drag(&assets, Some(down)));
    assert_eq!(view.first, 1);
    // Remaining skipped counts 5..=10 produce no step.
    for _ in 5..=10 {
        assert!(!service_tick(&mut view, &assets, Some(down)));
        assert_eq!(view.first, 1);
    }
    // After count 10, every service tick steps by one.
    assert!(service_tick(&mut view, &assets, Some(down)));
    assert_eq!(view.first, 2);
    assert!(service_tick(&mut view, &assets, Some(down)));
    assert_eq!(view.first, 3);
    // Pausing after the delay resumes immediately on the next service tick.
    assert!(!service_tick(&mut view, &assets, Some(off)));
    assert_eq!(view.first, 3);
    assert!(service_tick(&mut view, &assets, Some(down)));
    assert_eq!(view.first, 4);
    // Release does not add an extra step and clears the repeat counter.
    view.mouse(&assets, Some(down), false);
    assert_eq!(view.first, 4);

    // Next press resets the delay, then repeats until clamping at the bottom.
    view.mouse(&assets, Some(down), true);
    assert_eq!(view.first, 5);
    for _ in 1..=10 {
        assert!(!service_tick(&mut view, &assets, Some(down)));
    }
    assert_eq!(view.first, 5);
    for expected in 6..=maximum {
        assert!(service_tick(&mut view, &assets, Some(down)));
        assert_eq!(view.first, expected);
    }
    assert!(!service_tick(&mut view, &assets, Some(down)));
    assert_eq!(view.first, maximum);
    view.mouse(&assets, Some(down), false);
    assert_eq!(view.first, maximum);

    // Up arrow steps on press, skips 1..=10, repeats, and clamps at 0.
    view.mouse(&assets, Some(up), true);
    assert_eq!(view.first, maximum - 1);
    for _ in 1..=10 {
        assert!(!service_tick(&mut view, &assets, Some(up)));
    }
    assert_eq!(view.first, maximum - 1);
    for expected in (0..maximum - 1).rev() {
        assert!(service_tick(&mut view, &assets, Some(up)));
        assert_eq!(view.first, expected);
    }
    assert!(!service_tick(&mut view, &assets, Some(up)));
    assert_eq!(view.first, 0);
    view.mouse(&assets, Some(up), false);
    assert_eq!(view.first, 0);

    // A non-scrolling list keeps both arrows inactive.
    let mut short = self::view(5);
    assert_eq!(assets.scroll_maximum(&short, 0), 0);
    for arrow in [down, up] {
        short.mouse(&assets, Some(arrow), true);
        assert_eq!(short.first, 0);
        for _ in 0..15 {
            assert!(!service_tick(&mut short, &assets, Some(arrow)));
        }
        short.mouse(&assets, Some(arrow), false);
        assert_eq!(short.first, 0);
    }
}

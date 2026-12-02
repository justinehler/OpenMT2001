use super::scroll_test_support::{synthetic_assets, view};
use super::*;

fn service_tick(view: &mut View, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
    view.ui_tick = view.ui_tick.wrapping_add(1);
    view.service_held(assets, pointer)
}

#[test]
fn save_as_buttons_capture_the_entry_cue_without_activating_on_release_off() {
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
            !view.pointer_click_cue(&assets, point),
            "captured held re-entry stays silent"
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
            service_tick(&mut view, &assets, Some([311., y as f32]));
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
    service_tick(&mut view, &assets, Some([311., 240.]));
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
    assert!(!view.service_held(&assets, Some(down)));
    assert_eq!(view.first, 1);
    // Counts 1..=4 produce no step.
    for _ in 1..=4 {
        assert!(!service_tick(&mut view, &assets, Some(down)));
        assert_eq!(view.first, 1);
    }
    // Off-arrow services advance the counter while suppressing scrolling.
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    for _ in 0..pause {
        assert!(!service_tick(&mut view, &assets, Some(off)));
        assert_eq!(view.first, 1);
    }
    // Re-entering the arrow on pointer move does not pulse or skip ticks.
    assert!(!view.service_held(&assets, Some(down)));
    assert_eq!(view.first, 1);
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

#[test]
fn held_arrow_capture_keeps_its_direction_when_dragged_to_the_opposite_arrow() {
    let assets = synthetic_assets();
    let arrows = ui::slider_arrows(LIST_SCROLL, true);
    let center = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    for part in 0..2 {
        let mut view = view(80);
        view.scroll(&assets, 15);
        let start = view.first;
        let pressed = center(arrows[part]);
        let opposite = center(arrows[1 - part]);
        view.mouse(&assets, Some(pressed), true);
        let step = |value: usize| if part == 0 { value - 1 } else { value + 1 };
        assert_eq!(view.first, step(start));
        assert!(
            !view.service_held(&assets, Some(opposite)),
            "move cannot switch the owner"
        );
        for _ in 0..pause {
            assert!(!service_tick(&mut view, &assets, Some(opposite)));
            assert_eq!(view.first, step(start));
        }
        assert!(service_tick(&mut view, &assets, Some(opposite)));
        assert_eq!(
            view.first,
            step(step(start)),
            "pulse belongs to pressed arrow"
        );
        view.mouse(&assets, Some(opposite), false);
        assert!(!service_tick(&mut view, &assets, Some(opposite)));
        assert_eq!(view.first, step(step(start)));
        view.mouse(&assets, Some(opposite), true);
        assert_eq!(view.first, step(start), "new press may change direction");
        view.mouse(&assets, None, false);
    }
}

#[test]
fn held_arrow_capture_cannot_transfer_between_overflowing_scrollbars() {
    let mut assets = synthetic_assets();
    assets.bounds[21] = [338., 287., 588., 379.];
    let mut catalog = openmt2001::level_catalog::Catalog::default();
    catalog
        .register(
            openmt2001::level_catalog::Registration {
                id: 77,
                directory: b"invented".to_vec(),
                checksum: 0,
                labels: openmt2001::level_catalog::Labels::Literal {
                    title: b"Invented trial".to_vec(),
                    description: "Invented description for scrolling. "
                        .repeat(24)
                        .into_bytes(),
                },
            },
            true,
            true,
        )
        .unwrap();
    assets.set_level_catalog(&catalog);
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    let center = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
    let bars = [LIST_SCROLL, INFO_SCROLL];
    for bar in 0..2 {
        let mut view = view(80);
        for slot in &mut view.slots {
            slot.metadata = Ok([77, 5, 9, 12]);
        }
        let row = Some([40., 102.]);
        view.mouse(&assets, row, true);
        service_tick(&mut view, &assets, row);
        view.mouse(&assets, row, false);
        assert!(assets.scroll_maximum(&view, 0) > 0);
        assert!(assets.scroll_maximum(&view, 1) > 0);
        let pressed = Some(center(ui::slider_arrows(bars[bar], true)[1]));
        let other = Some(center(ui::slider_arrows(bars[1 - bar], true)[1]));
        view.mouse(&assets, pressed, true);
        let mut expected = [view.first, view.info_first];
        assert_eq!(expected[bar], 1);
        view.service_held(&assets, other);
        for _ in 0..pause + 2 {
            service_tick(&mut view, &assets, other);
        }
        assert_eq!(
            [view.first, view.info_first],
            expected,
            "other scrollbar cannot capture or scroll"
        );
        assert!(!view.service_held(&assets, pressed));
        assert!(service_tick(&mut view, &assets, pressed));
        expected[bar] += 1;
        assert_eq!(
            [view.first, view.info_first],
            expected,
            "captured delay advanced outside its scrollbar"
        );
        view.mouse(&assets, other, false);
        assert!(!service_tick(&mut view, &assets, other));
        view.mouse(&assets, other, true);
        expected[1 - bar] += 1;
        assert_eq!(
            [view.first, view.info_first],
            expected,
            "new press may capture another scrollbar"
        );
        view.mouse(&assets, None, false);
    }
}

#[test]
fn backspace_cancels_selected_save_confirmations_without_editing_the_name() {
    let mut assets = synthetic_assets();
    for (index, region) in [22, 23, 24].into_iter().enumerate() {
        let left = 100. + index as f32 * 110.;
        assets.bounds[region] = [left, 400., left + 90., 420.];
    }
    let center = |b: [f32; 4]| Some([(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.]);
    let mut view = view(1);
    let row = Some([40., 100.]);
    view.mouse(&assets, row, true);
    // Rows are selected by a held UI service sample, not by a short click.
    service_tick(&mut view, &assets, row);
    view.mouse(&assets, row, false);
    assert_eq!(view.selected_name(), Some("Slot0"));
    for button in [Button::Save, Button::Delete] {
        let point = center(assets.bounds(button));
        view.mouse(&assets, point, true);
        view.mouse(&assets, point, false);
        assert!(view.generic_prompt().is_some());
        // Intro's Backspace branch invokes this public input entry point.
        view.erase();
        assert!(view.generic_prompt().is_none(), "{button:?} negative reply");
        assert_eq!(view.selected_name(), Some("Slot0"));
        assert_eq!(view.slots.len(), 1);
        assert!(
            view.enter().is_none(),
            "cancellation cannot emit a save/delete action"
        );
        view.mouse(&assets, point, true);
        view.mouse(&assets, point, false);
        assert_eq!(
            view.enter(),
            Some(match button {
                Button::Save => Action::ExistingSlot("0.sav".into()),
                Button::Delete => Action::DeleteSlot("0.sav".into()),
                _ => unreachable!(),
            })
        );
    }
    let point = center(assets.bounds(Button::SaveAs));
    view.mouse(&assets, point, true);
    view.mouse(&assets, point, false);
    view.input(&assets, "Qev");
    view.erase();
    assert_eq!(
        view.enter(),
        Some(Action::NewName("Qe".into())),
        "Save As keeps text erasure"
    );
}

#[test]
fn save_track_waits_for_held_capture_and_can_repick_before_it() {
    let assets = synthetic_assets();
    let mut view = view(80);
    let track = Some([311., 250.]);
    view.mouse(&assets, track, true);
    assert_eq!(view.first, 0, "press does not sample track");
    let row = Some([40., 114.]);
    view.service_held(&assets, row);
    service_tick(&mut view, &assets, row);
    assert_eq!(view.first, 0, "uncaptured track permits repick");
    assert_eq!(view.selected, Some(1));
    view.mouse(&assets, row, false);
    view.mouse(&assets, track, true);
    service_tick(&mut view, &assets, track);
    assert!(view.first > 0);
    view.service_held(&assets, Some([700., 700.]));
    service_tick(&mut view, &assets, Some([700., 700.]));
    let bottom = view.first;
    view.mouse(&assets, Some([700., -100.]), false);
    service_tick(&mut view, &assets, Some([700., -100.]));
    assert_eq!(view.first, bottom, "release does not sample");
}

#[test]
fn save_rows_require_a_ui_held_sample() {
    let assets = synthetic_assets();
    let mut view = view(3);
    let (a, b) = (Some([40., 102.]), Some([40., 114.]));
    view.mouse(&assets, a, true);
    view.mouse(&assets, a, false);
    assert_eq!(view.selected, None, "short click is inert");
    view.mouse(&assets, a, true);
    view.service_held(&assets, b); // no elapsed UI tick, including a pointer move
    assert_eq!(view.selected, None, "motion/redraw is not a held service");
    service_tick(&mut view, &assets, b);
    assert_eq!(view.selected, Some(1));
    view.mouse(&assets, a, false);
    assert_eq!(view.selected, Some(1), "release adds no sample");
}

#[test]
fn save_confirmation_keys_wait_for_physical_sampled_modal_arming() {
    use winit::keyboard::{KeyCode, NamedKey, PhysicalKey};
    let mut assets = synthetic_assets();
    assets.bounds[23] = [100., 400., 190., 420.];
    assets.bounds[22] = [210., 400., 300., 420.];
    for button in [Button::Save, Button::Delete] {
        for key in [NamedKey::Enter, NamedKey::Backspace] {
            let mut view = view(1);
            let row = Some([40., 100.]);
            view.mouse(&assets, row, true);
            service_tick(&mut view, &assets, row);
            view.mouse(&assets, row, false);
            let bounds = assets.bounds(button);
            let point = Some([(bounds[0] + bounds[2]) / 2., (bounds[1] + bounds[3]) / 2.]);
            view.mouse(&assets, point, true);
            view.mouse(&assets, point, false);
            assert!(view.generic_prompt().is_some());
            assert!(
                view.key(key).is_none(),
                "logical key cannot bypass modal arming"
            );
            assert!(view.generic_prompt().is_some(), "logical key cannot reply");
            let mut keys = crate::desktop_quit::Keys::default();
            let code = if key == NamedKey::Enter {
                KeyCode::Enter
            } else {
                KeyCode::Backspace
            };
            keys.physical(PhysicalKey::Code(code), true, false);
            assert!(
                view.ui_event1(keys.sample()).is_none(),
                "first service only arms"
            );
            assert!(
                view.ui_event1(keys.sample()).is_none(),
                "held opening key is not a new edge"
            );
            assert!(view.generic_prompt().is_some());
            keys.physical(PhysicalKey::Code(code), false, false);
            assert!(view.ui_event1(keys.sample()).is_none());
            keys.physical(PhysicalKey::Code(code), true, false);
            keys.physical(PhysicalKey::Code(code), false, false);
            assert!(
                view.ui_event1(keys.sample()).is_none(),
                "tap between services is dropped"
            );
            keys.physical(PhysicalKey::Code(KeyCode::NumpadEnter), true, false);
            assert!(view.key(NamedKey::Enter).is_none());
            assert!(view.ui_event1(keys.sample()).is_none());
            assert!(view.generic_prompt().is_some(), "keypad Enter cannot reply");
            keys.physical(PhysicalKey::Code(code), true, false);
            assert_eq!(
                view.ui_event1(keys.sample()),
                (key == NamedKey::Enter).then(|| match button {
                    Button::Save => Action::ExistingSlot("0.sav".into()),
                    Button::Delete => Action::DeleteSlot("0.sav".into()),
                    _ => unreachable!(),
                })
            );
            assert!(
                view.generic_prompt().is_none(),
                "fresh sampled edge replies"
            );
        }
    }
}

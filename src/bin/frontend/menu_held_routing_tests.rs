//! Pointer regressions use invented geometry/text and no original files or GPU.
use super::*;

pub(crate) const OFF: [f32; 2] = [-20., -20.];
pub(crate) fn center(b: [f32; 4]) -> [f32; 2] {
    [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5]
}

/// Drive the same Menu edges/motion and cue sampler consumed by App. Sound
/// admission retains the captured child while armed release still checks its bounds.
pub(crate) fn sequence(menu: &mut Menu, point: [f32; 2], across: [f32; 2]) {
    menu.pointer(point);
    assert!(!menu.light_click_on_held_entry(), "hover is silent");
    menu.mouse_button(true);
    assert!(menu.light_click_on_held_entry(), "press at {point:?}");
    for _ in 0..3 {
        menu.pointer(point);
        assert!(!menu.light_click_on_held_entry(), "stationary hold");
    }
    menu.pointer(across);
    assert!(
        !menu.light_click_on_held_entry(),
        "captured button suppresses other entries"
    );
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(point);
    assert!(
        !menu.light_click_on_held_entry(),
        "held re-entry after crossing"
    );
    menu.pointer(OFF);
    assert!(!menu.light_click_on_held_entry(), "non-button leave");
    menu.pointer(point);
    assert!(
        !menu.light_click_on_held_entry(),
        "held re-entry after leave"
    );
    menu.pointer(OFF);
    assert!(!menu.light_click_on_held_entry());
    menu.mouse_button(false);
    assert!(
        !menu.light_click_on_held_entry(),
        "release-off cancels silently"
    );
}

pub(crate) fn silent(menu: &mut Menu, point: [f32; 2]) {
    menu.pointer(point);
    menu.mouse_button(true);
    for p in [point, OFF, point] {
        menu.pointer(p);
        assert!(
            !menu.light_click_on_held_entry(),
            "disabled/non-button {point:?}"
        );
    }
    menu.pointer(OFF);
    menu.mouse_button(false);
    assert!(!menu.light_click_on_held_entry());
}

#[test]
fn mode3_registration_menu_route_respects_empty_and_mandatory_gates() {
    let scratch = tempfile::tempdir().unwrap();
    for mandatory in [false, true] {
        let mut menu = Menu::routing_test_fixture(scratch.path());
        menu.profile = crate::profile::Profile::routing_test_fixture(
            scratch.path(),
            if mandatory {
                vec![]
            } else {
                vec!["Trial".into()]
            },
        );
        if !mandatory {
            menu.profile.open_selection();
            menu.profile.activate(0); // New, using the production transition.
        }
        let ok = [250., 275.];
        let cancel = [390., 275.];
        silent(&mut menu, ok); // empty name
        silent(&mut menu, [320., 225.]); // name field, never a button
        menu.input("Fresh");
        if mandatory {
            silent(&mut menu, cancel);
            // One admitted button; OFF is deliberately silent instead of crossing.
            menu.pointer(ok);
            menu.mouse_button(true);
            assert!(menu.light_click_on_held_entry());
            menu.pointer(ok);
            assert!(!menu.light_click_on_held_entry());
            menu.pointer(OFF);
            assert!(!menu.light_click_on_held_entry());
            menu.pointer(ok);
            assert!(!menu.light_click_on_held_entry());
            menu.pointer(OFF);
            menu.mouse_button(false);
            assert!(!menu.light_click_on_held_entry());
        } else {
            sequence(&mut menu, ok, cancel);
            sequence(&mut menu, cancel, ok);
        }
        assert_eq!(menu.profile.name.as_deref(), Some("Fresh"));
        assert!(menu.profile.visible);
        assert_eq!(menu.profile.store.names.len(), usize::from(!mandatory));
        // A matching release commits only after all held-entry checks.
        menu.pointer(ok);
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert_eq!(menu.profile.name.as_deref(), Some("Fresh"));
        menu.mouse_button(false);
        assert!(!menu.light_click_on_held_entry());
        assert!(menu.profile.store.names.iter().any(|name| name == "Fresh"));
        assert_eq!(menu.profile.visible, !mandatory);
    }
}

#[test]
fn mode3_profile_prompt_menu_route_preserves_delete_and_duplicate_replies() {
    let scratch = tempfile::tempdir().unwrap();
    let mut menu = Menu::routing_test_fixture(scratch.path());
    menu.profile.open_selection();
    menu.profile.activate(1); // Delete selected profile.
    assert!(menu.profile.prompt_pending());
    let buttons = menu.assets.prompts.frontend_dialog_buttons(2);
    for i in 0..2 {
        sequence(&mut menu, center(buttons[i]), center(buttons[1 - i]));
        assert!(menu.profile.prompt_pending());
        assert_eq!(menu.profile.store.names, ["Trial", "Spare"]);
    }
    silent(&mut menu, [320., 200.]); // modal body
    menu.pointer(center(buttons[1]));
    menu.mouse_button(true);
    assert!(menu.light_click_on_held_entry());
    menu.mouse_button(false); // No closes without deleting.
    assert!(!menu.light_click_on_held_entry());
    assert!(!menu.profile.prompt_pending());
    assert_eq!(menu.profile.store.names.len(), 2);

    menu.profile.activate(0);
    menu.input("Trial");
    menu.profile.activate(0);
    assert!(menu.profile.prompt_pending());
    let ok = center(menu.assets.prompts.frontend_dialog_buttons(1)[0]);
    // The one-button duplicate modal cannot cue a second reply or body.
    silent(&mut menu, [320., 200.]);
    menu.pointer(ok);
    menu.mouse_button(true);
    assert!(menu.light_click_on_held_entry());
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(OFF);
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(ok);
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(OFF);
    menu.mouse_button(false);
    assert!(!menu.light_click_on_held_entry());
    assert!(menu.profile.prompt_pending());
    assert_eq!(menu.profile.name.as_deref(), Some("Trial"));
    menu.pointer(ok);
    menu.mouse_button(true);
    assert!(menu.light_click_on_held_entry());
    menu.mouse_button(false);
    assert!(!menu.light_click_on_held_entry());
    assert!(!menu.profile.prompt_pending());
    assert_eq!(menu.profile.name.as_deref(), Some(""));
    assert_eq!(menu.profile.store.names.len(), 2);
}

pub(crate) fn one_button_sequence(menu: &mut Menu, point: [f32; 2]) {
    menu.pointer(point);
    assert!(!menu.light_click_on_held_entry());
    menu.mouse_button(true);
    assert!(menu.light_click_on_held_entry());
    menu.pointer(point);
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(OFF);
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(point);
    assert!(!menu.light_click_on_held_entry());
    menu.pointer(OFF);
    assert!(!menu.light_click_on_held_entry());
    menu.mouse_button(false);
    assert!(!menu.light_click_on_held_entry());
}

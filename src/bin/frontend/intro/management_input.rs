//! Management dispatch shared by the window input and draw-time held service.
use super::*;
use crate::business_view::Assets;
use winit::event::MouseButton;

fn tutorial_events(view: &mut Inspection) {
    if let Some((control, event)) = view.operations.take_tutorial_producer() {
        view.send_tutorial_producer(control, event);
    }
    if let Some(id) = view.operations.take_tutorial_control()
        && view
            .live_status
            .as_ref()
            .is_some_and(|s| s.tutorial_enabled_controls.contains(&id))
    {
        view.send_tutorial_control(id);
    }
}

pub(in crate::intro) fn mouse(
    view: &mut Inspection,
    assets: &Assets,
    button: MouseButton,
    pressed: bool,
) -> bool {
    if !view.interface_input_enabled() {
        return true;
    }
    if !(view.main_panel_visible()
        && view.details_visible
        && !view.strategic
        && view.adjustment.is_none()
        && view.operations.building.is_some()
        && (view.operations.captured()
            || view
                .pointer
                .is_some_and(|p| assets.contains(p.map(|v| v as f32 * 0.5)))))
    {
        return false;
    }
    if button == MouseButton::Left {
        view.business_panel_mouse(assets, button, pressed);
        tutorial_events(view);
    }
    view.mouse_buttons = [false; 2];
    true
}

pub(in crate::intro) fn held(view: &mut Inspection, assets: &Assets) {
    if !view.interface_input_enabled() {
        return;
    }
    view.operations.pointer(
        assets,
        view.pointer
            .filter(|_| !view.toolbar_right_held)
            .map(|p| p.map(|v| v as f32 * 0.5)),
    );
    if view.main_panel_visible()
        && view.details_visible
        && !view.strategic
        && view.adjustment.is_none()
        && !view.options_visible()
        && !view.settings_visible()
        && !view.save_visible()
        && !view.prompts.blocks_controls()
        && !view.stats_requested
        && !view.toolbar_right_held
    {
        view.operations.held_update(assets);
        tutorial_events(view);
    } else if !view.toolbar_right_held {
        view.operations.cancel_press();
    }
}

pub(super) fn wheel(view: &mut Inspection, assets: &Assets, delta: i32) -> bool {
    if !(view.main_panel_visible()
        && view.details_visible
        && !view.strategic
        && view.operations.building.is_some()
        && view.operations.mode == 3
        && view
            .pointer
            .is_some_and(|p| assets.contains(p.map(|v| v as f32 * 0.5))))
    {
        return false;
    }
    view.operations.scroll_by(assets, delta);
    true
}

#[cfg(test)]
#[path = "management_input_tests.rs"]
mod tests;

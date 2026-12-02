//! Mouse admission shared by the live Intro dispatcher and CPU regressions.
use super::*;
use crate::locator::toolbar_collapse::{Action, Policy};
use winit::event::MouseButton;

impl Inspection {
    pub(in crate::intro) fn ordinary_toolbar_mouse(
        &mut self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
        button: MouseButton,
        pressed: bool,
    ) -> Option<(Policy, bool, Option<Action>)> {
        if button != MouseButton::Left {
            return None;
        }
        let policy = self.toolbar_policy(menu, blocks, true)?;
        let (consumed, action) = self.toolbar_input.mouse(
            policy,
            self.toolbar_bounds,
            self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
            pressed,
        );
        if self.citizen.active.is_some() && action == Some(Action::Info) {
            self.details_visible = true;
            self.send_tutorial_control(Action::Info.tutorial());
            return Some((policy, consumed, None));
        }
        Some((policy, consumed, action))
    }
}

impl Inspection {
    pub(in crate::intro) fn track_panel_right_button(
        &mut self,
        button: MouseButton,
        pressed: bool,
    ) {
        if button == MouseButton::Right && self.toolbar_right_held != pressed {
            self.toolbar_right_held = pressed;
            self.toolbar_input.cancel();
            if pressed {
                self.camera_focus.clear_child();
                self.icon_tooltip_dwell = Default::default();
                self.tooltip = None;
                self.tooltip_state = None;
            }
            // 0x43c8e0 drops the selected child during the override. Retire
            // captures immediately, including when a modal swallows this edge.
            self.market_share_panel.cancel_press();
            self.card_input.cancel_press();
            if let Some(comparison) = &mut self.comparison {
                comparison.cancel_press();
            }
            self.operations.cancel_press();
            self.auction_panel.cancel_press();
            self.tutorial_go_to_block_pressed = false;
            if let Some(planning) = &mut self.planning {
                planning.cancel_press();
            }
        }
    }

    pub(super) fn business_panel_mouse(
        &mut self,
        assets: &crate::business_view::Assets,
        button: MouseButton,
        pressed: bool,
    ) {
        if self.toolbar_right_held {
            self.operations.cancel_press();
            self.operations.pointer(assets, None);
        } else if button == MouseButton::Left {
            self.operations.mouse(
                assets,
                self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                pressed,
            );
        }
    }
}

/// The auction's left-edge route shares the primary panels' right override.
pub(super) fn auction_mouse(
    panel: &mut crate::auction_panel::View,
    assets: &crate::auction_panel::Assets,
    auction: &openmt2001::auction_panel::Auction,
    pointer: Option<[f32; 2]>,
    right_held: bool,
    pressed: bool,
) -> Option<u32> {
    if right_held {
        panel.cancel_press();
        None
    } else {
        panel.mouse(assets, auction, pointer, pressed)
    }
}

/// Returns whether a left edge was delivered, independently of activation.
pub(super) fn planning_mouse(
    planning: &mut crate::build_view::State,
    pointer: Option<[i32; 2]>,
    right_held: bool,
    button: MouseButton,
    pressed: bool,
) -> bool {
    if right_held {
        planning.cancel_press();
        false
    } else if button == MouseButton::Left {
        planning.input_mouse(pointer, pressed);
        true
    } else {
        false
    }
}

/// Comparison children share the primary group's right-button override.
pub(super) fn comparison_mouse(
    comparison: &mut crate::comparison::View,
    assets: &crate::comparison::Assets,
    point: Option<[i32; 2]>,
    right_held: bool,
    down: bool,
    chat_only: bool,
) -> (Option<usize>, Option<usize>) {
    if right_held {
        comparison.cancel_press();
        (None, None)
    } else {
        comparison.pointer(assets, point);
        let activated = if chat_only {
            None
        } else {
            comparison.mouse(down)
        };
        (activated, comparison.chat_mouse(assets, point, down))
    }
}

#[cfg(test)]
#[path = "panel_admission_tests.rs"]
mod tests;

impl Inspection {
    pub(super) fn market_share_mouse(
        &mut self,
        assets: &crate::market_share_panel::Assets,
        down: bool,
    ) -> bool {
        if self.toolbar_right_held {
            self.market_share_panel.cancel_press();
            false
        } else {
            self.market_share_panel.pointer(
                assets,
                self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                down,
            )
        }
    }
}

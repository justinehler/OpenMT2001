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
            if let Err(error) = self.refresh_citizen_report() {
                self.save_dialog.fail(error);
            }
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
            // 0x43c8e0 sends leave during the override; 0x443360 retains
            // release-mode arming across leave and subsequent re-entry.
            self.market_share_panel.leave_pointer();
            if let Some(comparison) = &mut self.comparison {
                comparison.leave_pointer();
            }
            if pressed {
                self.auction_panel.suspend_press();
            }
            self.tutorial_go_to_block_pressed = false;
        }
    }

    pub(super) fn business_panel_mouse(
        &mut self,
        assets: &crate::business_view::Assets,
        button: MouseButton,
        pressed: bool,
    ) {
        if self.toolbar_right_held {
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
        panel.suspend_press();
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
    status: Option<&crate::live_host::Status>,
) -> (Option<usize>, Option<usize>) {
    if right_held {
        comparison.leave_pointer();
        (None, None)
    } else {
        let enabled = status.and_then(|s| {
            (s.tutorial_session || s.tutorial_controls.all_disabled)
                .then_some(s.tutorial_enabled_controls.as_slice())
        });
        comparison.set_networked(status.is_some_and(|s| s.network_enabled));
        comparison.pointer_enabled(assets, point, enabled);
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
            self.market_share_panel.leave_pointer();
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

impl Inspection {
    /// 0x43c8e0 gives the open vote panel the pointer only inside its frame
    /// (it never sets always-hit, nothing pauses): a pointer elsewhere, any
    /// key and a held right button all pass to the city and the other panels.
    pub(in crate::intro) fn market_share_captures_pointer(&self) -> bool {
        self.live_status
            .as_ref()
            .is_some_and(|s| s.market_share.is_some())
            && self.market_share_panel.captures_pointer()
    }
}

impl Inspection {
    pub(super) fn tutorial_control_allowed(&self, id: u32) -> bool {
        self.live_status.as_ref().is_none_or(|s| {
            !(s.tutorial_session || s.tutorial_controls.all_disabled)
                || s.tutorial_enabled_controls.contains(&id)
        })
    }
    /// Draw and live pointer admission use the same child IDs.
    pub(in crate::intro) fn comparison_feedback(&mut self, assets: &crate::comparison::Assets) {
        let city_view = self.city_view();
        let enabled = self.live_status.as_ref().and_then(|s| {
            (s.tutorial_session || s.tutorial_controls.all_disabled)
                .then_some(s.tutorial_enabled_controls.as_slice())
        });
        let active = self.statistics_visible() && self.interface_input_enabled();
        let networked = self.live_status.as_ref().is_some_and(|s| s.network_enabled);
        if let Some(comparison) = &mut self.comparison {
            comparison.set_city_view(city_view);
            comparison.set_networked(networked);
            if self.toolbar_right_held || !active {
                comparison.leave_pointer();
            } else {
                comparison.pointer_enabled(
                    assets,
                    self.pointer.filter(|_| self.adjustment.is_none()),
                    enabled,
                );
            }
        }
    }
    pub(in crate::intro) fn navigation_feedback(&self) -> usize {
        if self.tutorial_control_allowed(73) && !self.toolbar_right_held && self.over_navigation() {
            if self.navigation_pressed { 2 } else { 1 }
        } else {
            0
        }
    }
}

impl Inspection {
    pub(super) fn comparison_tutorial_hit(&self, assets: &crate::comparison::Assets) -> bool {
        self.statistics_visible()
            && !self.toolbar_right_held
            && self.comparison.as_ref().is_some_and(|comparison| {
                comparison.pressed()
                    || comparison.enabled_cursor_hover(
                        assets,
                        self.pointer,
                        self.live_status
                            .as_ref()
                            .map(|s| s.tutorial_enabled_controls.as_slice()),
                    )
            })
    }
}

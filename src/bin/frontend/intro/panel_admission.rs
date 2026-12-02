//! Mouse admission shared by the live Intro dispatcher and CPU regressions.
use super::*;
use crate::locator::toolbar_collapse::{Action, Policy};
use winit::event::MouseButton;

impl Inspection {
    pub(super) fn ordinary_toolbar_mouse(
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
        Some((policy, consumed, action))
    }
}

#[cfg(test)]
#[path = "panel_admission_tests.rs"]
mod tests;

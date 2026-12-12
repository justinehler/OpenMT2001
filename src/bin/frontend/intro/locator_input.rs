//! Strategic window input shared by the live pointer and button dispatchers.
use crate::locator::{Assets, Locator};
use openmt2001::render_scene::Scene;

pub(crate) struct Route<'a> {
    pub locator: &'a mut Locator,
    pub assets: &'a Assets,
    pub point: Option<[i32; 2]>,
    pub enabled: bool,
    pub right_held: bool,
}

impl Route<'_> {
    pub fn pointer(&mut self) {
        let point = (self.enabled && !self.right_held)
            .then_some(self.point)
            .flatten();
        self.locator.pointer(self.assets, point);
    }

    pub fn wheel(&mut self, delta: i32) {
        if self.enabled && !self.right_held {
            self.locator.scroll_at(self.assets, self.point, delta);
        }
    }

    /// Rows repick during phase5, so recheck current script admission on each
    /// pass. Selection event28 is independent of the tab tutorial callbacks.
    pub fn held(&mut self, enabled_controls: Option<&[u32]>) {
        let allowed = self
            .locator
            .tutorial_control_at(self.assets, self.point)
            .is_none_or(|id| enabled_controls.is_none_or(|ids| ids.contains(&id)));
        if self.enabled && !self.right_held && allowed {
            self.locator.service_held(self.assets, self.point);
        }
    }

    /// Poll entry retires the strategic selection before the next draw samples it.
    // Used by openmt-game (`intro/input.rs`); also compiled into openmt-frontend via `locator`.
    #[allow(dead_code)]
    pub fn button_with_selection(
        &mut self,
        scene: &Scene,
        pressed: bool,
        selected: &mut Option<crate::selection::Hit>,
    ) -> Option<Option<usize>> {
        let clear = self.locator.poll_entry_clears_selection();
        let result = self.button(scene, pressed);
        if result.is_some() && clear && self.locator.poll_active() {
            *selected = None;
        }
        result
    }

    /// An admitted release may select a building; the outer Option means consumed.
    pub fn button(&mut self, scene: &Scene, pressed: bool) -> Option<Option<usize>> {
        if !self.enabled
            || self.right_held
            || !(self.locator.pressed()
                || self
                    .point
                    .is_some_and(|p| self.assets.contains(self.locator, p)))
        {
            return None;
        }
        Some(self.locator.mouse(self.assets, scene, self.point, pressed))
    }
}

#[cfg(test)]
#[path = "locator_input_tests.rs"]
mod tests;

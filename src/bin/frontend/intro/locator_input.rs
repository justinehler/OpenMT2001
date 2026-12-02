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

//! Once-only process graph ownership, separate from same-session refresh.
//! Intro keeps this alongside parked rawOwner. It is moved, never regenerated.
use super::{super::Inspection, focus::Focus, navigation, ui_graph::UiGraphState};
pub struct Parked {
    graph: UiGraphState,
    navigation: navigation::State,
    focus: Focus,
    click_latched: bool,
    locator: Option<crate::locator::Locator>,
}
impl Parked {
    pub fn take_from(view: &mut Inspection) -> Result<Self, String> {
        if view.ui_graph.is_none() || view.camera_navigation.is_none() {
            return Err("cannot park incomplete actual process UI".into());
        }
        Ok(Self {
            graph: view.ui_graph.take().unwrap(),
            navigation: view.camera_navigation.take().unwrap(),
            //Default below is only a moved-from temporary Inspection cell.
            //It never initializes the retained process Focus or its targets.
            focus: std::mem::take(&mut view.camera_focus),
            click_latched: view.navigation_click_latched,
            locator: view.locator.take(),
        })
    }
    pub fn put_into(slot: &mut Option<Self>, view: &mut Inspection) -> Result<(), String> {
        if view.ui_graph.is_some() || view.camera_navigation.is_some() {
            return Err("cannot replace actual process UI on warm attach".into());
        }
        //Do not consume/drop the parked owner on a rejected destination.
        let parked = slot.take().ok_or("actual process UI was not parked")?;
        view.ui_graph = Some(parked.graph);
        view.camera_navigation = Some(parked.navigation);
        view.camera_focus = parked.focus;
        view.navigation_click_latched = parked.click_latched;
        //Move the SAME C tree, rows, selected indices, cache and typed controls.
        //The destination's legacy Scene projection is a disposable view shell.
        view.locator = parked.locator;
        Ok(())
    }
}

// Moved into the library with the save decoder (#99).
#[cfg(test)]
pub use openmt2001::save::restore_timing400;

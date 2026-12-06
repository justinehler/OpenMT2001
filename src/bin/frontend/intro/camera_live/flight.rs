//! Hotkey admission and the independent held flight callback.
use super::super::Inspection;

pub(in super::super) fn modal(view: &Inspection) -> bool {
    view.options_visible()
        || view.save_visible()
        || view.settings_visible()
        || view.prompts.blocks_controls()
        || view.prompt_reply.is_some()
        || view.auction_visible()
        || view.stats_requested
        || view.result.is_some()
        || view.result_pending.is_some()
        || view.adjustment.is_some()
        || view.planning.is_some()
        || view.planning_pending.is_some()
        || view
            .live_status
            .as_ref()
            .is_some_and(|s| s.stats.is_some() || s.result_request.is_some())
}
/// Whether one of the full screens that put the original's UI mode (0x4b52f0)
/// on 4 is up: the pause menu, Save Game with its name box, Settings, the
/// statistics page and the result pages. The central resident branch
/// (0x4ba79b) needs mode 0, so a letter typed into a name box there never
/// reaches the G hotkey. The panel overlays in `modal` (planner, adjustment,
/// prompts) leave the mode alone and stay out of this test.
pub(in super::super) fn screen_mode4(view: &Inspection) -> bool {
    view.options_visible()
        || view.save_visible()
        || view.settings_visible()
        || view.stats_requested
        || view.result.is_some()
        || view.result_pending.is_some()
        || view
            .live_status
            .as_ref()
            .is_some_and(|s| s.stats.is_some() || s.result_request.is_some())
}
/// The view-side part of the 0x4ba79b resident gate: a live Session and camera
/// owner, City View (not Strategic View) and UI mode 0.
pub(in super::super) fn resident_cycle_view_gate(view: &Inspection) -> bool {
    view._fresh_session.is_some()
        && view.camera_producer.is_some()
        && !view.strategic
        && !screen_mode4(view)
        && view
            .camera_navigation
            .as_ref()
            .is_none_or(|n| n.mode() == 0)
}
/// 0x4dfd20 reads physical controls independently of chat, UI trees and the
/// script-owned orbit gate. Ctrl is tested inside the raw flight callback.
/// Retain the view argument at this host boundary to make that independence
/// explicit alongside the separate entry-hotkey modal predicate above.
pub(in super::super) fn input(
    _view: &Inspection,
    physical: &super::PhysicalInput,
) -> Result<openmt2001::camera::primary::FlightInput, String> {
    physical.flight(true)
}

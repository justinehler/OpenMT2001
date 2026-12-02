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
        || view.live_status.as_ref().is_some_and(|s| {
            s.stats.is_some() || s.result_request.is_some() || s.market_share.is_some()
        })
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

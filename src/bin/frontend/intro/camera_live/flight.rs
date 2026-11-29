//! Frontend admission shared by the flight hotkey and held flight controls.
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
pub(in super::super) fn blocked(view: &Inspection) -> bool {
    modal(view)
        || view.chat_panel.open
        || view.live_status.as_ref().is_some_and(|s| {
            s.tutorial_controls.all_disabled || s.tutorial_controls.camera_disabled
        })
        || view.ui_graph.as_ref().is_some_and(|graph| {
            [
                super::navigation::Group::Primary,
                super::navigation::Group::Secondary,
                super::navigation::Group::Tertiary,
            ]
            .into_iter()
            .any(|group| graph.group(group).key_target.is_some())
        })
}

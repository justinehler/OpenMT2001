//! `Intro::poll_adjustment`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Intro {
    pub(super) fn poll_adjustment(&mut self) -> Result<(), String> {
        let counter = self
            .assets
            .process_runtime
            .count822d38()
            .map_err(|e| e.to_string())?;
        let mut close = false;
        let interface_input = self
            .inspection
            .as_ref()
            .is_none_or(|view| view.interface_input_enabled());
        let input_blocked = self.inspection.as_ref().is_some_and(|view| {
            view.options_visible()
                || view.settings_visible()
                || view.save_visible()
                || view.prompts.blocks_controls()
                || view.stats_requested
        });
        if let Some(view) = &mut self.inspection
            && let Some(state) = &mut view.adjustment
        {
            use std::sync::atomic::Ordering;
            let admitted = if let Some(graph) = &view.ui_graph {
                let id = if state.apartment.is_some() {
                    camera_live::ui_graph::PanelId::H
                } else {
                    camera_live::ui_graph::PanelId::B
                };
                let panel = graph.panel(id)?;
                openmt2001::business_report::activity::admitted(
                    graph.group(panel.group).enabled,
                    panel.draw_enabled,
                    panel.block34c,
                    panel.requested,
                )
            } else {
                true
            }; // the existing visible report is the owner

            state.ui_tick = counter;
            if interface_input && admitted && !input_blocked {
                if let Some(menu) = &self.menu {
                    state.pointer(menu.adjustment_assets(), view.pointer);
                }
                state.service_held();
            } else if interface_input {
                state.cancel_press();
            }
            if state.activity.is_none()
                && let (Some(target), Some(sender)) = (state.activity_target, &view._fresh_session)
            {
                let (subscription, stream) = openmt2001::business_report::activity::subscribe(
                    target.building,
                    u32::from(state.apartment.is_some()),
                );
                stream.admitted.store(admitted, Ordering::Relaxed);
                sender
                    .stall_send(
                        FreshRequest::ReportActivity(subscription),
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                state.activity = Some(stream);
            }
            if let Some(stream) = &state.activity {
                stream.admitted.store(admitted, Ordering::Relaxed);
            }
            if state.poll_activity()? {
                // 43bed0/418f70/40c500 restores the existing main presentation.
                // No OK click, sound35, or tutorial53 is synthesized.
                view.adjustment = None;
                return Ok(());
            }
            if let Some(receiver) = &state.edit_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        state.edit_pending = None;
                        close = state.receive_edit(result);
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        state.edit_pending = None;
                        state.receive_edit(Err("Business session disconnected".into()));
                    }
                }
            }
            if !close
                && state.edit_pending.is_none()
                && let Some(action) = state.take_edit_request()
                && let (Some(target), Some(sender)) = (state.edit_target, &view._fresh_session)
            {
                let (reply, answer) = mpsc::channel();
                match sender.stall_send(
                    FreshRequest::EditBusiness {
                        target,
                        action,
                        reply,
                    },
                    openmt2001::stall_site!("channel send"),
                ) {
                    Ok(()) => {
                        state.edit_pending = Some(answer);
                        state.edit_inflight = Some(action);
                    }
                    Err(error) => {
                        state.receive_edit(Err(error.to_string()));
                    }
                }
            }
            let producer = view
                .adjustment
                .as_mut()
                .and_then(|s| s.take_tutorial_producer());
            if let Some((control, event)) = producer {
                view.send_tutorial_producer(control, event);
            }
            let control = view
                .adjustment
                .as_mut()
                .and_then(|s| s.take_tutorial_control());
            if let Some(id) = control
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|s| s.tutorial_enabled_controls.contains(&id))
            {
                view.send_tutorial_control(id);
            }
            if close {
                view.adjustment = None;
            }
        }
        Ok(())
    }
}

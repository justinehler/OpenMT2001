//! `Intro::poll_planning`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Intro {
    pub(super) fn poll_planning(&mut self) -> Result<(), String> {
        let mut build_request = None;
        if let Some(view) = &mut self.inspection {
            if let Some(receiver) = &view.planning_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        view.planning_pending = None;
                        match result {
                            Ok(context) => {
                                if context.entry() == crate::build_panel::Entry::Exit {
                                    view.planning = None;
                                } else if matches!(
                                    context.entry(),
                                    crate::build_panel::Entry::Message {
                                        show_rights_action: true,
                                        ..
                                    }
                                ) {
                                    view.utility_report
                                        .open_property_rights(context.category, 0);
                                    view.details_visible = true;
                                    view.title_state = None;
                                } else if let Some(menu) = &self.menu {
                                    let mut planning = menu.planning_assets().open(context)?;
                                    planning.set_tutorial_build_type(
                                        view.live_status
                                            .as_ref()
                                            .map_or(-1, |status| status.tutorial_build_type),
                                    );
                                    planning.set_tutorial_build_use(
                                        view.live_status
                                            .as_ref()
                                            .map_or(999, |status| status.tutorial_build_use),
                                    );
                                    if let Some(sender) = view._fresh_session.clone() {
                                        planning.release_preview = Some(Box::new(move || {
                                            let _ = sender.stall_send(
                                                FreshRequest::ClearBuildPreview,
                                                openmt2001::stall_site!("channel send"),
                                            );
                                        }));
                                    }
                                    if let Some(sender) = &view._fresh_session {
                                        sender
                                            .stall_send(
                                                FreshRequest::WatchPlanning(
                                                    std::sync::Arc::downgrade(&planning.activity),
                                                ),
                                                openmt2001::stall_site!("channel send"),
                                            )
                                            .map_err(|_| "Planner activity session disconnected")?;
                                    }
                                    view.planning = Some(planning);
                                }
                            }
                            Err(error) => eprintln!("Planning unavailable: {error}"),
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        view.planning_pending = None;
                    }
                }
            }
            // 0x4baa10 samples Primary's nonzero enabled byte. 0x43c090
            // requires +348, !+34c and +345; moving and +1d do not gate 11.
            let admitted = view.planning.is_some()
                && if let Some(graph) = &view.ui_graph {
                    let panel = graph.panel(camera_live::ui_graph::PanelId::G)?;
                    graph.group(panel.group).enabled != 0
                        && panel.draw_enabled != 0
                        && panel.block34c == 0
                        && panel.requested != 0
                } else {
                    view.city_layers().hud_visible()
                };
            let interface_input = view.interface_input_enabled();
            let list_input = admitted
                && interface_input
                && view.city_click.held
                && !view.options_visible()
                && !view.settings_visible()
                && !view.save_visible()
                && !view.stats_requested
                && !view.toolbar_right_held
                && view
                    .ui_graph
                    .as_ref()
                    .is_none_or(|graph| graph.input(camera_live::ui_graph::PanelId::G));
            let prompt_occupied = view.prompts.request().is_some()
                && (view.prompts.input_captured()
                    || self.menu.as_ref().is_some_and(|menu| {
                        view.pointer.is_some_and(|point| {
                            menu.prompt_assets().input_occupied(
                                point.map(|v| v as f32 * 0.5),
                                view.live_status.as_ref().map_or([0.; 2], |status| {
                                    status.tutorial_interaction.prompt_offset()
                                }),
                            )
                        })
                    }));
            let mut tutorial_control = None;
            let current_logic_tick = view.logic_tick();
            if let Some(planning) = &mut view.planning {
                planning.activity(admitted)?;
                let occupied = view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.event_list_visible)
                    && self.menu.as_ref().is_some_and(|menu| {
                        view.pointer.is_some_and(|point| {
                            menu.event_list_assets()
                                .contains(point.map(|v| v as f32 * 0.5))
                        })
                    });
                planning.pointer(view.pointer.filter(|_| !occupied));
                let tutorial_allowed = planning.tutorial_input_control_at().is_some_and(|id| {
                    view.live_status
                        .as_ref()
                        .is_some_and(|status| status.tutorial_enabled_controls.contains(&id))
                });
                if list_input
                    && !occupied
                    && !prompt_occupied
                    && (!view.prompts.blocks_controls() || tutorial_allowed)
                {
                    planning.service_held();
                    planning.held_update();
                } else if interface_input && !view.toolbar_right_held {
                    planning.cancel_press();
                }
                tutorial_control = planning.take_tutorial_control();
                let block = self
                    .assets
                    .selection
                    .blocks
                    .iter()
                    .find(|b| b.id == planning.context.category)
                    .ok_or("Planning block missing")?;
                planning.project_grid(
                    view.camera,
                    block.center,
                    view.scene.world_size,
                    self.frame_layout,
                    self.frame_target.physical_size(),
                )?;
                if let Some(receiver) = &planning.placement_pending {
                    match receiver.try_recv() {
                        Ok(Ok(Some(choices))) => planning.apply_placement_choices(choices),
                        Ok(Ok(None)) => planning.close = true,
                        Ok(Err(error)) => {
                            planning.placement_pending = None;
                            planning.fail(error);
                            planning.dirty = true;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => {
                            planning.placement_pending = None;
                            planning.fail("Build placement session disconnected".into());
                            planning.dirty = true;
                        }
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                }
                if let Some(receiver) = &planning.pending {
                    match receiver.try_recv() {
                        Ok(result) => {
                            planning.pending = None;
                            match result {
                                Ok(None) => planning.close = true,
                                Ok(Some(quote)) if quote.submitted => {
                                    // The native pending-world entry begins at scale zero
                                    // once the scheduled build command executes on a logic tick.
                                    // Keep fast-snapshot polling armed across any pre-tick
                                    // refresh until admission publishes a structural change.
                                    view.construction_active = true;
                                    view.build_submitted_tick = Some(current_logic_tick);
                                    view.last_status_query =
                                        Instant::now() - std::time::Duration::from_secs(1);
                                    planning.restore_property_mode = true;
                                    planning.close = true;
                                }
                                Ok(Some(quote)) => {
                                    if planning.quote_matches_request() {
                                        // A locked block is explained on the Build page
                                        // before the planner opens (1201/1202/1406,
                                        // 0x404eb0), and the original planner has no
                                        // caption for an occupied lot, a missing model
                                        // or an unaffordable build (Accept queues the
                                        // insufficient-cash modal on the worker).
                                        if quote.preview.is_none() {
                                            eprintln!("Build planner: no building model matches");
                                        }
                                        planning.reset_preview();
                                        planning.quote = Some(quote);
                                    } else {
                                        planning.needs_quote = true;
                                    }
                                }
                                Err(error) => planning.fail(error),
                            }
                            planning.dirty = true;
                        }
                        Err(mpsc::TryRecvError::Empty) => {}
                        Err(mpsc::TryRecvError::Disconnected) => {
                            planning.pending = None;
                            planning.fail("Session disconnected".into());
                            planning.dirty = true;
                        }
                    }
                }
                match planning.take_build_request() {
                    Ok(request) => build_request = request,
                    Err(error) => {
                        planning.fail(error);
                        planning.dirty = true;
                    }
                }
                if planning.close {
                    if planning.restore_property_mode {
                        // Matched 0x424600 -> 0x404b50; toolbar ingress
                        // 0x404630 is DRAFT, so do not infer entry behavior.
                        view.utility_report.restore_property_information();
                        view.title_state = None;
                    }
                    view.planning = None;
                }
            }
            if let Some(id) = tutorial_control {
                view.send_tutorial_control(id);
            }
        }
        if let Some((form, submit)) = build_request {
            let result = self.request_build_form(form, submit);
            if let Some(planning) = self
                .inspection
                .as_mut()
                .and_then(|view| view.planning.as_mut())
            {
                match result {
                    Ok(receiver) => planning.pending = Some(receiver),
                    Err(error) => planning.fail(error),
                }
                planning.dirty = true;
            }
        }
        Ok(())
    }
}

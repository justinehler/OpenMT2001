//! `Intro::draw_inspection`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Intro {
    pub(in crate::intro) fn draw_inspection(
        &mut self,
        presenter: &Presenter,
    ) -> Result<bool, String> {
        if let Some(view) = &mut self.inspection {
            let interface_input = view.interface_input_enabled();
            let size = presenter.window.inner_size();
            if let Some(menu) = &mut self.menu
                && menu.update_city_header(crate::ui::display_bank_size(
                    [size.width, size.height],
                    self.frame_layout,
                ))
            {
                view.utility_report.dirty = true;
                if let Some(locator) = &mut view.locator {
                    locator.dirty = true;
                }
            }
            if view.tutorial_start.holds_loading(
                view.tutorial_camera_seen,
                !view.camera_turns.is_empty(),
                view.save_dialog.message.is_some()
                    || view
                        .live_status
                        .as_ref()
                        .is_some_and(|status| status.failure.is_some()),
            ) {
                // Retain the last loading frame while the worker runs BlockCam
                // and the existing selection transaction commits on the UI.
                return Ok(true);
            }
            if view.ui_graph.is_some() {
                if let Some(prepared) =
                    camera_live::upper_f::body(view, &self.assets, &self.renderer)?
                {
                    view.navigator = prepared;
                }
            } else {
                let (arrow_eye, arrow_yaw) = view.navigator_arrow_pose()?;
                let logic_tick = view.logic_tick();
                let pulse_tick = view.pulse_tick(Instant::now());
                self.assets.navigator.update_ownership_arrow(
                    &self.renderer,
                    &mut view.navigator,
                    arrow_eye,
                    arrow_yaw,
                    (logic_tick, pulse_tick),
                    &view.navigator_owners,
                )?;
            }
            if view.ui_graph.is_none() {
                let navigator_point = view.pointer.filter(|_| view.over_navigator());
                let admission = crate::navigator::CaptionAdmission::from_status(
                    view.live_status.as_ref(),
                    view.planning.is_some(),
                );
                let navigator_tooltip = view
                    .navigator_hover
                    .update(
                        self.assets.navigator.bounds,
                        &self.assets.selection.blocks,
                        navigator_point,
                        admission,
                    )
                    .filter(|_| view.city_layers().hud_visible() && !view.strategic)
                    .map(|(category, point)| {
                        (self.assets.selection.blocks[category].text_id, point)
                    });
                let icon = if navigator_tooltip.is_none()
                    && view.strategic
                    && !view.toolbar_right_held
                    && !view.options_visible()
                    && view.prompts.request().is_none()
                    && view.adjustment.is_none()
                    && view.planning.is_none()
                {
                    view.pointer.and_then(|point| {
                        view.locator.as_ref().and_then(|locator| {
                            self.menu.as_ref().and_then(|menu| {
                                locator.icon_tooltip_at(menu.locator_assets(), point)
                            })
                        })
                    })
                } else {
                    None
                };
                let side_icon = self
                    .menu
                    .as_ref()
                    .and_then(|menu| view.toolbar_tooltip(menu, &self.assets.selection.blocks))
                    .map(|a| a.tooltip());
                let time_icon = view.time_tooltip(&self.assets.time_panel);
                let hud_icon = view
                    .hud_tooltip(&self.assets.time_panel, self.menu.as_ref())
                    .map(|(_, id)| id);
                let panel_target = self
                    .menu
                    .as_ref()
                    .and_then(|menu| view.panel_tooltip(menu, &self.assets.selection.blocks));
                let target = panel_target
                    .map(|(key, id)| {
                        use camera_live::focus::ChildKey;
                        let identity = match key {
                            ChildKey::MainToggle => 0x10000,
                            ChildKey::ComparisonToggle => 0x10001,
                            ChildKey::MainTab(index) => 0x10002 + index as u32,
                            ChildKey::BusinessControl(index) => 0x10100 + index as u32,
                            _ => id,
                        };
                        (identity, id)
                    })
                    .or_else(|| hud_icon.or(side_icon).or(icon).map(|id| (id, id)));
                let visible_icon = if target.is_some_and(|(_, id)| Some(id) == hud_icon)
                    && let Some(tick) = view.time_panel.interface_ticks()
                {
                    view.icon_tooltip_dwell.advance_widget_at(target, tick)
                } else {
                    view.icon_tooltip_dwell.advance_widget(target)
                };
                let tooltip_state = time_icon
                    .filter(|(button, _)| {
                        *button == crate::time_panel::Button::ScenarioReminder
                            && view.time_panel.tooltip_ready()
                    })
                    .map(|(_, id)| id)
                    .zip(view.pointer.map(crate::tooltip::pointer_anchor))
                    .or_else(|| {
                        crate::tooltip::ordinary_hover_caption(
                            navigator_tooltip,
                            target.is_some(),
                            visible_icon.zip(view.pointer.map(crate::tooltip::pointer_anchor)),
                        )
                    });
                if tooltip_state != view.tooltip_state {
                    view.tooltip = tooltip_state
                        .map(|(text_id, point)| {
                            self.assets.tooltip.prepare(&self.renderer, text_id, point)
                        })
                        .transpose()?;
                    view.tooltip_state = tooltip_state;
                }
            }
            view.refresh_locator_blocked(self.menu.as_ref());
            let locator_options_visible = view.options_visible();
            let picking = view.pick_policy();
            let mode = picking.hover_mode();
            let picking_disabled = mode == openmt2001::picking::HoverMode::Disabled;
            let person_pool = mode.person_pool(view.strategic, self.camera_physical.left_shift());
            let scheduled_controller = view.navigator_input.is_some();
            let hovered = if scheduled_controller {
                // The registered controller row owns the live pick (0x4c2ba0).
                view.hovered
            } else {
                // An optional presentation query: a failure drops this pick (as a
                // miss), says so once, and never stops the city.
                view.pick_inspection_hover(
                    &self.assets.selection,
                    self.camera_physical.left_shift(),
                )
                .unwrap_or_else(|error| {
                    crate::live_host::controller::report_presentation_failure(&error);
                    None
                })
            };
            let _world_occupied =
                view.world_caption_panel_occupied(&self.assets.time_panel, self.menu.as_ref());
            let world_visible = view.strategic_world_visible();
            let world_pointer = view.strategic_world_pointer(
                &self.assets.selection.blocks,
                self.menu.as_ref(),
                view.controller_ui_lock(&self.assets.time_panel, self.menu.as_ref()),
                hovered,
            );
            if let (Some(locator), Some(menu)) = (&mut view.locator, &self.menu) {
                if let Some(session) = &view._fresh_session
                    && let Some(activity) = locator.activity_frame(
                        world_visible && view.ui_graph.is_none(),
                        &view.scene.inspection_buildings,
                    )?
                {
                    session
                        .send(FreshRequest::WatchStrategic(activity))
                        .map_err(|_| "C activity session disconnected")?;
                }
                // 4b7770 samples822d40 published by the session interface
                // replies. Reapply it after scene refreshes replace this view.
                locator.observe_flash_tick(view.environment_tick);
                locator.refresh_scene(&view.scene);
                locator.sync_poll_selection(view.selected.and_then(|hit| {
                    self.assets
                        .selection
                        .blocks
                        .get(hit.category)
                        .map(|block| block.id)
                }));
                if let Some(pointer) = world_pointer {
                    locator.world_frame(world_visible, pointer)?;
                }
                let input = interface_input
                    && view.strategic
                    && view.adjustment.is_none()
                    && !locator_options_visible
                    && view.planning.is_none()
                    && !view.mouse_buttons[1]
                    && view
                        .ui_graph
                        .as_ref()
                        .is_none_or(|graph| graph.input(camera_live::ui_graph::PanelId::C));
                let point = input.then_some(view.pointer).flatten();
                locator_input::Route {
                    locator,
                    assets: menu.locator_assets(),
                    point,
                    enabled: input,
                    right_held: view.mouse_buttons[1],
                }
                .pointer();
                let tutorial_allowed = locator
                    .tutorial_control_at(menu.locator_assets(), point)
                    .is_some_and(|id| {
                        view.live_status
                            .as_ref()
                            .is_some_and(|status| status.tutorial_enabled_controls.contains(&id))
                    });
                // Camera suppression clears mouse_buttons on every tick.
                // UI controls retain the physical press until its release.
                if input
                    && view.city_click.held
                    && (!view.prompts.blocks_controls() || tutorial_allowed)
                {
                    let enabled_controls = view.live_status.as_ref().and_then(|status| {
                        (status.tutorial_session || status.tutorial_controls.all_disabled)
                            .then_some(status.tutorial_enabled_controls.as_slice())
                    });
                    locator_input::Route {
                        locator,
                        assets: menu.locator_assets(),
                        point,
                        enabled: input,
                        right_held: view.mouse_buttons[1],
                    }
                    .held(enabled_controls);
                } else if interface_input && locator.pressed() {
                    locator.cancel_press();
                }
            }
            view.service_locator_property_selection(&self.assets.selection)?;
            let tutorial_control = view
                .locator
                .as_mut()
                .and_then(|l| l.take_tutorial_control());
            if let Some(id) = tutorial_control
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.tutorial_enabled_controls.contains(&id))
            {
                view.send_tutorial_control(id);
            }
            if let Some(locator) = &mut view.locator {
                locator.observe_animation_ticks(
                    view.time_panel.animation_tick().unwrap_or(0),
                    self.assets
                        .process_runtime
                        .count822d38()
                        .map_err(|error| error.to_string())?,
                );
            }
            if view.strategic
                && (view.ui_graph.is_some() || world_visible)
                && let (Some(locator), Some(menu)) = (&mut view.locator, &self.menu)
                && (view.ui_graph.is_some() || locator.dirty || locator.prepared.is_none())
            {
                locator.prepared = Some(if let Some(graph) = &mut view.ui_graph {
                    menu.locator_assets().prepare_graph(
                        &self.renderer,
                        locator,
                        &view.scene,
                        graph.body(camera_live::ui_graph::PanelId::C),
                        graph.body(camera_live::ui_graph::PanelId::D),
                        Some(&graph.world.colors),
                        graph.world.mode,
                        &mut graph.world.messages,
                    )?
                } else {
                    menu.locator_assets()
                        .prepare(&self.renderer, locator, &view.scene)?
                });
                locator.dirty = false;
            }
            // 4b2b60's renderer mode 3 disables CPU lighting for City View.
            let comparison_lit = view
                .ui_graph
                .as_ref()
                .map_or(!view.strategic, |graph| graph.world.mode != 3);
            if view.statistics_visible()
                && let Some(menu) = &self.menu
            {
                view.comparison_feedback(menu.comparison_assets());
            }
            if view.statistics_visible()
                && let (Some(comparison), Some(menu)) = (&mut view.comparison, &self.menu)
            {
                comparison.set_environment(
                    menu.comparison_assets(),
                    view.environment_time,
                    comparison_lit,
                )?;
                comparison.prepare(
                    menu.comparison_assets(),
                    &self.renderer,
                    view.locator
                        .as_ref()
                        .map(|l| l.financial_records())
                        .unwrap_or(&view.scene.saved_players),
                )?;
            }
            if let Some(menu) = &self.menu {
                view.sync_property_report_selection(&self.assets.selection.blocks);
                view.utility_report.apply_property_status(
                    view.live_status
                        .as_ref()
                        .map_or(&[], |status| status.auction_locked_categories.as_slice()),
                );
                let side_policy = view.toolbar_policy(menu, &self.assets.selection.blocks, true);
                if interface_input {
                    view.toolbar_input.update(
                        side_policy,
                        view.toolbar_bounds,
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    );
                }
                if interface_input && view.toolbar_input.take_click_cue() {
                    view.gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick)?;
                }
                let visible_policy =
                    view.toolbar_policy(menu, &self.assets.selection.blocks, false);
                view.toolbar_regions = std::array::from_fn(|i| {
                    visible_policy
                        .filter(|q| q.visible(crate::locator::toolbar_collapse::Action::ALL[i]))
                        .map(|_| view.toolbar_bounds[i])
                });
                let point = if !view.strategic
                    && view.main_panel_visible()
                    && view.main_body_active()
                    && view.adjustment.is_none()
                    && view
                        .utility_category(&self.assets.selection.blocks)
                        .is_some()
                {
                    view.pointer
                } else {
                    None
                };
                menu.locator_assets()
                    .utility_pointer(&mut view.utility_report, point);
                if interface_input
                    && !view.strategic
                    && view.main_panel_visible()
                    && view.main_body_active()
                    && view.adjustment.is_none()
                    && !view.options_visible()
                    && view.prompts.request().is_none()
                    && let (Some(category), Some(report)) = (
                        view.utility_category(&self.assets.selection.blocks),
                        &view.block_information,
                    )
                {
                    menu.locator_assets().property_scroll_pointer(
                        &mut view.utility_report,
                        point,
                        report,
                        category,
                    );
                    let before = view.utility_report.scroll;
                    view.utility_report
                        .report_scroll
                        .service(&mut view.utility_report.scroll);
                    view.utility_report.dirty |= before != view.utility_report.scroll;
                } else if interface_input {
                    view.utility_report.dirty |= view.utility_report.report_scroll.hover.is_some()
                        || view.utility_report.report_scroll.pressed.is_some();
                    view.utility_report.report_scroll.cancel();
                }
                if let Some(pending) = &view.property_pending {
                    let response = match pending.reply.try_recv() {
                        Ok(result) => Some(result),
                        Err(mpsc::TryRecvError::Empty) => None,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            Some(Err("Session closed before inspecting the property".into()))
                        }
                    };
                    if let Some(result) = response {
                        view.utility_report
                            .apply_property_inspection(pending.category, result);
                        view.property_pending = None;
                    }
                }
                if interface_input
                    && view.utility_report.property_offer_open()
                    && !view.strategic
                    && view.main_panel_visible()
                    && view.main_body_active()
                    && view.adjustment.is_none()
                    && view.planning.is_none()
                    && !view.options_visible()
                    && !view.settings_visible()
                    && !view.save_visible()
                    && !view.prompts.blocks_controls()
                    && !view.stats_requested
                    && !view.chat_panel.open
                    && let Some((report, category)) = view
                        .block_information
                        .as_ref()
                        .zip(view.utility_category(&self.assets.selection.blocks))
                {
                    // Body input clears the camera's mouse button state when
                    // consumed; the amount control retains its own press.
                    // Refresh its hit before servicing drag-off or re-entry.
                    menu.locator_assets().property_pointer(
                        &mut view.utility_report,
                        view.pointer,
                        report,
                        category,
                    );
                    view.utility_report.ui_tick = self
                        .assets
                        .process_runtime
                        .count822d38()
                        .map_err(|error| error.to_string())?;
                    view.utility_report.service_held();
                } else if interface_input {
                    view.utility_report.cancel_amount_press();
                }
                if view.property_pending.is_none()
                    && let Some(request) = view.utility_report.take_property_request()
                {
                    let category = request.category;
                    if let Some(sender) = &view._fresh_session {
                        let (reply, response) = mpsc::channel();
                        if sender
                            .stall_send(
                                FreshRequest::PropertyOffer { request, reply },
                                openmt2001::stall_site!("channel send"),
                            )
                            .is_ok()
                        {
                            view.property_pending = Some(PendingPropertyInspection {
                                category,
                                reply: response,
                            });
                        } else {
                            view.utility_report.apply_property_inspection(
                                category,
                                Err("Property offer failed: session closed".into()),
                            );
                        }
                    } else {
                        view.utility_report.apply_property_inspection(
                            category,
                            Err("Property offers require a running game session".into()),
                        );
                    }
                }
                if let Some(pending) = &view.rights_pending {
                    let response = match pending.reply.try_recv() {
                        Ok(result) => Some(result),
                        Err(mpsc::TryRecvError::Empty) => None,
                        Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                            "Session closed before inspecting building rights".into(),
                        )),
                    };
                    if let Some(result) = response {
                        view.utility_report
                            .apply_rights_inspection(pending.category, result);
                        view.rights_pending = None;
                    }
                }
                if view.rights_pending.is_none()
                    && let Some(request) = view.utility_report.take_rights_request()
                {
                    let category = request.category;
                    if let Some(sender) = &view._fresh_session {
                        let (reply, response) = mpsc::channel();
                        if sender
                            .stall_send(
                                FreshRequest::PropertyRights {
                                    category,
                                    panel_mode: request.panel_mode,
                                    activate: request.activate,
                                    reply,
                                },
                                openmt2001::stall_site!("channel send"),
                            )
                            .is_ok()
                        {
                            view.rights_pending = Some(PendingRightsInspection {
                                category,
                                reply: response,
                            });
                        } else {
                            view.utility_report.apply_rights_inspection(
                                category,
                                Err("Building rights request failed: session closed".into()),
                            );
                        }
                    } else {
                        view.utility_report.apply_rights_inspection(
                            category,
                            Err("Building rights require a running game session".into()),
                        );
                    }
                }
                if let Some(category) = view.utility_report.take_rights_open()
                    && view.planning.is_none()
                    && view.planning_pending.is_none()
                    && let Some(sender) = &view._fresh_session
                {
                    let (reply, response) = mpsc::channel();
                    if sender
                        .stall_send(
                            FreshRequest::Planning { category, reply },
                            openmt2001::stall_site!("channel send"),
                        )
                        .is_ok()
                    {
                        view.planning_pending = Some(response);
                    }
                }
                view.utility_report
                    .observe_report_tick(view.environment_tick);
                if view.utility_report.dirty {
                    view.title_state = None;
                    view.utility_report.dirty = false;
                }
            }
            // 4ba6b2 supplies UI occupancy to 4c2bdc. Native groups retain
            // the actual operand; the existing presentation uses its panel
            // regions until that graph is installed.
            let activity = if view.ui_graph.is_some() {
                self.assets.activity.presentation4c2bdc()
            } else {
                u32::from(
                    view.world_caption_panel_occupied(&self.assets.time_panel, self.menu.as_ref()),
                )
            };
            let caption_pointer =
                view.world_caption_pointer(&self.assets.time_panel, self.menu.as_ref());
            let mut caption_hit = None;
            if !scheduled_controller
                && !picking_disabled
                && !(view.strategic
                    && matches!(mode, openmt2001::picking::HoverMode::Blocks(_))
                    && hovered.is_some())
            {
                view.camera_focus.update_world(
                    activity,
                    view.strategic,
                    || {
                        // 4c2ba0 walks property pool 688740 or the left-Shift
                        // person pool 6899a0, never vehicles or entrances.
                        if let Some(point) = caption_pointer {
                            if view.strategic {
                                caption_hit =
                                    hovered.filter(|hit| hit.building.is_some()).map(Into::into);
                                Ok(caption_hit)
                            } else if person_pool {
                                caption_hit = crate::selection::person_pick(
                                    view.people.as_ref(),
                                    view.camera,
                                    &view.scene,
                                    u32::from(view.settings_menu.graphics.distance),
                                    point,
                                    self.camera_physical.left_shift(),
                                )?;
                                Ok(caption_hit)
                            } else {
                                caption_hit = hovered.map(Into::into);
                                Ok(caption_hit)
                            }
                        } else {
                            Ok(None)
                        }
                    },
                    |caption_hit| {
                        if let Some(crate::tooltip::world::Target::Descriptor { kind: 1 | 2, id }) =
                            caption_hit
                        {
                            view.people.as_ref().map_or(Ok(None), |people| {
                                people.caption(id, &self.assets.ui_text.fonts().language)
                            })
                        } else {
                            crate::tooltip::world::caption(
                                caption_hit,
                                &self.assets.selection.blocks,
                                &view.scene.inspection_buildings,
                                view.locator
                                    .as_ref()
                                    .map(|l| l.financial_records())
                                    .unwrap_or(&view.scene.saved_players),
                                self.assets
                                    .inputs
                                    .game_data
                                    .get(openmt2001::game_data::interface::DESCRIPTOR_CAPTIONS)
                                    .ok(),
                                &self.assets.ui_text.fonts().language,
                            )
                        }
                    },
                )?;
            }
            let colour_target =
                caption_hit
                    .or(hovered.map(Into::into))
                    .map(|target| match target {
                        crate::tooltip::world::Target::City(hit) => {
                            crate::selection::hover_colour::property(hit.category)
                        }
                        crate::tooltip::world::Target::Descriptor { kind, id } => {
                            openmt2001::render_scene::DescriptorId { kind, id }
                        }
                    });
            if let Some(status) = &view.live_status {
                view.hover_colour.clock = status.hover_colour.clone();
            }
            let ui_occupied = if view.ui_graph.is_some() {
                self.assets.activity.presentation4c2bdc() != 0
            } else {
                view.pointer.is_some()
                    && view
                        .world_caption_pointer(&self.assets.time_panel, self.menu.as_ref())
                        .is_none()
            };
            let mode = view
                .camera_navigation
                .as_ref()
                .map_or(if view.strategic { 3 } else { 0 }, |n| n.mode());
            if !scheduled_controller {
                let _ = view.publish_inspection_hover_colour(colour_target, mode, ui_occupied);
            }
            if view.ui_graph.is_none() {
                camera_live::focus::update_player_hint(view, &self.assets, self.menu.as_ref())?;
            }
            // Caption dwell advances independently at the central tail (0x4ba9da).
            if view.ui_graph.is_some() {
                camera_live::focus::present(
                    view,
                    &self.assets,
                    self.menu.as_ref(),
                    &self.renderer,
                )?;
            } else if let Some(tick) = view
                .time_panel
                .interface_ticks()
                .or_else(|| view.live_status.as_ref().map(|s| s.interface_ticks))
            {
                view.camera_focus.advance_world_clock(tick);
            } else {
                // Non-running asset previews have no session/interface clock.
                view.camera_focus.advance();
            }
            let world_state = view
                .camera_focus
                .inline_caption()
                .zip(view.pointer)
                .or_else(|| {
                    view.camera_focus.world_caption().zip(
                        view.world_caption_pointer(&self.assets.time_panel, self.menu.as_ref()),
                    )
                })
                .map(|(text, point)| (text.to_vec(), crate::tooltip::pointer_anchor(point)));
            if world_state != view.world_tooltip_state {
                view.world_tooltip = world_state
                    .as_ref()
                    .map(|(text, point)| {
                        self.assets.tooltip.prepare_glyphs(
                            &self.renderer,
                            self.assets.ui_text.fonts(),
                            text,
                            *point,
                        )
                    })
                    .transpose()?;
                view.world_tooltip_state = world_state;
            }
            // Use the freshest 25 Hz logic tick (world.clock.timing[0] / 00822d40)
            // sampled per frame via LogicTick rather than the 4 Hz Status poll so
            // the pulsing selection corners animate at the authentic 25 Hz rate.
            if let Some(surface) = view.refresh_inspection_markers(
                &self.assets.selection,
                hovered,
                view.resident_hover_target(caption_hit),
                view.pulse_tick(Instant::now()),
            )? {
                let mut draw = surface.draw();
                draw.mode = openmt2001::render::SurfaceMode::StaticLit;
                self.renderer.update_surface(
                    &mut view.markers,
                    0,
                    &draw,
                    view.scene.camera,
                    view.scene.fog,
                )?;
            }
            if view.title_state != Some((view.selected, hovered)) {
                if view.title_state.map(|s| s.0) != Some(view.selected) {
                    view.information = match (
                        information_target(view.selected, &view.scene.inspection_buildings),
                        &self.menu,
                    ) {
                        (InformationTarget::Welcome, Some(menu)) => {
                            Some(menu.locator_assets().welcome_panel(&self.renderer)?)
                        }
                        (InformationTarget::Block(hit), Some(menu)) => {
                            // Original 4c39ed..4c3a09 selects main-panel mode1
                            // for a picked building whose +1c business link is -1.
                            // The building stays picked and retains its camera.
                            let category = hit.category;
                            let block = &self.assets.selection.blocks[category];
                            if let Some(report) = &view.block_information
                                && report.available(block.id)
                            {
                                if view.main_panel_visible()
                                    && matches!(view.utility_report.property_tab, 2 | 3)
                                    && !view.utility_report.property_offer_open()
                                    && !view.utility_report.property_rights_open()
                                    && let Some(sender) = &view._fresh_session
                                {
                                    let previous = if view.utility_report.property_tab == 2 {
                                        view.utility_report.previous_profit
                                    } else {
                                        view.utility_report.previous_efficiency
                                    };
                                    sender
                                        .stall_send(
                                            FreshRequest::PropertyReportCompletion {
                                                category: block.id,
                                                today: !previous,
                                            },
                                            openmt2001::stall_site!("channel send"),
                                        )
                                        .map_err(|_| {
                                            "Property report session closed".to_string()
                                        })?;
                                }
                                Some(
                                    if view
                                        .ordinary_toolbar_category(&self.assets.selection.blocks)
                                        .is_some()
                                    {
                                        menu.locator_assets().ordinary_property_body(
                                            &self.renderer,
                                            report,
                                            block.id,
                                            &view.utility_report,
                                        )?
                                    } else {
                                        menu.locator_assets().property_panel(
                                            &self.renderer,
                                            report,
                                            block.id,
                                            &view.utility_report,
                                        )?
                                    },
                                )
                            } else {
                                // There is no original Block Information
                                // report until the current player snapshot is
                                // available. Defer the panel for that interval.
                                None
                            }
                        }
                        _ => None,
                    };
                }
                view.title_state = Some((view.selected, hovered));
                view.hovered = hovered;
            }
            if let Some(layer) = &mut view.construction
                && let Some(changed) = layer.step(
                    &mut view.scene,
                    &self.assets.inputs.suncols,
                    view.environment_time.map_or(0, |(hour, _)| hour),
                )?
            {
                if layer.take_structural_change() {
                    view.snapshot_needed = true;
                    view.construction_active = true;
                }
                let updates = changed
                    .into_iter()
                    .map(|index| (index, view.scene.draws[index].borrowed()))
                    .collect::<Vec<_>>();
                self.renderer
                    .update_dynamic_vertices_batch(&mut view.prepared, &updates)?;
            }
            if let Some(detail) = view.normal_star_detail() {
                let changed = view.scene.apply_normal_star_detail(detail, view.camera)?;
                let updates = changed
                    .into_iter()
                    .map(|index| (index, view.scene.draws[index].borrowed()))
                    .collect::<Vec<_>>();
                self.renderer
                    .update_dynamic_vertices_batch(&mut view.prepared, &updates)?;
            }
            if let Some(map_assets) = self
                .assets
                .strategic_scene
                .as_ref()
                .filter(|_| view.strategic)
            {
                let base = view
                    .block_information
                    .as_ref()
                    .map(|report| report.title_colors)
                    .unwrap_or_else(|| {
                        std::array::from_fn(|i| self.assets.selection.blocks[i].pavement_color)
                    });
                let colors = view.hover_colour.property_colours(base).unwrap_or(base);
                let map = self.strategic_scene.prepare(
                    map_assets,
                    &self.renderer,
                    view.scene.camera,
                    Some(&colors),
                )?;
                self.renderer.draw_prepared(
                    &self.frame_target.world_color_view,
                    &self.frame_target.world_depth_view,
                    map,
                );
            } else {
                let pulse_key = (
                    view.effects_revision,
                    view.settings_menu.graphics.detail,
                    view.camera,
                    view.scene.camera,
                );
                if view.hud_cache.pulse_key != Some(pulse_key) {
                    update_city_pulse(
                        &self.assets.city_pulse,
                        &self.renderer,
                        (
                            view.pulse_draw,
                            view.pulse_state.as_ref(),
                            view.settings_menu.graphics.detail,
                        ),
                        view.camera,
                        &mut view.scene,
                        &mut view.prepared,
                    )?;
                    view.hud_cache.pulse_key = Some(pulse_key);
                }
                let lit_white = view
                    .trees
                    .as_ref()
                    .and_then(crate::tree_scene::Layer::palette)
                    .map_or(0, |palette| palette[8]);
                let smoke_key = (
                    view.effects_revision,
                    view.settings_menu.graphics.detail,
                    lit_white,
                    view.camera,
                    view.scene.camera,
                    view.scene.fog,
                );
                if view.hud_cache.smoke_key != Some(smoke_key) {
                    update_city_smoke(
                        &self.renderer,
                        (
                            view.smoke_draw,
                            view.smoke_state.as_ref(),
                            view.settings_menu.graphics.detail,
                        ),
                        view.trees.as_ref(),
                        view.camera,
                        &mut view.scene,
                        &mut view.prepared,
                    )?;
                    view.hud_cache.smoke_key = Some(smoke_key);
                }
                self.assets.sidewalk_labels.update(
                    &self.renderer,
                    &mut self.sidewalk_labels,
                    &mut self.sidewalk_shading,
                    &view.scene,
                    view.camera,
                    view.settings_menu.graphics.distance,
                )?;
                // Apply descriptor colours after the other dynamic scene updates.
                // An optional colour observation cannot terminate the frame.
                let _ = view
                    .hover_colour
                    .upload(&self.renderer, &mut view.prepared, &view.scene);
                // 0x4eb580 submits current points each rendered frame. Use the
                // independent publication rather than the slower Status reply.
                if let Some(layer) = &view.construction {
                    view.dust.update(
                        &self.assets.dust,
                        &self.renderer,
                        layer.dust(),
                        view.camera,
                        view.scene.camera,
                        view.scene.fog,
                    )?;
                }
                // The city pass clears the world target, so it also draws the dust
                // as its particles; an earlier pass would be overwritten.
                self.renderer.draw_city_with_pavement_labels(
                    &self.frame_target.world_color_view,
                    &self.frame_target.world_depth_view,
                    &view.prepared,
                    &self.sidewalk_labels,
                    view.dust.prepared.as_ref().filter(|_| view.dust.active),
                    &view.scene.city_light_passes(),
                );
                let mr_monopoly_key = (view.scene.camera, view.scene.fog);
                if view.hud_cache.mr_monopoly_camera != Some(mr_monopoly_key) {
                    for index in 0..self.mr_monopoly_draws {
                        self.renderer.update_camera(
                            &self.mr_monopoly,
                            index,
                            view.scene.camera,
                            view.scene.fog,
                        )?;
                    }
                    view.hud_cache.mr_monopoly_camera = Some(mr_monopoly_key);
                }
                self.renderer.draw_world_overlay(
                    &self.frame_target.world_color_view,
                    &self.frame_target.world_depth_view,
                    &self.mr_monopoly,
                );
                // The quoted model is world geometry. Composite it while the city
                // depth attachment is still retained, before any UI pass clears it.
                if let (Some(planning), Some(_menu)) = (&mut view.planning, &self.menu) {
                    let inputs = &self.assets.inputs;
                    let files = crate::build_view::PreviewFiles {
                        build_file: &inputs.build_file,
                        executable: &inputs.executable,
                        directory: &inputs.directory,
                        archive: &inputs.archive,
                        suncols: &inputs.suncols,
                        phase: view.live_status.as_ref().map_or(9, |status| status.hour),
                    };
                    if let Some(preview) = planning.preview(
                        &self.renderer,
                        view.scene.camera,
                        view.scene.fog,
                        &self.assets.selection,
                        files,
                    )? {
                        self.renderer.draw_world_overlay(
                            &self.frame_target.world_color_view,
                            &self.frame_target.world_depth_view,
                            preview,
                        );
                        if let Some(marker) = planning.preview_marker() {
                            self.renderer.draw_world_overlay(
                                &self.frame_target.world_color_view,
                                &self.frame_target.world_depth_view,
                                marker,
                            );
                        }
                    }
                }
                // Keep Original's FXAA/marker order. MSAA must finish these last
                // depth-tested world draws before resolving into the UI target.
                if self.renderer.sample_count() == 1 {
                    self.frame_target.finish_world(&self.renderer);
                }
                self.renderer
                    .update_camera(&view.markers, 0, view.scene.camera, view.scene.fog)?;
                // 004b3c70 submits the eight corners against the city depth.
                // Clearing it here exposes rear/bottom legs through the roof.
                self.renderer.draw_world_overlay(
                    &self.frame_target.world_color_view,
                    &self.frame_target.world_depth_view,
                    &view.markers,
                );
                if self.renderer.sample_count() > 1 {
                    self.frame_target.finish_world(&self.renderer);
                }
            }
            if view.strategic {
                self.frame_target.finish_world(&self.renderer);
            }
            if view.city_layers().hud_visible() {
                use camera_live::ui_graph::PanelId::*;
                // The bottom-right round controls share the navigation backing;
                // draw their original-texture faces after it, along with the clock.
                if let Some(status) = &view.live_status {
                    if view.prompts.request().is_some() && !view.options_button_pressed()
                        || view.stats_requested
                        || status.stats.is_some()
                    {
                        view.time_panel.cancel_input();
                        view.time_pressed = None;
                    }
                    view.time_panel
                        .update(&self.assets.time_panel, &self.renderer, status)?;
                }
                if let Some(graph) = &view.ui_graph {
                    view.time_panel.graph_gates(
                        graph.body(camera_live::ui_graph::PanelId::Clock),
                        graph.body(camera_live::ui_graph::PanelId::E),
                        graph.speed_disabled != 0,
                        graph.speed_blink,
                    );
                    view.time_panel
                        .prepare_graph(&self.assets.time_panel, &self.renderer)?;
                }
                let mut panel_id = super::city_panel_order::tail(
                    view.ui_graph.as_ref(),
                    view.auction_notice.visible(),
                );
                while let Some(id) = panel_id {
                    // The price/offer editor is the reports panel B (apartments: H),
                    // painted at its own place in the primary list: under the card,
                    // auction notice and prompt panels, over the earlier ones.
                    if let (Some(adjustment), Some(menu)) = (&mut view.adjustment, &self.menu)
                        && super::city_panel_order::adjustment_slot(adjustment.apartment.is_some())
                            == id
                    {
                        adjustment.pointer(menu.adjustment_assets(), view.pointer);
                        adjustment.prepare(menu.adjustment_assets(), &self.renderer)?;
                        if let Some(panel) = &adjustment.prepared {
                            self.renderer.draw_overlay(
                                &self.frame_target.color_view,
                                &self.frame_target.depth_view,
                                panel,
                            );
                        }
                    }
                    match id {
                        OtherPrimary(2) => {
                            if let (Some(menu), Some(status)) = (&self.menu, &view.live_status) {
                                view.event_list.update(
                                    menu.event_list_assets(),
                                    &self.renderer,
                                    status.event_list_visible,
                                    status.event_list_settled,
                                )?;
                                if let Some(panel) = &view.event_list.prepared {
                                    //43ce12 inserts model14, then13..0 move to head;43cb40 draws tail first.
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                        }
                        A => {
                            // Native 404eb0 closes the current main/Block Information panel
                            // before 43be20 opens the construction planner. Keep its retained
                            // state for dismissal, but do not composite glyphs behind the
                            // planner's translucent body.
                            let base_panel_visible =
                                view.main_panel_visible() && view.planning.is_none();
                            if base_panel_visible
                                && !view.main_body_active()
                                && let Some(menu) = &self.menu
                                && view
                                    .toolbar_policy(menu, &self.assets.selection.blocks, false)
                                    .is_none()
                            {
                                let key = (
                                    view.details_transition.frame(),
                                    self.renderer.settings_generation(),
                                );
                                if view
                                    .hud_cache
                                    .ordinary_transition
                                    .as_ref()
                                    .is_none_or(|(cached, _)| *cached != key)
                                {
                                    let panel = menu
                                        .locator_assets()
                                        .ordinary_transition_scene(&self.renderer, key.0)?;
                                    view.hud_cache.ordinary_transition = Some((key, panel));
                                }
                                if let Some((_, panel)) = &view.hud_cache.ordinary_transition {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                            if base_panel_visible
                                && view.main_body_active()
                                && view.citizen.active.is_some()
                                && let Some(menu) = &self.menu
                            {
                                let panel =
                                    view.citizen.panel(menu.locator_assets(), &self.renderer)?;
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    panel,
                                );
                            }
                            if view.citizen.active.is_none()
                                && base_panel_visible
                                && view.main_body_active()
                                && !view.strategic
                                && view.operations.building.is_none()
                                && let Some((panel, _)) = &view.information
                            {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    panel,
                                );
                            }
                            if view.citizen.active.is_none()
                                && base_panel_visible
                                && view.main_body_active()
                                && !view.strategic
                                && view.adjustment.is_none()
                                && view.operations.building.is_some()
                                && let (Some(menu), Some(data)) =
                                    (&self.menu, &view.operations.inspection)
                            {
                                let panel = menu.business_assets().prepare_cached(
                                    &mut view.hud_cache.business_panel,
                                    &self.renderer,
                                    &view.operations,
                                    data.demolition_label,
                                )?;
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    panel,
                                );
                            }
                            if base_panel_visible
                                && let Some(menu) = &self.menu
                                && let Some(policy) =
                                    view.toolbar_policy(menu, &self.assets.selection.blocks, false)
                                && policy.shown
                            {
                                let resident_report = view
                                    .citizen
                                    .active
                                    .as_ref()
                                    .map(|_| crate::utility_report::View::default());
                                let report =
                                    resident_report.as_ref().unwrap_or(&view.utility_report);
                                let transition = (!view.main_body_active())
                                    .then_some(view.details_transition.frame());
                                let (shown, frame, backings) =
                                    menu.locator_assets().ordinary_toolbar_cache_key(
                                        policy,
                                        &view.toolbar_input,
                                        report,
                                        transition,
                                    );
                                let key =
                                    (shown, frame, backings, self.renderer.settings_generation());
                                if view
                                    .hud_cache
                                    .ordinary_toolbar
                                    .as_ref()
                                    .is_none_or(|(cached, _)| *cached != key)
                                {
                                    let panel =
                                        menu.locator_assets().ordinary_toolbar_frame_scene(
                                            &self.renderer,
                                            policy,
                                            &view.toolbar_input,
                                            report,
                                            transition,
                                        )?;
                                    view.hud_cache.ordinary_toolbar = Some((key, panel));
                                }
                                if let Some((_, panel)) = &view.hud_cache.ordinary_toolbar {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                            if base_panel_visible {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    &view.detail_icons[view.detail_scene_index()],
                                );
                            }
                            if let Some(menu) = &self.menu
                                && view.planning.is_none()
                                && !view.strategic
                                && view.main_panel_visible()
                                && view.main_body_active()
                                && view
                                    .ordinary_toolbar_category(&self.assets.selection.blocks)
                                    .is_none()
                                && view._fresh_session.is_some()
                                && view.selected.is_some_and(|s| {
                                    let block = &self.assets.selection.blocks[s.category];
                                    s.building.is_none()
                                        && view.block_information.as_ref().is_some_and(|report| {
                                            report.side_controls(block.id, block.kind != 0)[2]
                                        })
                                })
                                && !view.selected.is_some_and(|s| {
                                    view.live_status.as_ref().is_some_and(|status| {
                                        status
                                            .auction_locked_categories
                                            .contains(&self.assets.selection.blocks[s.category].id)
                                    })
                                })
                            {
                                let [l, t, r, b] = menu.planning_assets().entry_bounds;
                                let hovered = view.pointer.is_some_and(|p| {
                                    let [x, y] = p.map(|v| v as f32 * 0.5);
                                    x >= l && x <= r && y >= t && y <= b
                                });
                                let key = (hovered, self.renderer.settings_generation());
                                if view
                                    .hud_cache
                                    .planning_entry
                                    .as_ref()
                                    .is_none_or(|(cached, _)| *cached != key)
                                {
                                    let icon =
                                        menu.planning_assets().entry(&self.renderer, hovered)?;
                                    view.hud_cache.planning_entry = Some((key, icon));
                                }
                                if let Some((_, icon)) = &view.hud_cache.planning_entry {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        icon,
                                    );
                                }
                            }
                        }
                        F => {
                            // Mode3 entry4b5370 hides the miniature navigator. Keeping
                            // it over the full map obscures the southeastern properties.
                            if !view.strategic
                                && (view.ui_graph.is_none()
                                    || view.ui_graph.as_ref().is_some_and(|g| {
                                        g.shell(camera_live::ui_graph::PanelId::F)
                                    }))
                            {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    &view.navigator,
                                );
                            }
                        }
                        // The retained locator scene holds D's map markers first and
                        // C's body after them. D is registered first, so a popup
                        // (prompt, auction notice, cards) is painted over the markers.
                        D | C => {
                            if view.strategic
                                && let Some(panel) =
                                    view.locator.as_ref().and_then(|l| l.prepared.as_ref())
                            {
                                match super::city_panel_order::locator_part(id) {
                                    Some(super::city_panel_order::LocatorPart::MapMarkers) => {
                                        self.renderer.draw_overlay_world(
                                            &self.frame_target.color_view,
                                            &self.frame_target.depth_view,
                                            panel,
                                        )
                                    }
                                    _ => self.renderer.draw_overlay_hud(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    ),
                                }
                            }
                        }
                        Comparison => {
                            if view.statistics_visible()
                                && let Some(panel) =
                                    view.comparison.as_ref().and_then(|c| c.prepared.as_ref())
                            {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    panel,
                                );
                            }
                        }
                        OtherPrimary(3) => {
                            // Connected chat: retained lines along the bottom edge of the 3D view,
                            // and the Chat panel while it is open.
                            if let (Some(chat), Some(menu)) = (
                                view.live_status.as_ref().and_then(|s| s.chat.as_ref()),
                                &self.menu,
                            ) && (view.chat_panel.open || !chat.lines.is_empty())
                            {
                                let panel = menu.comparison_assets().prepare_chat(
                                    &self.renderer,
                                    chat,
                                    &view.chat_panel,
                                    menu.ui_tick(),
                                )?;
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    &panel,
                                );
                            }
                        }
                        E => {
                            let icon = view.navigation_feedback();
                            if view.ui_graph.is_none()
                                || view.graph_body(camera_live::ui_graph::PanelId::E)
                            {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    &view.navigation[icon],
                                );
                            }
                            if let Some(bottom) = &view.time_panel.bottom_prepared {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    bottom,
                                );
                            }
                        }
                        Clock => {
                            if let Some(panel) = &view.time_panel.prepared {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    panel,
                                );
                            }
                            if view.cash_arrow.active
                                && let Some(arrow) = &view.cash_arrow.prepared
                            {
                                self.renderer.draw_overlay(
                                    &self.frame_target.color_view,
                                    &self.frame_target.depth_view,
                                    arrow,
                                );
                            }
                        }
                        G => {
                            if let Some(menu) = &self.menu
                                && let Some(planning) = &mut view.planning
                            {
                                planning.sync_model_variants(&self.assets.inputs.build_file)?;
                                if let Some(grid) = planning.grid_overlay(&self.renderer)? {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        &grid,
                                    );
                                }
                                menu.planning_assets().prepare(&self.renderer, planning)?;
                                if let Some(panel) = &planning.prepared {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                        }
                        OtherPrimary(8) => {
                            // 0x41d700 promotes the notice. Its expanded body
                            // overlaps the card's upper-right edge, so paint it
                            // at this position in the shared stacking order.
                            if let Some(menu) = &self.menu {
                                view.auction_notice.prepare(
                                    menu.auction_notice_assets(),
                                    &self.renderer,
                                    view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                                )?;
                                if let Some(panel) = &view.auction_notice.prepared {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                        }
                        OtherPrimary(17) => {
                            if let Some(menu) = &self.menu {
                                let notices = view
                                    .live_status
                                    .as_ref()
                                    .map(|s| s.notices.as_slice())
                                    .unwrap_or(&[]);
                                view.notifications.prepare(
                                    menu.notification_assets(),
                                    &self.renderer,
                                    if view.strategic { &[] } else { notices },
                                    view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                                )?;
                                if let Some(panel) = &view.notifications.prepared {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                        }
                        OtherPrimary(7) => {
                            if let (Some(menu), Some(status)) = (&self.menu, &view.live_status) {
                                let pointer = view
                                    .pointer
                                    .filter(|_| !view.toolbar_right_held)
                                    .map(|p| p.map(|v| v as f32 * 0.5));
                                let settings_gen = self.renderer.settings_generation();
                                let entry_key = (
                                    menu.card_assets().entry_texture(
                                        status.card_entry,
                                        status.card_visual,
                                        &view.card_input,
                                        pointer,
                                    ),
                                    settings_gen,
                                );
                                if view
                                    .hud_cache
                                    .card_entry
                                    .as_ref()
                                    .is_none_or(|(cached, _)| *cached != entry_key)
                                {
                                    let entry = menu.card_assets().entry_scene(
                                        &self.renderer,
                                        status.card_entry,
                                        status.card_visual,
                                        &view.card_input,
                                        pointer,
                                    )?;
                                    view.hud_cache.card_entry = Some((entry_key, entry));
                                }
                                if let Some((_, entry)) = &view.hud_cache.card_entry {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        entry,
                                    );
                                }
                                if let Some(card) = status.card {
                                    let (panel_val, buttons) = menu.card_assets().panel_cache_key(
                                        card,
                                        &view.card_input,
                                        pointer,
                                    );
                                    let panel_key = (panel_val, buttons, settings_gen);
                                    if view
                                        .hud_cache
                                        .card_panel
                                        .as_ref()
                                        .is_none_or(|(cached, _)| *cached != panel_key)
                                    {
                                        let panel = menu.card_assets().prepare(
                                            &self.renderer,
                                            card,
                                            &view.card_input,
                                            pointer,
                                        )?;
                                        view.hud_cache.card_panel = Some((panel_key, panel));
                                    }
                                    if let Some((_, panel)) = &view.hud_cache.card_panel {
                                        self.renderer.draw_overlay(
                                            &self.frame_target.color_view,
                                            &self.frame_target.depth_view,
                                            panel,
                                        );
                                    }
                                } else {
                                    view.hud_cache.card_panel = None;
                                }
                            }
                        }
                        OtherPrimary(1) => {
                            if let Some(menu) = &self.menu {
                                view.market_share_pointer_feedback(menu);
                                view.market_share_panel.update(
                                    menu.market_share_assets(),
                                    &self.renderer,
                                    view.live_status
                                        .as_ref()
                                        .and_then(|s| s.market_share.as_ref()),
                                )?;
                                if let Some(panel) = &view.market_share_panel.prepared {
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        panel,
                                    );
                                }
                            }
                        }
                        OtherPrimary(9) => {
                            Self::draw_tutorial_visual(
                                &self.assets,
                                &self.menu,
                                &self.renderer,
                                &self.frame_target.color_view,
                                &self.frame_target.depth_view,
                                view,
                            )?;
                            if let Some(menu) = &self.menu
                                && let Some(snapshot) = view.prompts.snapshot(
                                    view.pointer
                                        .map(|p| p.map(|v| v as f32 * 0.5))
                                        .unwrap_or([-1.; 2]),
                                )
                            {
                                let offset = view.live_status.as_ref().map_or([0.; 2], |status| {
                                    status.tutorial_interaction.prompt_offset()
                                });
                                let key = menu
                                    .prompt_assets()
                                    .snapshot_cache_key(&snapshot, offset)
                                    .map(|(g, req, btns, off)| {
                                        (g, req, btns, off, self.renderer.settings_generation())
                                    });
                                if let Some(key) = key {
                                    if view
                                        .hud_cache
                                        .prompt_panel
                                        .as_ref()
                                        .is_none_or(|(cached, _)| *cached != key)
                                    {
                                        let panel = menu.prompt_assets().prepare_snapshot(
                                            &self.renderer,
                                            &snapshot,
                                            offset,
                                        )?;
                                        view.hud_cache.prompt_panel = Some((key, panel));
                                    }
                                    if let Some((_, panel)) = &view.hud_cache.prompt_panel {
                                        self.renderer.draw_overlay(
                                            &self.frame_target.color_view,
                                            &self.frame_target.depth_view,
                                            panel,
                                        );
                                    }
                                } else {
                                    let panel = menu.prompt_assets().prepare_snapshot(
                                        &self.renderer,
                                        &snapshot,
                                        offset,
                                    )?;
                                    self.renderer.draw_overlay(
                                        &self.frame_target.color_view,
                                        &self.frame_target.depth_view,
                                        &panel,
                                    );
                                }
                            } else {
                                view.hud_cache.prompt_panel = None;
                            }
                        }
                        _ => {}
                    }
                    panel_id = super::city_panel_order::previous(
                        view.ui_graph.as_ref(),
                        view.auction_notice.visible(),
                        id,
                    )?;
                }
                if let Some(tooltip) = view.tooltip.as_ref().or(view.world_tooltip.as_ref()) {
                    self.renderer.draw_overlay(
                        &self.frame_target.color_view,
                        &self.frame_target.depth_view,
                        tooltip,
                    );
                }
            }
            // Statistics is a secondary-group screen, like Options. Do not
            // composite the retained primary HUD underneath its translucent mesh.
            // 49dcb0/4b5370 retain the city camera and add no fullscreen fade.
            if let Some(menu) = &self.menu {
                view.stats_panel.update(
                    menu.stats_assets(),
                    &self.renderer,
                    view.live_status
                        .as_ref()
                        .and_then(|status| status.stats.as_ref()),
                )?;
                if let Some(panel) = &view.stats_panel.prepared {
                    self.renderer.draw_overlay(
                        &self.frame_target.color_view,
                        &self.frame_target.depth_view,
                        panel,
                    );
                }
            }
            self.present_city_frame(presenter)?;
            return Ok(true);
        }
        Ok(false)
    }
}

impl Inspection {
    /// 0x43d0f0 reads current logic eye/yaw even while a resident owns the
    /// camera. The ordinary block inertia is retained only for returning.
    pub(in crate::intro) fn navigator_arrow_pose(&self) -> Result<([f32; 2], f32), String> {
        if self.resident_camera_runs() {
            return self
                .camera_producer
                .as_ref()
                .map(|producer| producer.navigator_pose())
                .ok_or_else(|| "Resident navigator camera owner retired".into());
        }
        let eye = if self.strategic {
            self.camera.eye
        } else {
            self.inertia.sample(0.)?.0
        };
        Ok(([eye[0], eye[2]], self.controls.angle))
    }
}

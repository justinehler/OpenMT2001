//! `Intro::draw_auction`, a phase of `Intro::draw` (#99).
use super::*;

fn map_caption(focus: &mut camera_live::focus::Focus, hovered: Option<(usize, u32)>, inside: bool) {
    if let Some((category, text_id)) = hovered {
        focus.show_category(category, text_id, true);
    } else if inside {
        focus.clear_primary();
    }
}

fn map_graph_admitted(graph: Option<&camera_live::ui_graph::UiGraphState>) -> bool {
    auction_panel_admitted(graph, 3)
}

/// The room's panels draw only while their group and panel are enabled.
fn auction_panel_admitted(graph: Option<&camera_live::ui_graph::UiGraphState>, index: u8) -> bool {
    graph.is_none_or(|graph| {
        graph
            .panel(camera_live::ui_graph::PanelId::Auction(index))
            .ok()
            .is_some_and(|panel| {
                graph.group(panel.group).enabled != 0
                    && panel.draw_enabled != 0
                    && panel.block34c == 0
                    && panel.requested != 0
            })
    })
}

impl Intro {
    pub(super) fn draw_auction(&mut self, presenter: &Presenter) -> Result<bool, String> {
        if let Some(view) = &self.inspection {
            // Unresolved startup media is the untaken branch, just as in
            // the worker's activity consumer; only a known nonzero byte gates.
            use crate::live_host::process_runtime::{Byte, Error};
            let media_admitted = matches!(
                self.assets.process_runtime.byte(Byte::Media8fca98),
                Ok(0) | Err(Error::Absent | Error::MediaProbeUnavailable)
            );
            // Options disables the tertiary group, so the map takes no samples.
            let admitted = media_admitted
                && !view.options_visible()
                && view
                    .auction
                    .scene
                    .as_ref()
                    .is_some_and(|(_, active)| *active)
                && view
                    .live_status
                    .as_ref()
                    .and_then(|s| s.auction.as_ref())
                    .is_some_and(|a| a.visible)
                && map_graph_admitted(view.ui_graph.as_ref());
            view.auction_panel.set_map_admitted(admitted);
        }
        if let Some(view) = &mut self.inspection
            && view
                .ui_graph
                .as_ref()
                .is_none_or(|g| g.group_enabled(camera_live::navigation::Group::Tertiary))
            && view
                .auction
                .scene
                .as_ref()
                .is_some_and(|(_, active)| *active)
        {
            // 4e02d0/4e0590 also run while interface mode 2 presents the room.
            // Use the ordinary owner's requested/current/sampled records.
            let callback_time = view.started.elapsed().as_secs_f64() * 50.;
            if let Some(producer) = &mut view.camera_producer
                && producer.raw_camera_enabled(false)
            {
                while view.tick <= callback_time.floor() as usize {
                    producer.raw_central(camera_producer::script::input(
                        CameraCallbackInput {
                            keys: [false; 4],
                            drag: [0; 2],
                            buttons: [false; 2],
                        },
                        false,
                        50,
                        false,
                        false,
                    ))?;
                    view.tick += 1;
                }
                producer.sample_camera(&mut view.camera, callback_time.fract() as f32)?;
            } else {
                view.tick = callback_time.floor() as usize + 1;
            }
            let camera = CameraSample {
                vertical_fov: crate::auction_scene::initial_camera().vertical_fov,
                ..view.camera
            };
            // Preparation is synchronous, while the completed controller cut
            // arrives through Status. Present the room only with that cut.
            let Some(auction) = view
                .live_status
                .as_ref()
                .and_then(|s| s.auction.as_ref())
                .filter(|a| !a.participants.is_empty())
            else {
                self.renderer.flush_batch();
                presenter
                    .present_binding(&self.frame_target.binding)
                    .map_err(|e| e.to_string())?;
                return Ok(true);
            };
            view.auction
                .reframe(&self.renderer, self.world_size, camera)?;
            view.auction
                .update_participants(&self.renderer, &auction.participants)?;
            view.auction
                .update_markers(&self.renderer, auction.floor_marker_x)?;
            view.auction_panel
                .set_projection(crate::auction_panel::projection::Projection::new(
                    self.world_size,
                    self.frame_layout,
                    self.frame_target.physical_size(),
                ));
            view.auction_panel
                .set_camera(crate::auction_scene::Assets::camera_matrix_for_pose(
                    camera,
                    self.world_size,
                )?);
            view.auction
                .update_spotlights(&self.renderer, &auction.spotlights)?;
            let scene = &view
                .auction
                .scene
                .as_ref()
                .ok_or("Auction scene missing")?
                .0;
            self.renderer.draw_prepared(
                &self.frame_target.world_color_view,
                &self.frame_target.world_depth_view,
                scene,
            );
            if let Some(lights) = &view.auction.spotlights {
                self.renderer.draw_world_overlay(
                    &self.frame_target.world_color_view,
                    &self.frame_target.world_depth_view,
                    lights,
                );
            }
            self.frame_target.finish_world(&self.renderer);
            // 465490 runs the room in interface mode 1 (the tertiary group).
            // Options switches to mode 4 (49e860/4b5370), which keeps the room
            // drawn and disables that group.
            let mut building_caption_shown = false;
            if !view.options_visible() {
                if let Some(status) = &view.live_status {
                    if view.prompts.request().is_some()
                        || view.stats_requested
                        || status.stats.is_some()
                    {
                        view.time_panel.cancel_input();
                        view.time_pressed = None;
                    }
                    view.time_panel
                        .update(&self.assets.time_panel, &self.renderer, status)?;
                    if let Some(panel) = &view.time_panel.prepared {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            panel,
                        );
                    }
                }
                if let Some(menu) = &self.menu {
                    if let Some(sender) = &view._fresh_session
                        && let Some(activity) = view.auction_panel.watch_map()
                    {
                        sender
                            .stall_send(
                                FreshRequest::WatchAuctionMap(activity),
                                openmt2001::stall_site!("channel send"),
                            )
                            .map_err(|_| "Auction map activity session disconnected")?;
                    }
                    let admitted = view.auction_panel.map_admitted();
                    let picking = self.assets.process_runtime.picking_projection().ok();
                    let request = openmt2001::auction_panel::map_hover::Request {
                        bounds: menu.auction_panel_assets().map_bounds()?,
                        pointer: view.pointer.map(|p| p.map(|v| v / 2)),
                        blocked: view.mouse_buttons[1],
                        modal: view.prompts.visible(),
                        restricted: picking.filter(|p| p.block == 1).map(|p| p.block_id),
                    };
                    view.auction_panel.update_map_hover(
                        request,
                        admitted,
                        view.live_status
                            .as_ref()
                            .and_then(|s| s.auction.as_ref())
                            .and_then(|a| a.maps.as_ref()),
                    )?;
                    let hover = view.auction_panel.map_hover();
                    if admitted {
                        if hover.reset_cursor
                            && let Some(state) = &mut view.camera_ui
                        {
                            state.ui_cursor(openmt2001::camera::primary::CursorRequest {
                                state: 0,
                                priority: 1,
                            })?;
                        }
                        // 0x4159a0 calls 0x43d290: the hovered descriptor supplies
                        // the shared primary caption; the lot highlight is separate.
                        let block = hover.category.and_then(|id| {
                            self.assets.selection.blocks.iter().find(|b| b.id == id)
                        });
                        map_caption(
                            &mut view.camera_focus,
                            block.map(|b| (b.id, b.text_id)),
                            request.inside(),
                        );
                    }
                    let next = admitted
                        .then_some(view.camera_focus.caption())
                        .flatten()
                        .zip(request.pointer)
                        .filter(|_| request.inside() && !request.modal);
                    if view.tooltip_state != next {
                        view.tooltip = next
                            .map(|(id, point)| {
                                self.assets.tooltip.prepare(&self.renderer, id, point)
                            })
                            .transpose()?;
                        view.tooltip_state = next;
                    }
                    view.auction_panel.prepare(
                        menu.auction_panel_assets(),
                        &self.renderer,
                        view.live_status.as_ref().and_then(|s| s.auction.as_ref()),
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    )?;
                    if let Some(panel) = &view.auction_panel.prepared {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            panel,
                        );
                    }
                    if let Some(tooltip) = &view.tooltip {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            tooltip,
                        );
                    }
                    // 415220 draws the block layout and asks the shared caption
                    // to show the building under the pointer, immediately. The
                    // caption itself is drawn last (see the end of the room).
                    let pointer = view.pointer.map(|p| p.map(|v| v / 2));
                    let hovered = menu.auction_panel_assets().hovered_layout_building(
                        view.live_status.as_ref().and_then(|s| s.auction.as_ref()),
                        auction_panel_admitted(view.ui_graph.as_ref(), 4),
                        request.blocked,
                        pointer,
                    )?;
                    let building = match (hovered, view.pointer) {
                        (Some(caption), Some(point)) => {
                            // An unlinked building shows the caption's empty text.
                            let text = match caption {
                                Some(caption) => view
                                    .auction_panel
                                    .building_caption_text(
                                        caption,
                                        &self.assets.ui_text.fonts().language,
                                    )?
                                    .to_vec(),
                                None => Vec::new(),
                            };
                            Some((text, crate::tooltip::pointer_anchor(point)))
                        }
                        _ => {
                            view.auction_panel.forget_building_caption();
                            None
                        }
                    };
                    if building != view.world_tooltip_state {
                        view.world_tooltip = building
                            .as_ref()
                            .map(|(text, point)| {
                                if text.is_empty() {
                                    self.assets.tooltip.prepare_empty(&self.renderer, *point)
                                } else {
                                    self.assets.tooltip.prepare_glyphs(
                                        &self.renderer,
                                        self.assets.ui_text.fonts(),
                                        text,
                                        *point,
                                    )
                                }
                            })
                            .transpose()?;
                        view.world_tooltip_state = building;
                    }
                    building_caption_shown = view.world_tooltip.is_some();
                }
                Self::draw_tutorial_visual(
                    &self.assets,
                    &self.menu,
                    &self.renderer,
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    view,
                )?;
            }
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
            if let Some(menu) = &self.menu
                && let Some(snapshot) = view.prompts.snapshot(
                    view.pointer
                        .map(|p| p.map(|v| v as f32 * 0.5))
                        .unwrap_or([-1.; 2]),
                )
            {
                let panel = menu.prompt_assets().prepare_snapshot(
                    &self.renderer,
                    &snapshot,
                    view.live_status.as_ref().map_or([0.; 2], |status| {
                        status.tutorial_interaction.prompt_offset()
                    }),
                )?;
                self.renderer.draw_overlay(
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    &panel,
                );
            }
            // The shared caption is the last overlay of the frame, above every
            // panel and prompt.
            if building_caption_shown && let Some(tooltip) = &view.world_tooltip {
                self.renderer.draw_overlay(
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    tooltip,
                );
            }

            if let Some(status) = &view.live_status {
                presenter.set_title(&format!(
                    "OpenMT2001 - auction{}",
                    status
                        .failure
                        .as_ref()
                        .map_or(String::new(), |e| format!(" - stopped: {e}"))
                ));
            }
            self.present_city_frame(presenter)?;
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auction_map_hover_caption_is_immediate_and_empty_map_clears_primary() {
        let mut focus = camera_live::focus::Focus::default();
        map_caption(&mut focus, Some((7, 2249)), true);
        assert_eq!(focus.caption(), Some(2249));
        map_caption(&mut focus, Some((8, 2250)), true);
        assert_eq!(focus.caption(), Some(2250));
        map_caption(&mut focus, None, false);
        assert_eq!(
            focus.caption(),
            Some(2250),
            "outside misses do not clear primary"
        );
        map_caption(&mut focus, None, true);
        assert_eq!(focus.caption(), None);
    }
    #[test]
    fn auction_map_draw_guard_skips_missing_optional_graph_panel() {
        let mut graph = camera_live::ui_graph::refresh_fixture([0; 600]);
        graph
            .panels
            .remove(&camera_live::ui_graph::PanelId::Auction(3));
        assert!(!map_graph_admitted(Some(&graph)));
        assert!(map_graph_admitted(None));
    }
}

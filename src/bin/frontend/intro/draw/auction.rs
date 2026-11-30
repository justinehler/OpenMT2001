//! `Intro::draw_auction`, a phase of `Intro::draw` (#99).
use super::*;

impl Intro {
    pub(super) fn draw_auction(&mut self, presenter: &Presenter) -> Result<bool, String> {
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

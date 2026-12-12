//! The layers every live city frame ends with, in paint order: the
//! secondary group (In-Game Options, Save Game, Settings), the Quit
//! confirmation, the pause banner and the engine page. The city view and the
//! auction room both finish here, since 49e860 opens Options over either.
use super::*;

impl Intro {
    pub(super) fn present_city_frame(&mut self, presenter: &Presenter) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            if view.options_visible() {
                if view.save_visible() {
                    let panel = self.assets.save_dialog.prepare(
                        &self.renderer,
                        &view.save_dialog,
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                        view.secondary_fade.alpha(),
                    )?;
                    self.renderer.draw_overlay(
                        &self.frame_target.color_view,
                        &self.frame_target.depth_view,
                        &panel,
                    );
                    if let Some(modal) = self.assets.save_dialog.prepare_name_modal(
                        &self.renderer,
                        &view.save_dialog,
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    )? {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            &modal,
                        );
                    }
                    if let Some((dialog, pressed_button)) = view.save_dialog.generic_prompt()
                        && let Some(menu) = &self.menu
                    {
                        let panel = menu.frontend_prompt_assets().prepare_screen_confirmation(
                            &self.renderer,
                            dialog,
                            view.pointer
                                .map(|p| p.map(|v| v as f32 * 0.5))
                                .unwrap_or([-1.; 2]),
                            pressed_button,
                        )?;
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            &panel,
                        );
                    }
                } else if view.settings_visible() {
                    view.settings_menu.update_levels(
                        &self.assets.settings_menu,
                        &self.renderer,
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                        self.audio_levels,
                    )?;
                    if let Some(panel) = &view.settings_menu.prepared {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            panel,
                        );
                    }
                } else {
                    view.game_options.update(
                        &self.assets.game_options,
                        &self.renderer,
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                        view.secondary_fade.alpha(),
                    )?;
                    if let Some(panel) = &view.game_options.prepared {
                        self.renderer.draw_overlay(
                            &self.frame_target.color_view,
                            &self.frame_target.depth_view,
                            panel,
                        );
                    }
                }
            }
            if view.game_options.quit_prompt.request().is_some()
                && let Some(menu) = &self.menu
            {
                view.game_options.quit_prompt.cursor(
                    view.pointer
                        .map(|p| p.map(|v| v as f32 * 0.5))
                        .unwrap_or([-1.; 2]),
                );
                let panel = menu
                    .frontend_prompt_assets()
                    .prepare_frontend_prompt(&self.renderer, &view.game_options.quit_prompt)?;
                self.renderer.draw_overlay(
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    &panel,
                );
            }
            // 4b4dae draws the pause banner after every interface group.
            if let Some(banner) = view.pause_banner.update(
                &self.assets.pause_banner,
                &self.renderer,
                view.live_status.as_ref().and_then(|s| s.pause_banner),
            )? {
                self.renderer.draw_overlay(
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    banner,
                );
            }
            self.draw_engine_page()?;
            // 0x458af0 captures the fully painted frame, interface included.
            if self.screenshot.take_pending() {
                self.renderer.flush_batch();
                screenshot::capture(presenter, &self.frame_target.binding);
            }
        }
        self.present_frame(presenter)
    }
}

#[cfg(test)]
mod tests {
    /// `Intro` needs the player's original files, so CI cannot draw it. Hold
    /// the routing in source: a draw path that presents the live city by
    /// itself leaves Options active but unpainted.
    #[test]
    fn city_and_auction_frames_finish_through_the_menu_overlays() {
        let auction = include_str!("auction.rs");
        for (path, source) in [
            ("auction", auction),
            ("city", include_str!("inspection.rs")),
        ] {
            assert_eq!(
                source.matches("self.present_city_frame(presenter)").count(),
                1,
                "{path}"
            );
            assert_eq!(source.matches("self.present_frame(").count(), 0, "{path}");
        }
        assert!(auction.contains("if !view.options_visible() {"));
    }
}

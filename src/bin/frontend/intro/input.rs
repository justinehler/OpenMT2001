//! `impl Intro`: inspection_key .. inspection_unfocus, split out of `intro.rs` (#99).
use super::*;
use openmt2001::stall::SenderExt;

#[path = "management_input.rs"]
pub(super) mod management;
#[path = "scene_mouse.rs"]
mod scene_mouse;

impl Intro {
    /// Engine controls consume events before menu and city routes (`F10` or
    /// `Cmd+,` / `Ctrl+,` panel anywhere in menus or live city, the visible
    /// Engine Settings button on the menu and Options screens, plus global `F3`
    /// FPS overlay toggle). Physical process input is still sampled by App
    /// before this modal route.
    pub(crate) fn engine_settings_event(
        &mut self,
        presenter: &impl crate::frame_target::FramePresenter,
        event: &winit::event::WindowEvent,
        size: [u32; 2],
        modifiers: winit::keyboard::ModifiersState,
    ) -> bool {
        let _scope = self.assets.inputs.capabilities.enter();
        if self.end_failure.is_some() {
            if let Some(armed) = &mut self.notice_armed {
                // A notice about the player's files stands until the player
                // answers it: a release whose press came before it appeared
                // (the click that skipped the intro) does not count.
                if end_failure::presses(event) {
                    *armed = true;
                }
                if end_failure::dismisses(event) && (!end_failure::releases(event) || *armed) {
                    self.end_failure = None;
                    self.notice_armed = None;
                }
            } else if end_failure::dismisses(event) {
                self.end_failure = None;
            }
            return end_failure::consumes(event);
        }
        use crate::engine_settings_ui::KeyAction;
        use winit::{
            event::{ElementState, MouseButton, WindowEvent},
            keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
        };
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let [x, y, width, height] = crate::present::ui_rect(size, self.frame_layout);
                let scale = [width / 640., height / 480.];
                let logical = (scale[0] > 0. && scale[1] > 0.).then(|| {
                    [
                        (position.x as f32 - x) / scale[0],
                        (position.y as f32 - y) / scale[1],
                    ]
                });
                self.engine_settings_ui.pointer(logical);
                self.engine_button.pointer(logical);
                // Keep the original pointer current, so the first click after
                // closing uses its actual position. Its held actions were cancelled.
                return false;
            }
            WindowEvent::CursorLeft { .. } => {
                self.engine_settings_ui.pointer(None);
                self.engine_button.pointer(None);
                self.camera_physical.set_edge_pointer(None, [0, 0]);
                return self.engine_settings_ui.visible();
            }
            _ => (),
        }
        // Global F3 toggle for the corner FPS/frame-time HUD (works anywhere).
        if let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = event
            && (event.physical_key == PhysicalKey::Code(KeyCode::F3)
                || event.logical_key == Key::Named(NamedKey::F3))
            && event.state == ElementState::Pressed
            && !event.repeat
        {
            let apply = self
                .engine_settings_ui
                .toggle_fps_overlay(&self.engine_store);
            self.apply_engine_live(presenter, size, apply);
            return true;
        }
        // Global quick-mute hotkey (F8 or Alt+Shift+M, works anywhere).
        if let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = event
            && event.state == ElementState::Pressed
            && !event.repeat
            && ((event.physical_key == PhysicalKey::Code(KeyCode::F8)
                || event.logical_key == Key::Named(NamedKey::F8))
                && !self.camera_physical.alt_held()
                && !self.camera_physical.shift_held()
                && !self.camera_physical.left_ctrl()
                || (event.physical_key == PhysicalKey::Code(KeyCode::KeyM)
                    && self.camera_physical.alt_held()
                    && self.camera_physical.shift_held()))
        {
            let apply = self
                .engine_settings_ui
                .toggle_audio_muted(&self.engine_store);
            self.apply_engine_live(presenter, size, apply);
            return true;
        }
        // Cmd+, (macOS) or Ctrl+, (elsewhere) opens engine settings, and closes
        // them again. A Mac sends F10 to the system unless Fn is held.
        if let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = event
            && event.state == ElementState::Pressed
            && !event.repeat
            && crate::engine_settings_ui::is_comma_shortcut(
                event.physical_key,
                &event.logical_key,
                modifiers,
                cfg!(target_os = "macos"),
            )
        {
            if self.engine_settings_ui.visible() {
                self.engine_settings_ui
                    .handle_key(KeyAction::Close, &self.engine_store);
                return true;
            }
            if self.loading.is_none() {
                self.open_engine_settings();
                return true;
            }
        }
        // Open F10 engine settings anywhere in menus or live city.
        if let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = event
            && (event.physical_key == PhysicalKey::Code(KeyCode::F10)
                || event.logical_key == Key::Named(NamedKey::F10))
            && event.state == ElementState::Pressed
            && !event.repeat
            && !self.engine_settings_ui.visible()
            && self.loading.is_none()
        {
            self.open_engine_settings();
            return true;
        }
        // The visible Engine Settings button (menu and Options screens only).
        if !self.engine_settings_ui.visible()
            && let WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } = event
        {
            let available = self.engine_button_available();
            match self
                .engine_button
                .mouse_left(*state == ElementState::Pressed, available)
            {
                crate::engine_settings_button::Click::Ignored => (),
                crate::engine_settings_button::Click::Taken => return true,
                crate::engine_settings_button::Click::Open => {
                    self.open_engine_settings();
                    return true;
                }
            }
        }
        if !self.engine_settings_ui.visible() {
            return false;
        }
        let mut live_apply = crate::engine_settings_ui::LiveApply::default();
        let consumed = match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if !is_synthetic && event.state == ElementState::Pressed && !event.repeat {
                    let action = match (event.physical_key, &event.logical_key) {
                        (PhysicalKey::Code(KeyCode::F10 | KeyCode::Escape), _)
                        | (_, Key::Named(NamedKey::F10 | NamedKey::Escape)) => {
                            Some(KeyAction::Close)
                        }
                        (PhysicalKey::Code(KeyCode::ArrowUp), _)
                        | (_, Key::Named(NamedKey::ArrowUp)) => Some(KeyAction::Up),
                        (PhysicalKey::Code(KeyCode::ArrowDown), _)
                        | (_, Key::Named(NamedKey::ArrowDown)) => Some(KeyAction::Down),
                        (PhysicalKey::Code(KeyCode::ArrowLeft), _)
                        | (_, Key::Named(NamedKey::ArrowLeft)) => Some(KeyAction::Left),
                        (PhysicalKey::Code(KeyCode::ArrowRight), _)
                        | (_, Key::Named(NamedKey::ArrowRight)) => Some(KeyAction::Right),
                        (PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter), _)
                        | (_, Key::Named(NamedKey::Enter)) => Some(KeyAction::Confirm),
                        (PhysicalKey::Code(KeyCode::Tab), _) | (_, Key::Named(NamedKey::Tab)) => {
                            Some(if self.camera_physical.shift_held() {
                                KeyAction::PrevTab
                            } else {
                                KeyAction::NextTab
                            })
                        }
                        (PhysicalKey::Code(KeyCode::PageUp), _)
                        | (_, Key::Named(NamedKey::PageUp)) => Some(KeyAction::PrevTab),
                        (PhysicalKey::Code(KeyCode::PageDown), _)
                        | (_, Key::Named(NamedKey::PageDown)) => Some(KeyAction::NextTab),
                        _ => None,
                    };
                    if let Some(action) = action {
                        live_apply = self
                            .engine_settings_ui
                            .handle_key(action, &self.engine_store);
                    }
                }
                true
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let down = *state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        live_apply = self.engine_settings_ui.mouse_left(down, &self.engine_store);
                    }
                    MouseButton::Right => {
                        live_apply = self
                            .engine_settings_ui
                            .mouse_right(down, &self.engine_store);
                    }
                    _ => (),
                }
                true
            }
            WindowEvent::MouseWheel { .. } | WindowEvent::Ime(_) => true,
            WindowEvent::Focused(false) => {
                self.engine_settings_ui.cancel_press();
                false
            }
            _ => false,
        };
        if live_apply.has_live_change() {
            self.apply_engine_live(presenter, size, live_apply);
        }
        consumed
    }

    /// Show the panel, first retiring any held original action so the modal
    /// takes input cleanly.
    pub(super) fn open_engine_settings(&mut self) {
        self.engine_settings_ui.open();
        // The key that opened the panel (Cmd+, / Ctrl+,) was already sampled
        // for the game. Let go of it and everything else held.
        self.release_held_input();
        self.engine_button.cancel_press();
        if let Some(view) = &mut self.inspection {
            view.settings_menu.cancel_input();
        }
        if let Some(menu) = &mut self.menu {
            menu.cancel_input();
        }
    }

    fn apply_engine_live(
        &mut self,
        presenter: &impl crate::frame_target::FramePresenter,
        size: [u32; 2],
        apply: crate::engine_settings_ui::LiveApply,
    ) {
        if let Some(mode) = apply.window_mode {
            self.pending_window_mode = Some(mode);
        }
        if let Some(window_size) = apply.window_size {
            self.pending_window_size = Some(window_size);
        }
        if let Some(fps_cap) = apply.fps_cap {
            self.pending_fps_cap = Some(fps_cap);
        }
        let mut presenter_update = PresenterUpdate {
            frame_layout: apply.frame_layout,
            msaa: apply.msaa,
            present_filter: apply.present_filter,
            reprepare_scenes: false,
        };
        if let Some(post_aa) = apply.post_aa {
            self.post_aa = post_aa;
            self.frame_target.set_post_aa(&self.renderer, post_aa);
        }
        if let Some(render_scale) = apply.render_scale {
            self.render_scale = render_scale;
            if !size.contains(&0)
                && presenter_update.frame_layout.is_none()
                && presenter_update.msaa.is_none()
                && presenter_update.present_filter.is_none()
            {
                self.frame_target = FrameTarget::for_scale(
                    presenter,
                    &self.renderer,
                    self.render_scale,
                    self.frame_layout,
                    size,
                );
                self.frame_target.set_post_aa(&self.renderer, self.post_aa);
            }
        }
        if let Some(anisotropy) = apply.anisotropy {
            self.renderer.set_surface_anisotropy(anisotropy);
            presenter_update.reprepare_scenes = true;
        }
        if let Some(ui_filter) = apply.ui_filter {
            self.ui_filter = ui_filter;
            self.renderer
                .set_ui_mmpx(ui_filter == crate::render_settings::UiFilter::Mmpx2x);
            presenter_update.reprepare_scenes = true;
        }
        if let Some(enabled) = apply.texture_overrides {
            self.renderer.set_texture_overrides(
                enabled
                    .then(|| self.texture_override_directory.clone())
                    .flatten()
                    .map(openmt2001::texture_override::OverrideIndex::new),
            );
            presenter_update.reprepare_scenes = true;
        }
        if let Some(scale) = apply.draw_distance_scale {
            let _ = self.assets.scene.set_draw_distance_scale(scale);
            let _ = self.assets.scene.reframe(self.sidewalk_camera);
            if let Some(view) = &mut self.inspection {
                view.set_draw_distance_scale(scale);
            }
            presenter_update.reprepare_scenes = true;
        }
        if let Some(fog) = apply.fog {
            self.fog_enabled = fog;
            let _ = self.assets.scene.set_fog_enabled(fog);
        }
        if let Some(show) = apply.show_fps_overlay {
            self.fps_overlay.set_enabled(show);
        }
        if let Some(enabled) = apply.turbo_speed {
            self.set_turbo_speed_enabled(enabled);
        }
        if let Some(enabled) = apply.smooth_animations {
            self.smooth_animations = enabled;
        }
        if let Some(enabled) = apply.modern_camera {
            self.set_modern_camera(enabled);
        }
        if let Some(speed) = apply.camera_speed {
            self.set_camera_speed(speed);
        }
        if let Some(edge_scroll) = apply.edge_scroll {
            self.set_edge_scroll(edge_scroll);
        }
        if apply.audio_mixer_changed() {
            let mixer =
                crate::audio_bus::AudioMixer::from_settings(&self.engine_settings_ui.settings);
            self.set_audio_mixer(mixer);
        }
        if apply.controller_changed() {
            let s = &self.engine_settings_ui.settings;
            if apply.controller_hints.is_some() {
                self.controller_hints_mode = s.controller_hints;
                self.controller_hints_tracker.on_mode_changed();
            }
            self.pending_controller_config = Some(crate::gamepad::Config {
                enabled: s.controller_enabled,
                cursor_speed: s.controller_cursor_speed,
                camera_speed: s.controller_camera_speed,
                magnetism: s.controller_magnetism,
            });
            if !s.controller_enabled {
                self.set_controller_status(None, false);
            }
        }
        if !presenter_update.is_empty() {
            match &mut self.pending_presenter_update {
                Some(existing) => existing.merge(presenter_update),
                None => self.pending_presenter_update = Some(presenter_update),
            }
        }
    }

    /// Apply one frame of polled controller actions (Tier 1 virtual cursor,
    /// analog dual-stick camera, and Tier 2 context-aware gameplay shortcuts).
    ///
    /// Returns `Some(logical_pos)` if a context shortcut snapped the cursor
    /// (such as Build Planner 7x7 grid snapping) so the caller can keep the
    /// virtual cursor coordinates in sync.
    pub(crate) fn apply_gamepad_frame(
        &mut self,
        presenter: &Presenter,
        actions: &crate::gamepad::FrameActions,
        cursor_logical: [f32; 2],
        device_name: Option<&str>,
        controller_active: bool,
    ) -> Result<(Option<[f32; 2]>, bool), String> {
        use crate::engine_settings_ui::KeyAction;
        use winit::{
            event::MouseButton,
            keyboard::{KeyCode, NamedKey, PhysicalKey},
        };

        let _scope = self.assets.inputs.capabilities.enter();
        self.set_controller_status(device_name, controller_active);

        let win = presenter.window.inner_size();
        let size = [win.width, win.height];
        let mut snapped_cursor: Option<[f32; 2]> = None;
        let mut menu_click = false;

        let sync_cursor = |this: &mut Self, logical: [f32; 2]| {
            this.engine_settings_ui.pointer(Some(logical));
            this.engine_button.pointer(Some(logical));
            if let Some(px) =
                crate::gamepad::logical_to_window_pixels(logical, size, this.frame_layout)
            {
                presenter.cursor_pointer.set(Some(px));
                if this.inspecting() {
                    this.inspection_cursor(px, size);
                } else if let Some(menu) = &mut this.menu
                    && (menu.pending.is_none() || menu.desktop_quit_active())
                {
                    menu.pointer(logical);
                }
            }
        };

        if let Some(moved) = actions.cursor_moved {
            sync_cursor(self, moved);
        }

        // R3 peeks or dismisses the button hint bar on demand without changing the saved mode.
        if actions.r3_pressed {
            let ctx = self.controller_hint_context();
            self.controller_hints_tracker.toggle_peek(
                self.controller_hints_mode,
                self.controller_active,
                ctx,
                Instant::now(),
            );
        }

        // File/content notice modal: A or B dismisses.
        if self.end_failure.is_some() {
            self.camera_physical
                .set_gamepad_camera(crate::gamepad::CameraAxes::default());
            if actions.a_pressed || actions.b_pressed {
                self.end_failure = None;
                self.notice_armed = None;
            }
            return Ok((snapped_cursor, menu_click));
        }

        // View button toggles Engine Settings anywhere (matching Cmd+, / F10).
        if actions.view_pressed {
            if self.engine_settings_ui.visible() {
                self.engine_settings_ui
                    .handle_key(KeyAction::Close, &self.engine_store);
            } else if self.loading.is_none() {
                self.open_engine_settings();
            }
            self.camera_physical
                .set_gamepad_camera(crate::gamepad::CameraAxes::default());
            return Ok((snapped_cursor, menu_click));
        }

        // Engine Settings open: full native D-Pad + LB/RB + A/B navigation.
        if self.engine_settings_ui.visible() {
            self.camera_physical
                .set_gamepad_camera(crate::gamepad::CameraAxes::default());
            let mut apply = crate::engine_settings_ui::LiveApply::default();
            if actions.dpad.up {
                self.engine_settings_ui.pointer(None);
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::Up, &self.engine_store);
            } else if actions.dpad.down {
                self.engine_settings_ui.pointer(None);
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::Down, &self.engine_store);
            } else if actions.dpad.left {
                self.engine_settings_ui.pointer(None);
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::Left, &self.engine_store);
            } else if actions.dpad.right {
                self.engine_settings_ui.pointer(None);
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::Right, &self.engine_store);
            } else if actions.lb_pressed {
                self.engine_settings_ui.pointer(None);
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::PrevTab, &self.engine_store);
            } else if actions.rb_pressed {
                self.engine_settings_ui.pointer(None);
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::NextTab, &self.engine_store);
            } else if actions.b_pressed {
                apply = self
                    .engine_settings_ui
                    .handle_key(KeyAction::Close, &self.engine_store);
            } else if let Some(down) = actions.left_button {
                if self.engine_settings_ui.hovering_interactive() || !down {
                    apply = self.engine_settings_ui.mouse_left(down, &self.engine_store);
                } else if down {
                    apply = self
                        .engine_settings_ui
                        .handle_key(KeyAction::Confirm, &self.engine_store);
                }
            }
            if apply.has_live_change() {
                self.apply_engine_live(presenter, size, apply);
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Non-city screens: 3D intro flyby or Main Menu / Setup / Load.
        if !self.inspecting() {
            self.camera_physical
                .set_gamepad_camera(crate::gamepad::CameraAxes::default());
            if self.menu.is_some() {
                if let Some(down) = actions.left_button {
                    let available = self.engine_button_available();
                    match self.engine_button.mouse_left(down, available) {
                        crate::engine_settings_button::Click::Ignored => {
                            if let Some(menu) = &mut self.menu
                                && (menu.pending.is_none() || menu.desktop_quit_active())
                            {
                                menu.mouse_button_with_participant_press(down, down);
                                menu_click = menu.light_click_on_held_entry();
                            }
                        }
                        crate::engine_settings_button::Click::Taken => {}
                        crate::engine_settings_button::Click::Open => {
                            self.open_engine_settings();
                            return Ok((snapped_cursor, menu_click));
                        }
                    }
                }
                if let Some(menu) = &mut self.menu {
                    if actions.b_pressed {
                        menu.back();
                    }
                    let mut scroll = actions.scroll_steps;
                    if actions.dpad.up {
                        scroll -= 1;
                    }
                    if actions.dpad.down {
                        scroll += 1;
                    }
                    if scroll != 0 {
                        menu.scroll(scroll);
                    }
                }
            } else if actions.a_pressed || actions.b_pressed || actions.start_pressed {
                self.skip_opening(NamedKey::Enter);
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Live city gameplay!
        let allow_camera = self.inspection.as_ref().is_some_and(|view| {
            !view.auction_visible()
                && !view.options_visible()
                && !view.settings_visible()
                && !view.save_visible()
                && !view.prompts.blocks_controls()
        });
        if allow_camera {
            self.camera_physical.set_gamepad_camera(actions.camera);
        } else {
            self.camera_physical
                .set_gamepad_camera(crate::gamepad::CameraAxes::default());
        }

        // Priority 1: Quit confirmation prompt over In-Game Options.
        let quit_prompt_visible = self
            .inspection
            .as_ref()
            .is_some_and(|view| view.game_options.quit_prompt.request().is_some());
        if quit_prompt_visible {
            if let Some(down) = actions.left_button {
                if self.controller_hovering_interactive() || !down {
                    self.inspection_mouse(MouseButton::Left, down);
                } else if down {
                    self.dialog_keys.tap_controller(0);
                }
            }
            if actions.b_pressed {
                self.dialog_keys.tap_controller(1);
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Priority 2: In-Game Save / Settings / Options overlays (sit above prompts,
        // auctions, build planning, and business adjustment when opened).
        let options_overlay_visible = self.inspection.as_ref().is_some_and(|view| {
            view.save_visible() || view.settings_visible() || view.options_visible()
        });
        if options_overlay_visible {
            if let Some(down) = actions.left_button {
                let available = self.engine_button_available();
                match self.engine_button.mouse_left(down, available) {
                    crate::engine_settings_button::Click::Ignored => {
                        self.inspection_mouse(MouseButton::Left, down);
                    }
                    crate::engine_settings_button::Click::Taken => {}
                    crate::engine_settings_button::Click::Open => {
                        self.open_engine_settings();
                        return Ok((snapped_cursor, menu_click));
                    }
                }
            }
            if actions.b_pressed
                && let Some(view) = &mut self.inspection
            {
                if view.save_visible() {
                    view.save_dialog.back();
                } else if view.settings_visible() {
                    view.settings_menu.back();
                } else if view.options_visible()
                    && let Err(error) = view.close_options()
                {
                    eprintln!("[Options] {error}");
                }
            }
            let mut scroll = actions.scroll_steps;
            if actions.dpad.up {
                scroll -= 1;
            }
            if actions.dpad.down {
                scroll += 1;
            }
            if scroll != 0 {
                self.inspection_scroll(scroll);
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Priority 3: In-city modal prompt / notice dialog.
        let prompt_visible = self
            .inspection
            .as_ref()
            .is_some_and(|view| view.prompts.visible());
        if prompt_visible {
            if let Some(down) = actions.left_button {
                if self.controller_hovering_interactive() || !down {
                    self.inspection_mouse(MouseButton::Left, down);
                } else if down {
                    self.dialog_keys.tap_controller(0);
                }
            }
            if actions.b_pressed {
                self.dialog_keys.tap_controller(1);
            }
            if actions.start_pressed {
                self.inspection_keyboard(NamedKey::Escape, true, true)?;
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Priority 4: Auction panel — 1-button fast bidding (A/X/Y = Bid +/++/+++, B = Pass).
        let auction_visible = self
            .inspection
            .as_ref()
            .is_some_and(Inspection::auction_visible);
        if auction_visible {
            let hovering_auction_btn = self.controller_hovering_interactive();
            let mut auction_shortcut = None;
            if let Some(down) = actions.left_button {
                if hovering_auction_btn || !down {
                    self.inspection_mouse(MouseButton::Left, down);
                } else if down {
                    auction_shortcut = Some(0u32);
                }
            } else if actions.x_pressed {
                auction_shortcut = Some(1u32);
            } else if actions.y_pressed {
                auction_shortcut = Some(2u32);
            } else if actions.b_pressed {
                // Button indices: 0=+50, 1=+100, 2=+500, 3=Pull Out, 4=Pass.
                auction_shortcut = Some(4u32);
            }
            if let Some(btn) = auction_shortcut
                && let Some(view) = &mut self.inspection
            {
                let spectating = view.live_status.as_ref().is_some_and(|s| s.is_spectating);
                let enabled = view
                    .live_status
                    .as_ref()
                    .and_then(|s| s.auction.as_ref())
                    .is_some_and(|a| a.controls.buttons_enabled & (1 << btn) != 0);
                if enabled
                    && !crate::spectator_overlay::blocks_gameplay_mutation(spectating)
                    && let Some(sender) = &view._fresh_session
                {
                    let _ = sender.stall_send(
                        FreshRequest::AuctionButton(btn),
                        openmt2001::stall_site!("channel send"),
                    );
                    view.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    let _ = view
                        .gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick);
                }
            }
            if actions.start_pressed {
                self.inspection_keyboard(NamedKey::Escape, true, true)?;
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Priority 5: Build Planner — D-Pad 7x7 grid snapping (or Step 3 style),
        // X = Build, LB/RB = Adjust, B = Step Back / Cancel.
        let planning_open = self
            .inspection
            .as_ref()
            .is_some_and(|view| view.planning.is_some());
        if planning_open {
            let dcol = i32::from(actions.dpad.right) - i32::from(actions.dpad.left);
            let drow = i32::from(actions.dpad.down) - i32::from(actions.dpad.up);
            if dcol != 0 || drow != 0 {
                if let Some(target) = self
                    .inspection
                    .as_ref()
                    .and_then(|v| v.planning.as_ref())
                    .and_then(|p| p.grid_step_target(dcol, drow))
                {
                    sync_cursor(self, target);
                    snapped_cursor = Some(target);
                } else if dcol != 0
                    && let Some(planning) =
                        self.inspection.as_mut().and_then(|v| v.planning.as_mut())
                {
                    planning.adjust_style_with_dpad(dcol);
                }
            }
            if actions.lb_pressed || actions.rb_pressed {
                let delta = if actions.rb_pressed { 1 } else { -1 };
                if let Some(planning) = self
                    .inspection
                    .as_mut()
                    .and_then(|view| view.planning.as_mut())
                {
                    planning.adjust_with_bumpers(delta);
                }
            }
            if actions.x_pressed
                && let Some(center) = self
                    .inspection
                    .as_ref()
                    .and_then(|v| v.planning.as_ref())
                    .and_then(|p| p.accept_button_center())
            {
                sync_cursor(self, center);
                snapped_cursor = Some(center);
                self.inspection_mouse(MouseButton::Left, true);
                self.inspection_mouse(MouseButton::Left, false);
                return Ok((snapped_cursor, menu_click));
            }
            if let Some(down) = actions.left_button {
                self.inspection_mouse(MouseButton::Left, down);
            }
            if actions.b_pressed
                && let Some(planning) = self
                    .inspection
                    .as_mut()
                    .and_then(|view| view.planning.as_mut())
            {
                planning.step_back_or_cancel();
            }
            if actions.start_pressed {
                self.inspection_keyboard(NamedKey::Escape, true, true)?;
            }
            if actions.scroll_steps != 0 {
                self.inspection_scroll(actions.scroll_steps);
            }
            return Ok((snapped_cursor, menu_click));
        }

        // Priority 6: Live City, Strategic Map, Business Adjustment, and Resident View.
        if let Some(down) = actions.left_button {
            let available = self.engine_button_available();
            match self.engine_button.mouse_left(down, available) {
                crate::engine_settings_button::Click::Ignored => {
                    self.inspection_mouse(MouseButton::Left, down);
                }
                crate::engine_settings_button::Click::Taken => {}
                crate::engine_settings_button::Click::Open => {
                    self.open_engine_settings();
                    return Ok((snapped_cursor, menu_click));
                }
            }
        }

        if actions.b_pressed {
            let mut handled_overlay = false;
            if let Some(view) = &mut self.inspection {
                if let Some(adjustment) = &mut view.adjustment {
                    if adjustment.request_close() {
                        view.adjustment = None;
                    }
                    handled_overlay = true;
                } else if view.citizen.active.is_some() {
                    if let Err(error) = view.close_citizen() {
                        eprintln!("[Citizen] {error}");
                    }
                    handled_overlay = true;
                }
            }
            if !handled_overlay {
                // In the open city, B acts as right-click back/deselect.
                self.inspection_mouse(MouseButton::Right, true);
                self.inspection_mouse(MouseButton::Right, false);
            }
        }

        // X = Pause / Resume via native P key path (only outside text entry/options).
        if actions.x_pressed && !self.text_focused() {
            let _ = self.camera_physical_sample(process_frontend::PhysicalSample::Key {
                key: PhysicalKey::Code(KeyCode::KeyP),
                down: true,
                repeat: false,
            });
            let _ = self.camera_physical_sample(process_frontend::PhysicalSample::Key {
                key: PhysicalKey::Code(KeyCode::KeyP),
                down: false,
                repeat: false,
            });
        }

        // Y = Toggle Strategic City Map via native Tab key path.
        if actions.y_pressed && !self.text_focused() {
            let _ = self.camera_physical_sample(process_frontend::PhysicalSample::Key {
                key: PhysicalKey::Code(KeyCode::Tab),
                down: true,
                repeat: false,
            });
            let _ = self.camera_physical_sample(process_frontend::PhysicalSample::Key {
                key: PhysicalKey::Code(KeyCode::Tab),
                down: false,
                repeat: false,
            });
        }

        // D-Pad Left / Right steps simulation speed cleanly.
        if (actions.dpad.left || actions.dpad.right)
            && !self.text_focused()
            && let Some(view) = &self.inspection
            && !view.options_visible()
            && !view.settings_visible()
            && !view.save_visible()
            && let Some(sender) = &view._fresh_session
        {
            let action = if actions.dpad.right {
                crate::live_host::turbo_speed::Action::Faster
            } else {
                crate::live_host::turbo_speed::Action::Slower
            };
            let _ = sender.send(FreshRequest::StepSpeed {
                action,
                turbo_enabled: self.turbo_speed_enabled,
            });
        }

        // D-Pad Up/Down and scroll steps scroll active city lists/ledgers.
        let mut scroll = actions.scroll_steps;
        if actions.dpad.up {
            scroll -= 1;
        }
        if actions.dpad.down {
            scroll += 1;
        }
        if scroll != 0 {
            self.inspection_scroll(scroll);
        }

        // Start = Game Options / Pause menu (Escape).
        if actions.start_pressed {
            self.inspection_keyboard(NamedKey::Escape, true, true)?;
        }

        // Keep unused parameter quiet if no snap occurred.
        let _ = cursor_logical;
        Ok((snapped_cursor, menu_click))
    }
    /// Record a window key event in the city's physical key history and say
    /// whether a city shortcut may act on it; see `city_keys`. Called for
    /// every key event, so a key released outside a city does not stay held.
    pub fn admit_city_key(
        &mut self,
        key: winit::keyboard::NamedKey,
        pressed: bool,
        repeat: bool,
        synthetic: bool,
    ) -> bool {
        self.city_keys.admit(key, pressed, repeat, synthetic)
    }
    /// A window key event while a city is shown. `admitted` comes from
    /// `admit_city_key`: Escape acts once per physical press.
    pub fn inspection_keyboard(
        &mut self,
        key: winit::keyboard::NamedKey,
        pressed: bool,
        admitted: bool,
    ) -> Result<(), String> {
        if !admitted {
            // The result sequence's skip reads held levels, not new presses.
            if let Some(result) = self.inspection.as_mut().and_then(|v| v.result.as_mut()) {
                result.bypass.key(key, pressed);
            }
            return Ok(());
        }
        self.inspection_key(key, pressed)
    }
    pub fn inspection_key(
        &mut self,
        key: winit::keyboard::NamedKey,
        pressed: bool,
    ) -> Result<(), String> {
        self.service_camera_turns();
        let result = self.inspection_key_inner(key, pressed);
        if let Some(view) = &mut self.inspection {
            view.commit_camera();
        }
        result
    }
    pub(super) fn inspection_key_inner(
        &mut self,
        key: winit::keyboard::NamedKey,
        pressed: bool,
    ) -> Result<(), String> {
        use winit::keyboard::NamedKey;
        // Releases must retire held arrows even when a modal consumes the event.
        // Keep admitted taps until the camera callback consumes them.
        if !pressed && let Some(view) = &mut self.inspection {
            let index = match key {
                NamedKey::ArrowRight => Some(0),
                NamedKey::ArrowLeft => Some(1),
                NamedKey::ArrowDown => Some(2),
                NamedKey::ArrowUp => Some(3),
                _ => None,
            };
            if let Some(i) = index {
                view.keys[i] = false;
            }
        }
        if self.inspection.as_ref().is_some_and(|view| {
            view.result.is_some()
                || view.result_pending.is_some()
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.result_request.is_some())
        }) {
            if let Some(result) = self
                .inspection
                .as_mut()
                .and_then(|view| view.result.as_mut())
            {
                result.bypass.key(key, pressed);
            }
            return Ok(());
        }
        if self.inspection.as_ref().is_some_and(|view| {
            view.stats_requested
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.stats.is_some())
        }) {
            return Ok(());
        }
        if pressed && let Some(view) = &mut self.inspection {
            if key == NamedKey::Escape {
                view.citizen.cancel_pending();
            }
            if view.game_options.quit_prompt.request().is_some() {
                // Physical Return/Backspace edges are sampled by dialog_keys.
                return Ok(());
            }
            // The worker's pause latch, 0x8b22d8. Its status counts every
            // held reason, so it reads the same while the window has focus.
            let pause_active = view.pause_blocks_options();
            if view.save_visible() {
                match key {
                    NamedKey::Escape => {
                        escape_in_city(view, city_keys::EscapePanel::SavePage, pause_active)?;
                    }
                    NamedKey::Backspace | NamedKey::Enter => {
                        if let Some(action) = view.save_dialog.key(key) {
                            Self::submit_save_dialog_action(view, action);
                        }
                    }
                    _ => (),
                }
                return Ok(());
            }
            match city_keys::modal_key(
                key,
                // Options and its Settings page both keep UI mode 4.
                view.options_visible() || view.settings_visible(),
                view.prompts.blocks_controls(),
                pause_active,
            ) {
                // In-Game Options swallows every key; it closes through its
                // buttons (city_keys::modal_key).
                city_keys::ModalKey::Options => return Ok(()),
                // The prompt stays queued underneath, keeping its state.
                city_keys::ModalKey::OpenOptions => {
                    if view._fresh_session.is_some() {
                        view.open_options()?;
                    }
                    return Ok(());
                }
                // 0x43c8e0 keeps delivering characters to the visible editor
                // target when an ordinary notice disables pointer controls.
                city_keys::ModalKey::Consumed
                    if key == NamedKey::Backspace
                        && view.chat_panel.open
                        && view.interface_input_enabled() => {}
                // A notice's Return is the physical edge sampled by dialog_keys.
                city_keys::ModalKey::Consumed => return Ok(()),
                city_keys::ModalKey::Pass => (),
            }
            if view.chat_panel.open {
                match key {
                    // Chat stays open under Options.
                    NamedKey::Escape => {
                        escape_in_city(view, city_keys::EscapePanel::Chat, pause_active)?;
                    }
                    NamedKey::Backspace if view.interface_input_enabled() => {
                        view.chat_panel.input.pop();
                    }
                    NamedKey::Enter => {
                        let spectating = view.live_status.as_ref().is_some_and(|s| s.is_spectating);
                        if !crate::spectator_overlay::blocks_gameplay_mutation(spectating)
                            && let Some(chat) =
                                view.live_status.as_ref().and_then(|s| s.chat.as_ref())
                            && let Some((text, recipients)) = view.chat_panel.take_submission(chat)
                            && let Some(sender) = &view._fresh_session
                        {
                            // A closed channel means the session already ended.
                            let _ = sender.stall_send(
                                FreshRequest::Chat(text, recipients),
                                openmt2001::stall_site!("channel send"),
                            );
                        }
                    }
                    _ => (),
                }
                return Ok(());
            }
            if key == NamedKey::Escape && view.citizen.active.is_some() {
                escape_in_city(view, city_keys::EscapePanel::Resident, pause_active)?;
                return Ok(());
            }
            if key == NamedKey::Escape && view._fresh_session.is_some() {
                // Construction planning and Business Adjustment stay open
                // under Options, keeping their state.
                let panel = if view.planning.is_some() || view.planning_pending.is_some() {
                    city_keys::EscapePanel::Planning
                } else if view.adjustment.is_some() {
                    city_keys::EscapePanel::Adjustment
                } else {
                    city_keys::EscapePanel::None
                };
                escape_in_city(view, panel, pause_active)?;
                return Ok(());
            }
            if view
                .live_status
                .as_ref()
                .is_some_and(|status| status.tutorial_controls.all_disabled)
                && key != NamedKey::Escape
            {
                return Ok(());
            }
        }
        if pressed && matches!(key, NamedKey::F5 | NamedKey::F9) {
            let action = if key == NamedKey::F5 {
                quicksave::Action::Save
            } else {
                quicksave::Action::Load
            };
            self.handle_quicksave_key(action);
            return Ok(());
        }
        if key == NamedKey::Escape && pressed {
            if let Some(view) = &mut self.inspection
                && (view.planning.take().is_some() || view.planning_pending.take().is_some())
            {
                return Ok(());
            }
            if let Some(view) = &mut self.inspection
                && let Some(adjustment) = &mut view.adjustment
            {
                if adjustment.request_close() {
                    view.adjustment = None;
                }
                return Ok(());
            }
            self.retire_inspection();
            self.last_sample = None;
            return Ok(());
        }
        if let Some(view) = &mut self.inspection {
            if view.auction_visible()
                || view.strategic
                || view.adjustment.is_some()
                || view.planning.is_some()
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.tutorial_controls.camera_input_disabled())
            {
                return Ok(());
            }
            let index = match key {
                NamedKey::ArrowRight => Some(0),
                NamedKey::ArrowLeft => Some(1),
                NamedKey::ArrowDown => Some(2),
                NamedKey::ArrowUp => Some(3),
                _ => None,
            };
            if let Some(i) = index
                && self.process_frontend.is_none()
            {
                view.keys[i] = pressed;
                view.taps[i] |= pressed;
            }
            // Height keys remain a diagnostic host control, separate from native mouse zoom.
            if pressed && matches!(key, NamedKey::PageUp | NamedKey::PageDown) {
                view.controls.height = page_height(view.controls.height, key == NamedKey::PageUp);
            }
        }
        Ok(())
    }
    fn handle_quicksave_key(&mut self, action: quicksave::Action) {
        let menu_profile_root = self.menu.as_ref().and_then(|m| m.current_save_root());
        // The quick-save is read and checked before the live city is given up:
        // a file this game cannot restore must leave the city running.
        let inputs = &self.assets.inputs;
        if let quicksave::Outcome::StartQuickLoad { path, profile_root } = quicksave::dispatch(
            action,
            &mut self.inspection,
            menu_profile_root,
            self.loading.is_some(),
            self.pending_quicksave_load.is_some(),
            &mut self.quicksave_banner,
            Instant::now(),
            &|path| inputs.preflight_quicksave(path),
        ) {
            self.pending_quicksave_load = Some((path, Some(profile_root)));
            self.retire_inspection();
            self.last_sample = None;
        }
    }
    pub(crate) fn chat_text_focused(&self) -> bool {
        self.inspection
            .as_ref()
            .is_some_and(Inspection::chat_text_focused)
    }
    pub(crate) fn text_focused(&self) -> bool {
        self.inspection
            .as_ref()
            .is_some_and(Inspection::text_focused)
    }
    pub fn inspection_text(&mut self, text: &str) {
        if self.chat_text_focused()
            && let Some(view) = &mut self.inspection
        {
            if let Some(menu) = &self.menu {
                view.chat_panel.text(text, |candidate| {
                    menu.comparison_assets().chat_text_width(candidate)
                });
            }
            return;
        }
        if let Some(view) = &mut self.inspection
            && view.options_visible()
            && view.save_visible()
        {
            view.save_dialog.input(&self.assets.save_dialog, text);
        }
    }
    pub(crate) fn save_ui_event1(&mut self, sample: crate::desktop_quit::Sample) {
        let active = !self.focus_pending() && self.loading.is_none();
        if let Some(view) = self
            .inspection
            .as_mut()
            .filter(|view| active && view.save_visible())
            && let Some(action) = view.save_dialog.ui_event1(sample)
        {
            Self::submit_save_dialog_action(view, action);
        }
    }
    pub(super) fn submit_save_dialog_action(
        view: &mut Inspection,
        action: crate::save_dialog::Action,
    ) {
        use crate::save_dialog::Action;
        // The Options acknowledgement is still pending: the press is ignored
        // without a caption, as the original shows none here.
        if !matches!(&action, Action::Back) && !view.options_ack.ready() {
            return;
        }
        match action {
            Action::Back => (),
            Action::NewName(name) => {
                Self::submit_save_target(view, crate::save_menu::Target::NewName(name))
            }
            Action::ExistingSlot(id) => {
                Self::submit_save_target(view, crate::save_menu::Target::ExistingSlot(id))
            }
            Action::DeleteSlot(id) => {
                if view.save_delete_pending.is_some() {
                    return;
                }
                let Some(sender) = &view._fresh_session else {
                    view.save_dialog
                        .fail("Delete unavailable in this view".into());
                    return;
                };
                let (reply, result) = mpsc::channel();
                match sender.stall_send(
                    FreshRequest::DeleteSave { id, reply },
                    openmt2001::stall_site!("channel send"),
                ) {
                    Ok(()) => {
                        view.save_delete_pending = Some(result);
                        view.save_dialog.busy = true;
                    }
                    Err(_) => view
                        .save_dialog
                        .fail("Delete failed: session closed".into()),
                }
            }
        }
    }
    pub(super) fn submit_save_target(view: &mut Inspection, target: crate::save_menu::Target) {
        if let Some(error) = view.camera_producer.as_ref().and_then(|p| p.error()) {
            view.save_dialog.fail(format!("Save failed: {error}"));
            return;
        }
        if view.save_pending.is_some() || view.camera_capture_pending.is_some() {
            return;
        }
        if !view.options_ack.ready() {
            return;
        }
        if let Some(error) = view
            .live_status
            .as_ref()
            .and_then(|status| status.failure.as_ref())
        {
            view.save_dialog.busy = false;
            view.save_dialog.fail(format!("Save failed: {error}"));
            return;
        }
        if let Some(state) = &mut view.camera_ui {
            view.camera_capture_pending = Some((target, state.queue_save_capture()));
            view.save_dialog.busy = true;
            return;
        }
        Self::send_save_target(view, target, None);
    }
    pub(super) fn poll_camera_save(view: &mut Inspection) {
        let Some((_, receiver)) = &view.camera_capture_pending else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Camera capture boundary closed".into()),
        };
        let (target, _) = view.camera_capture_pending.take().unwrap();
        match result {
            Ok(capture) => Self::send_save_target(view, target, Some(capture)),
            Err(error) => {
                view.save_dialog.busy = false;
                view.save_dialog.fail(format!("Save failed: {error}"));
            }
        }
    }
    pub(super) fn send_save_target(
        view: &mut Inspection,
        target: crate::save_menu::Target,
        capture: Option<openmt2001::camera::bank::Capture>,
    ) {
        if !view.options_ack.ready() {
            view.save_dialog.busy = false;
            view.save_dialog
                .fail("Save cancelled: Options closed".into());
            return;
        }
        let Some(sender) = &view._fresh_session else {
            view.save_dialog.busy = false;
            view.save_dialog
                .fail("Save unavailable in this view".into());
            return;
        };
        let (reply, result) = mpsc::channel();
        let request = FreshRequest::SaveSelected {
            target,
            camera: view.camera,
            capture: capture.map(Box::new),
            game_mode: if view.auction.scene.is_some() { 2 } else { 1 },
            interface_mode: if view.strategic { 3 } else { 0 },
            reply,
        };
        match sender.stall_send(request, openmt2001::stall_site!("channel send")) {
            Ok(()) => {
                view.save_pending = Some(result);
                view.save_dialog.busy = true;
            }
            Err(_) => {
                view.save_dialog.busy = false;
                view.save_dialog.fail("Save failed: session closed".into());
            }
        }
    }
    pub fn inspection_cursor(&mut self, position: [f64; 2], size: [u32; 2]) {
        self.camera_physical.set_edge_pointer(
            if self.controller_active {
                None
            } else {
                Some(position)
            },
            size,
        );
        if let Some(view) = &mut self.inspection {
            if view.adjustment.is_none()
                && !view.options_visible()
                && view.auction.scene.is_none()
                && !view.prompts.blocks_controls()
                && !view.stats_requested
                && !view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.stats.is_some())
                && !view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.tutorial_controls.camera_input_disabled())
                && view.mouse_buttons[1]
                && self.process_frontend.is_none()
                && let Some(previous) = view.cursor
            {
                for i in 0..2 {
                    view.drag[i] = view.drag[i].saturating_add(
                        (position[i] - previous[i]).round().clamp(-4096., 4096.) as i32,
                    );
                }
            }
            view.cursor = Some(position);
            view.pointer = internal_pointer(position, size, self.frame_layout);
            view.chat_panel.pointer(view.pointer);
            if let Some(menu) = &self.menu {
                view.panel_pointer_feedback(menu);
            }
            view.world_pointer = if self.frame_layout.preserves_ui_aspect_over_world() {
                world_pointer(position, size, self.frame_layout)
            } else {
                None
            };
            let time_input = !view.market_share_captures_pointer()
                && !view.stats_requested
                && !view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.stats.is_some())
                && !view.options_visible()
                && view.settings_menu.page.is_none()
                && !view.prompts.blocks_controls()
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.time_display.visible);
            let time_pointer = time_input
                .then_some(view.pointer)
                .flatten()
                .map(|point| point.map(|v| v as f32 * 0.5));
            let auction_time = view
                .live_status
                .as_ref()
                .is_some_and(|status| status.auction.is_some());
            let time_hit = time_pointer
                .and_then(|point| view.time_target(&self.assets.time_panel, point, auction_time));
            if view.interface_input_enabled()
                && view
                    .time_panel
                    .graph_cursor(time_hit, time_input && view.mouse_buttons[0])
                    .is_some()
                && let Err(error) = view
                    .gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::UiLightClick)
            {
                eprintln!("Time held re-entry sound: {error}");
            }
            if let (Some(menu), Some(snapshot)) = (
                &self.menu,
                view.live_status
                    .as_ref()
                    .and_then(|status| status.stats.as_ref()),
            ) {
                let _ = view.stats_panel.pointer(
                    menu.stats_assets(),
                    view.pointer.map(|point| point.map(|v| v as f32 * 0.5)),
                    view.mouse_buttons[0],
                    snapshot,
                );
                if view.stats_panel.take_click_cue()
                    && let Err(error) = view
                        .gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick)
                {
                    eprintln!("Statistics held re-entry sound: {error}");
                }
            }
            if view.secondary_enabled()
                && matches!(
                    view.settings_menu.page,
                    Some(
                        crate::settings_menu::Page::Sound
                            | crate::settings_menu::Page::Graphics
                            | crate::settings_menu::Page::Gameplay
                    )
                )
            {
                let distance = view.settings_menu.graphics.distance;
                if view.settings_menu.drag(
                    &self.assets.settings_menu,
                    view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    &mut self.audio_levels,
                ) {
                    Self::apply_audio_levels(&self.process_frontend, self.audio_levels);
                }
                if view.settings_menu.graphics.distance != distance {
                    view.reframe_pending = true;
                }
            }
            if view.settings_visible()
                && view.settings_menu.pointer_click_cue(
                    &self.assets.settings_menu,
                    view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                )
                && let Err(error) = view
                    .gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::UiLightClick)
            {
                eprintln!("Settings held re-entry sound: {error}");
            }
            if view.options_visible()
                && !view.save_visible()
                && view.settings_menu.page.is_none()
                && view.game_options.pointer_click_cue(
                    &self.assets.game_options,
                    view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                )
                && let Err(error) = view
                    .gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::UiLightClick)
            {
                eprintln!("Options held re-entry sound: {error}");
            }
            if view.save_visible() {
                let pointer = view.pointer.map(|p| p.map(|v| v as f32 * 0.5));
                let cue = if view.save_dialog.generic_prompt().is_some() {
                    self.menu.as_ref().is_some_and(|menu| {
                        let bounds = menu.frontend_prompt_assets().frontend_dialog_buttons(2);
                        bounds.len() == 2
                            && view
                                .save_dialog
                                .prompt_click_cue(pointer, [bounds[0], bounds[1]])
                    })
                } else {
                    view.save_dialog
                        .pointer_click_cue(&self.assets.save_dialog, pointer)
                };
                if cue
                    && let Err(error) = view
                        .gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick)
                {
                    eprintln!("Save Game held re-entry sound: {error}");
                }
            }
            if view.auction_visible()
                && !view.options_visible()
                && let (Some(menu), Some(auction)) = (
                    &self.menu,
                    view.live_status
                        .as_ref()
                        .and_then(|status| status.auction.as_ref()),
                )
                && view.auction_panel.pointer_click_cue(
                    menu.auction_panel_assets(),
                    auction,
                    view.pointer
                        .filter(|_| !view.prompts.blocks_controls() && !view.stats_requested)
                        .map(|point| point.map(|v| v as f32 * 0.5)),
                )
                && let Err(error) = view
                    .gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::UiLightClick)
            {
                eprintln!("Auction held re-entry sound: {error}");
            }
            if let Some(planning) = &mut view.planning {
                let occupied = view.live_status.as_ref().is_some_and(|status| {
                    status.event_list_visible && view.auction.scene.is_none()
                }) && self.menu.as_ref().is_some_and(|menu| {
                    view.pointer.is_some_and(|point| {
                        menu.event_list_assets()
                            .contains(point.map(|v| v as f32 * 0.5))
                    })
                });
                planning.pointer(view.pointer.filter(|_| !occupied));
                if planning.pointer_click_cue()
                    && let Err(error) = view
                        .gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick)
                {
                    eprintln!("Planning held re-entry sound: {error}");
                }
            }
        }
        self.sample_city_click(None);
        if let Err(error) = self.navigator_pointer_pass()
            && let Some(view) = &mut self.inspection
        {
            view.save_dialog.fail(error);
        }
    }
    pub fn inspection_scroll(&mut self, delta: i32) {
        // 0x4ba580 gates traversal; 0x43c8e0 services buttons before wheel.
        // The button levels survive panel consumption of camera mouse state.
        if self.inspection.as_ref().is_some_and(|view| {
            !view.interface_input_enabled() || view.city_click.held || view.toolbar_right_held
        }) {
            return;
        }
        if let Some(view) = &mut self.inspection
            && view.save_visible()
        {
            view.save_dialog.scroll(&self.assets.save_dialog, delta);
            return;
        }
        if self.inspection.as_ref().is_some_and(|view| {
            view.options_visible() || view.settings_visible() || view.chat_panel.open
        }) {
            return;
        }
        if self.inspection.as_ref().is_some_and(|view| {
            view.stats_requested
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.stats.is_some())
        }) {
            return;
        }
        if let Some(view) = &mut self.inspection
            && view.auction.scene.is_none()
            && (view.prompts.blocks_controls()
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.tutorial_controls.all_disabled))
            && let Some(planning) = &mut view.planning
        {
            let occupied = view.prompts.input_captured()
                || self.menu.as_ref().is_some_and(|menu| {
                    view.pointer.is_some_and(|point| {
                        let point = point.map(|v| v as f32 * 0.5);
                        view.prompts.request().is_some()
                            && menu.prompt_assets().input_occupied(
                                point,
                                view.live_status.as_ref().map_or([0.; 2], |status| {
                                    status.tutorial_interaction.prompt_offset()
                                }),
                            )
                            || view.live_status.as_ref().is_some_and(|status| {
                                status.event_list_visible
                                    && menu.event_list_assets().contains(point)
                            })
                    })
                });
            planning.pointer(view.pointer.filter(|_| !occupied));
            let enabled = view
                .live_status
                .as_ref()
                .is_some_and(|status| status.tutorial_enabled_controls.contains(&87));
            planning.scroll_input(delta, true, enabled);
            return;
        }
        if self
            .inspection
            .as_ref()
            .is_some_and(|v| v.auction.scene.is_some() || v.prompts.blocks_controls())
        {
            return;
        }
        if self.inspection.as_ref().is_some_and(|view| {
            view.live_status
                .as_ref()
                .is_some_and(|status| status.tutorial_controls.all_disabled)
        }) {
            return;
        }
        if let Some(view) = &mut self.inspection
            && resident_report_wheel(view, delta)
        {
            return;
        }

        if let (Some(view), Some(menu)) = (&mut self.inspection, &self.menu)
            && management::wheel(view, menu.business_assets(), delta.saturating_neg())
        {
            return;
        }
        if let Some(view) = &mut self.inspection
            && let Some(planning) = &mut view.planning
        {
            planning.input_scroll(
                view.pointer,
                [view.mouse_buttons[0], view.toolbar_right_held],
                delta.saturating_neg(),
            );
            return;
        }
        if let Some(view) = &mut self.inspection
            && !view.strategic
            && view.main_panel_visible()
            && view.main_body_active()
            && view.over_details()
            && view.utility_report.details
            && let Some(category) = view.utility_category(&self.assets.selection.blocks)
            && let Some(report) = &view.block_information
            && report.categories[category].is_some()
            && let Some(menu) = &self.menu
        {
            view.utility_report.scroll = (view.utility_report.scroll as i64 - i64::from(delta))
                .clamp(
                    0,
                    report.land_rent[category]
                        .len()
                        .saturating_sub(menu.locator_assets().land_rent_visible_rows())
                        as i64,
                ) as usize;
            view.utility_report.dirty = true;
            return;
        }
        if let (Some(view), Some(menu)) = (&mut self.inspection, &self.menu)
            && view.strategic
            && view.adjustment.is_none()
            && !view.options_visible()
            && view.planning.is_none()
            && let Some(locator) = &mut view.locator
        {
            locator_input::Route {
                locator,
                assets: menu.locator_assets(),
                point: view.pointer,
                enabled: view
                    .ui_graph
                    .as_ref()
                    .is_none_or(|graph| graph.input(camera_live::ui_graph::PanelId::C)),
                right_held: view.mouse_buttons[1],
            }
            .wheel(delta);
            return;
        }
        // Opt-in modern camera smooth wheel zoom over the 3D city view when no
        // UI panel or scrollable list consumed the wheel event.
        if self.camera_physical.modern_camera()
            && !self.engine_settings_ui.visible()
            && let Some(view) = &self.inspection
            && !view.strategic
            && !view.modern_camera_blocked()
        {
            self.camera_physical.wheel_zoom(delta);
        }
    }
    pub fn inspection_mouse(&mut self, button: winit::event::MouseButton, pressed: bool) {
        self.service_camera_turns();
        if button == winit::event::MouseButton::Left {
            self.sample_city_click(Some(pressed));
        }
        self.inspection_mouse_inner(button, pressed);
        if let Err(error) = self.navigator_pointer_pass()
            && let Some(view) = &mut self.inspection
        {
            view.save_dialog.fail(error);
        }
        if let Some(view) = &mut self.inspection {
            view.commit_camera();
        }
    }
    pub(super) fn inspection_mouse_inner(
        &mut self,
        button: winit::event::MouseButton,
        pressed: bool,
    ) {
        if let Some(view) = &mut self.inspection {
            if button == winit::event::MouseButton::Left && !pressed {
                // A held amount arrow repeats wherever the pointer goes, so
                // end it here even if another panel takes this release.
                view.utility_report.end_amount_repeat();
                if let Some(adjustment) = &mut view.adjustment {
                    adjustment.end_edit_repeat();
                }
                // Release retained indicators before another control can consume the edge.
                let report_captured = view.utility_report.report_scroll.pressed.is_some();
                if report_captured {
                    view.utility_report.mouse(false);
                    view.double_click.clear();
                }
                if view.navigator_pressed
                    && let Err(error) = view.release_navigator_pointer(
                        self.assets.navigator.bounds,
                        &self.assets.selection.blocks,
                    )
                {
                    view.save_dialog.fail(error);
                }
                let navigator_captured =
                    navigator_input::button(&mut view.navigator_pressed, false, false);
                if report_captured || navigator_captured {
                    view.mouse_buttons[0] = false;
                    return;
                }
            }
            if view
                .live_status
                .as_ref()
                .is_some_and(|s| s.result_review.is_some())
            {
                if let Some(menu) = &self.menu {
                    view.statistics_mouse(menu.stats_assets(), button, pressed);
                }
                return;
            }

            // Capture both edges BEFORE stats/save/settings/prompt/card/auction
            // returns. Do not move the camera dispatcher's late Right assignment.
            view.track_panel_right_button(button, pressed);
            // The result sequence replaces city input; 4b1980 tests both
            // buttons as cut-scene bypass input.
            if view.result.is_some()
                || view.result_pending.is_some()
                || view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.result_request.is_some())
            {
                if let Some(result) = &mut view.result {
                    result.bypass.button(button, pressed);
                }
                return;
            }
            // 0x4ba580 suspends the interface traversal while player-paused.
            // Keep the outer refresh and the independent resume-key path alive.
            // The world pick is not part of that traversal: 0x4ba580 still
            // hands a picked block, building or resident to 0x4c3a20.
            if !view.interface_input_enabled() {
                view.mouse_buttons = [false; 2];
                view.drag = [0; 2];
                view.paused_mouse(
                    &self.assets.selection,
                    &self.camera_physical,
                    &self.assets.time_panel,
                    self.menu.as_ref(),
                    button,
                    pressed,
                );
                return;
            }
            // Mode4 captures input before any primary-group hit test, including
            // the installed navigator path and its staged GUI input owner.
            if let Some(menu) = &self.menu
                && view.statistics_mouse(menu.stats_assets(), button, pressed)
            {
                return;
            }
            if view.city_layers().statistics {
                return;
            }

            // 0x43c8e0: the open panel owns the left button only while the
            // pointer is inside its frame (or a press it took is waiting for
            // its release). Everything else, and the right button, reaches
            // the city and the other panels as usual.
            if let Some(menu) = &self.menu {
                // The cached hit follows the pointer, a right release and a
                // newly opened panel only when refreshed, so refresh it here.
                view.market_share_pointer_feedback(menu);
            }
            let vote_open = view
                .live_status
                .as_ref()
                .is_some_and(|s| s.market_share.is_some());
            // A release is the panel's own when its press was (even off the
            // frame); a release inside the frame of a press made elsewhere is not.
            let vote_edge = button == winit::event::MouseButton::Left
                && vote_open
                && !view.prompts.blocks_controls()
                && ((pressed && view.market_share_captures_pointer())
                    || (!pressed && view.market_share_panel.holds_press()));
            if button == winit::event::MouseButton::Left && vote_open && pressed && !vote_edge {
                // A new press elsewhere ends any interrupted confirm click.
                view.market_share_panel.abandon_press();
            }
            if vote_edge && let Some(menu) = &self.menu {
                if view.market_share_mouse(menu.market_share_assets(), pressed)
                    && let Some(sender) = &view._fresh_session
                {
                    let _ = sender.stall_send(
                        FreshRequest::DismissMarketShare,
                        openmt2001::stall_site!("channel send"),
                    );
                    view.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                }
                view.mouse_buttons[0] = pressed;
                view.time_panel.cancel_input();
                view.time_pressed = None;
                view.auction_panel.cancel_press();
                return;
            }
            if view.ui_graph.is_some() && button == winit::event::MouseButton::Left {
                //Read the SAME staged GUI owner; physical/display state
                //cannot overwrite old current/prior GUI cells before poll.
                let hit = camera_live::upper_f::panel_hit(view);
                let rejected=match hit{
                    Ok(false)=>None,
                    Ok(true)=>Some("F original parent/group button transaction is unjoined; legacy Board/release-camera path rejected".to_owned()),
                    Err(error)=>Some(error),
                };
                if let Some(error) = rejected {
                    if let Some(state) = &mut view.camera_ui {
                        state.reject_upper_input(error);
                    }
                    return;
                }
            }
            let side_policy = self
                .menu
                .as_ref()
                .and_then(|menu| view.toolbar_policy(menu, &self.assets.selection.blocks, true));
            view.toolbar_input.update(
                side_policy,
                view.toolbar_bounds,
                view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
            );
            if view.settings_visible()
                || view.options_visible()
                || view.prompts.blocks_controls() && !view.options_button_pressed()
            {
                view.time_panel.cancel_input();
                view.time_pressed = None;
            }
            if view.game_options.quit_prompt.request().is_some() {
                if button == winit::event::MouseButton::Left
                    && let Some(menu) = &self.menu
                {
                    view.game_options.quit_prompt.cursor(
                        view.pointer
                            .map(|p| p.map(|v| v as f32 * 0.5))
                            .unwrap_or([-1.; 2]),
                    );
                    view.game_options.quit_prompt.dialog_mouse(
                        pressed,
                        &menu.frontend_prompt_assets().frontend_dialog_buttons(2),
                    );
                }
                return;
            }
            if view.save_visible() {
                if view.toolbar_right_held {
                    view.save_dialog.cancel_pointer();
                    return;
                }
                if button == winit::event::MouseButton::Left {
                    let pointer = view.pointer.map(|p| p.map(|v| v as f32 * 0.5));
                    let action = if view.save_dialog.generic_prompt().is_some() {
                        self.menu.as_ref().and_then(|menu| {
                            let bounds = menu.frontend_prompt_assets().frontend_dialog_buttons(2);
                            (bounds.len() == 2)
                                .then(|| {
                                    view.save_dialog.mouse_generic(
                                        pointer,
                                        pressed,
                                        [bounds[0], bounds[1]],
                                    )
                                })
                                .flatten()
                        })
                    } else {
                        view.save_dialog
                            .mouse(&self.assets.save_dialog, pointer, pressed)
                    };
                    if let Some(action) = action {
                        Self::submit_save_dialog_action(view, action);
                    }
                    let cue = if view.save_dialog.generic_prompt().is_some() {
                        self.menu.as_ref().is_some_and(|menu| {
                            let bounds = menu.frontend_prompt_assets().frontend_dialog_buttons(2);
                            bounds.len() == 2
                                && view
                                    .save_dialog
                                    .prompt_click_cue(pointer, [bounds[0], bounds[1]])
                        })
                    } else {
                        view.save_dialog
                            .pointer_click_cue(&self.assets.save_dialog, pointer)
                    };
                    if cue
                        && let Err(error) = view
                            .gameplay_sound_player
                            .apply(crate::gameplay_sound::Operation::UiLightClick)
                    {
                        eprintln!("Save Game button press sound: {error}");
                    }
                }
                return;
            }
            if view.settings_visible() {
                if button == winit::event::MouseButton::Left {
                    let pointer = view.pointer.map(|p| p.map(|v| v as f32 * 0.5));
                    let distance = view.settings_menu.graphics.distance;
                    if view.settings_menu.mouse(
                        &self.assets.settings_menu,
                        pointer,
                        pressed,
                        &mut self.audio_levels,
                    ) {
                        Self::apply_audio_levels(&self.process_frontend, self.audio_levels);
                    }
                    if view.settings_menu.graphics.distance != distance {
                        view.reframe_pending = true;
                    }
                    if view
                        .settings_menu
                        .pointer_click_cue(&self.assets.settings_menu, pointer)
                        && let Err(error) = view
                            .gameplay_sound_player
                            .apply(crate::gameplay_sound::Operation::UiLightClick)
                    {
                        eprintln!("Settings button press sound: {error}");
                    }
                }
                return;
            }
            if view.options_visible() {
                if button == winit::event::MouseButton::Left {
                    let pointer = view.pointer.map(|p| p.map(|v| v as f32 * 0.5));
                    let activation =
                        view.game_options
                            .mouse(&self.assets.game_options, pointer, pressed);
                    if view
                        .game_options
                        .pointer_click_cue(&self.assets.game_options, pointer)
                        && let Err(error) = view
                            .gameplay_sound_player
                            .apply(crate::gameplay_sound::Operation::UiLightClick)
                    {
                        eprintln!("Options button press sound: {error}");
                    }
                    if !pressed {
                        match activation {
                            Some(crate::game_options::Button::Continue) => {
                                if let Err(error) = view.close_options() {
                                    eprintln!("[Options] {error}");
                                }
                            }
                            // The menu action retained the city and opened
                            // its abandonment prompt. Its reply owns teardown.
                            Some(crate::game_options::Button::Quit) => {}
                            Some(crate::game_options::Button::Settings) => {
                                view.settings_menu.open_in_game();
                            }
                            Some(crate::game_options::Button::Save)
                                if view.save_pending.is_none() && view.options_ack.ready() =>
                            {
                                if let Some(root) = view.save_profile_root.as_deref() {
                                    view.save_dialog.open(root);
                                } else {
                                    eprintln!("[Options] Save has no profile root in this view");
                                }
                            }
                            _ => {}
                        }
                    }
                }
                return;
            }
            if view.chat_panel.open && !view.prompts.blocks_controls() {
                // 0x41a920 leaves comparison portraits enabled while chat owns
                // the other primary controls; do not dispatch its mode buttons.
                if button == winit::event::MouseButton::Left
                    && !view.toolbar_right_held
                    && view.statistics_visible()
                    && let (Some(menu), Some(comparison), Some(chat)) = (
                        &self.menu,
                        &mut view.comparison,
                        view.live_status.as_ref().and_then(|s| s.chat.as_ref()),
                    )
                    && let Some(player) = panel_admission::comparison_mouse(
                        comparison,
                        menu.comparison_assets(),
                        view.pointer,
                        view.toolbar_right_held,
                        pressed,
                        true,
                        view.live_status.as_ref(),
                    )
                    .1
                {
                    view.chat_panel.select_player(player, chat);
                }
                if button == winit::event::MouseButton::Left
                    && let (Some(menu), Some(chat)) = (
                        &self.menu,
                        view.live_status.as_ref().and_then(|s| s.chat.as_ref()),
                    )
                {
                    view.chat_panel.mouse(
                        view.pointer,
                        pressed,
                        menu.comparison_assets().chat_layout(),
                        chat,
                    );
                }
                view.mouse_buttons = [false; 2];
                view.double_click.clear();
                return;
            }
            let event_list_occupied =
                view.live_status.as_ref().is_some_and(|status| {
                    status.event_list_visible && view.auction.scene.is_none()
                }) && self.menu.as_ref().is_some_and(|menu| {
                    view.pointer.is_some_and(|point| {
                        menu.event_list_assets()
                            .contains(point.map(|v| v as f32 * 0.5))
                    })
                });
            // Original tutorials enable selected controls while a prompt stays
            // open. Preserve a captured planning press through its release.
            if let Some(planning) = &mut view.planning {
                planning.pointer(view.pointer.filter(|_| !event_list_occupied));
            }
            let prompt_input_occupied = view.prompts.request().is_some()
                && (view.prompts.input_captured()
                    || self.menu.as_ref().is_some_and(|menu| {
                        view.pointer.is_some_and(|pointer| {
                            menu.prompt_assets().input_occupied(
                                pointer.map(|value| value as f32 * 0.5),
                                view.live_status.as_ref().map_or([0.; 2], |status| {
                                    status.tutorial_interaction.prompt_offset()
                                }),
                            )
                        })
                    }));
            let tutorial_planning_hit = button == winit::event::MouseButton::Left
                && !prompt_input_occupied
                && view.planning.as_ref().is_some_and(|planning| {
                    planning.tutorial_control_pressed()
                        || planning.tutorial_drag_at()
                            && view.selected.is_some_and(|hit| hit.building.is_none())
                        || planning.tutorial_input_control_at().is_some_and(|id| {
                            view.live_status.as_ref().is_some_and(|status| {
                                status.tutorial_enabled_controls.contains(&id)
                            })
                        })
                });
            let tutorial_auction_hit = button == winit::event::MouseButton::Left
                && view.auction.scene.is_some()
                && (view.auction_panel.tutorial_control_pressed()
                    || !prompt_input_occupied
                        && self.menu.as_ref().is_some_and(|menu| {
                            view.live_status.as_ref().is_some_and(|status| {
                                status.auction.as_ref().is_some_and(|auction| {
                                    view.auction_panel
                                        .tutorial_control_at(
                                            menu.auction_panel_assets(),
                                            view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                                            auction,
                                        )
                                        .is_some_and(|id| {
                                            status.tutorial_enabled_controls.contains(&id)
                                        })
                                })
                            })
                        }));
            let tutorial_locator_hit =
                button == winit::event::MouseButton::Left
                    && view.strategic
                    && self.menu.as_ref().zip(view.locator.as_ref()).is_some_and(
                        |(menu, locator)| {
                            locator
                                .tutorial_control_at(menu.locator_assets(), view.pointer)
                                .is_some_and(|id| {
                                    view.live_status.as_ref().is_some_and(|status| {
                                        status.tutorial_enabled_controls.contains(&id)
                                    })
                                })
                                || locator.tutorial_control_pressed()
                        },
                    );
            let tutorial_side_hit = button == winit::event::MouseButton::Left
                && self.menu.as_ref().is_some_and(|menu| {
                    view.toolbar_target(menu, &self.assets.selection.blocks)
                        .is_some()
                        || view.toolbar_input.captured()
                });
            let tutorial_property_hit = tutorial_side_hit
                || button == winit::event::MouseButton::Left
                    && !view.strategic
                    && view.main_panel_visible()
                    && view.main_body_active()
                    && self
                        .menu
                        .as_ref()
                        .zip(view.block_information.as_ref())
                        .zip(view.utility_category(&self.assets.selection.blocks))
                        .is_some_and(|((menu, report), category)| {
                            (if view
                                .ordinary_toolbar_category(&self.assets.selection.blocks)
                                .is_some()
                            {
                                menu.locator_assets().ordinary_body_tutorial_at(
                                    &view.utility_report,
                                    view.pointer,
                                    report,
                                    category,
                                )
                            } else {
                                menu.locator_assets().property_tutorial_control_at(
                                    &view.utility_report,
                                    view.pointer,
                                    report,
                                    category,
                                )
                            })
                            .is_some_and(|id| {
                                view.live_status.as_ref().is_some_and(|status| {
                                    status.tutorial_enabled_controls.contains(&id)
                                })
                            }) || view.utility_report.tutorial_control_pressed()
                        });
            let tutorial_business_hit = button == winit::event::MouseButton::Left
                && self.menu.as_ref().is_some_and(|menu| {
                    let id = if let Some(adjustment) = &mut view.adjustment {
                        adjustment.tutorial_control_at(menu.adjustment_assets(), view.pointer)
                    } else if !view.strategic
                        && view.main_panel_visible()
                        && view.main_body_active()
                        && view.operations.building.is_some()
                    {
                        view.operations.tutorial_control_at(
                            menu.business_assets(),
                            view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                        )
                    } else {
                        None
                    };
                    !prompt_input_occupied
                        && id.is_some_and(|id| {
                            view.live_status.as_ref().is_some_and(|status| {
                                status.tutorial_enabled_controls.contains(&id)
                            })
                        })
                        || view
                            .adjustment
                            .as_ref()
                            .is_some_and(|a| a.tutorial_control_pressed())
                        || view.operations.tutorial_control_pressed()
                });
            let tutorial_navigator_hit = button == winit::event::MouseButton::Left
                && !prompt_input_occupied
                && view.over_navigator()
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.tutorial_enabled_controls.contains(&103));
            // The clock's Options button stays live over a prompt and with
            // the tutorial's controls disabled: in the original it opens In-Game
            // Options over Tutorial 1's first prompt.
            let options_button = button == winit::event::MouseButton::Left
                && !prompt_input_occupied
                && view.options_button_input(&self.assets.time_panel);
            if city_ui::prompt_captures(&view.prompts, prompt_input_occupied)
                && !options_button
                && !tutorial_locator_hit
                && !tutorial_property_hit
                && !tutorial_planning_hit
                && !tutorial_business_hit
                && !tutorial_auction_hit
                && !tutorial_navigator_hit
            {
                if let Some(menu) = &self.menu {
                    view.prompt_mouse(menu.prompt_assets(), button, pressed);
                }
                return;
            }
            let tutorial_go_to_block_hit = button == winit::event::MouseButton::Left
                && !view.toolbar_right_held
                && view.main_panel_visible()
                && view.main_body_active()
                && !view.strategic
                && view.selected.is_some_and(|hit| hit.building.is_some())
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.tutorial_enabled_controls.contains(&14))
                && self.menu.as_ref().is_some_and(|menu| {
                    view.pointer.is_some_and(|point| {
                        menu.business_assets()
                            .go_to_block_contains(point.map(|value| value as f32 * 0.5))
                    })
                });
            let tutorial_control_hit = view.live_status.as_ref().is_some_and(|status| {
                status.tutorial_enabled_controls.contains(&103) && view.over_navigator()
                    || status.tutorial_enabled_controls.contains(&73) && view.over_navigation()
                    || status.tutorial_interaction.has_pick_gate() && view.scene_pointer().is_some()
                    || self
                        .menu
                        .as_ref()
                        .is_some_and(|menu| view.comparison_tutorial_hit(menu.comparison_assets()))
            }) || tutorial_go_to_block_hit
                || view.tutorial_go_to_block_pressed
                || tutorial_locator_hit
                || tutorial_property_hit
                || tutorial_planning_hit
                || tutorial_business_hit
                || tutorial_auction_hit;
            if view
                .live_status
                .as_ref()
                .is_some_and(|status| status.tutorial_controls.all_disabled)
                && !tutorial_control_hit
                && !options_button
            {
                view.mouse_buttons = [false; 2];
                view.drag = [0; 2];
                return;
            }
            if button == winit::event::MouseButton::Left
                && (tutorial_go_to_block_hit || view.tutorial_go_to_block_pressed)
            {
                if pressed {
                    view.tutorial_go_to_block_pressed = tutorial_go_to_block_hit;
                } else {
                    let activate = view.tutorial_go_to_block_pressed && tutorial_go_to_block_hit;
                    view.tutorial_go_to_block_pressed = false;
                    if activate {
                        view.focus_parent_block(&self.assets.selection);
                    }
                }
                view.mouse_buttons[0] = false;
                view.double_click.clear();
                return;
            }
            if let Some(menu) = &self.menu
                && view.card_mouse(menu.card_assets(), button, pressed)
            {
                return;
            }
            if button == winit::event::MouseButton::Left
                && view._fresh_session.is_some()
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.time_display.visible)
                && let Some(pointer) = view.pointer.map(|p| p.map(|v| v as f32 * 0.5))
            {
                let auction = view
                    .live_status
                    .as_ref()
                    .is_some_and(|status| status.auction.is_some());
                let hit = view.time_target(&self.assets.time_panel, pointer, auction);
                if view.time_occupied(&self.assets.time_panel, pointer, auction)
                    || view.time_pressed.is_some()
                {
                    view.time_mouse(hit, pressed);
                    view.mouse_buttons = [false; 2];
                    view.drag = [0; 2];
                    return;
                }
            }
            if view.auction_visible() {
                if button == winit::event::MouseButton::Left
                    && let (Some(menu), Some(auction)) = (
                        &self.menu,
                        view.live_status.as_ref().and_then(|s| s.auction.as_ref()),
                    )
                {
                    let pointer = view
                        .pointer
                        .filter(|_| !prompt_input_occupied)
                        .map(|point| point.map(|v| v as f32 * 0.5));
                    let activation = panel_admission::auction_mouse(
                        &mut view.auction_panel,
                        menu.auction_panel_assets(),
                        auction,
                        pointer,
                        view.toolbar_right_held,
                        pressed,
                    );
                    if view.auction_panel.pointer_click_cue(
                        menu.auction_panel_assets(),
                        auction,
                        pointer,
                    ) && let Err(error) = view
                        .gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick)
                    {
                        eprintln!("Auction button press sound: {error}");
                    }
                    let spectating = view.live_status.as_ref().is_some_and(|s| s.is_spectating);
                    if !crate::spectator_overlay::blocks_gameplay_mutation(spectating)
                        && let (Some(button), Some(sender)) = (activation, &view._fresh_session)
                    {
                        let _ = sender.stall_send(
                            FreshRequest::AuctionButton(button),
                            openmt2001::stall_site!("channel send"),
                        );
                        view.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    }
                }
                return;
            }
            // 0x420a70 hit-tests the active notice rows in City View too: only
            // their drawing stops in mode 3, so a click on a hidden row still
            // leaves City View for that notice's block.
            if button == winit::event::MouseButton::Left
                && let Some(block) = view.live_status.as_ref().and_then(|status| {
                    super::notice_click_block(
                        &status.notices,
                        view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                        &self.assets.selection.blocks,
                    )
                })
            {
                if pressed && let Some(index) = block {
                    view.planning = None;
                    view.planning_pending = None;
                    view.focus_category(index, &self.assets.selection);
                }
                view.mouse_buttons = [false; 2];
                view.double_click.clear();
                return;
            }
            if let Some(planning) = &mut view.planning {
                planning.pointer(view.pointer.filter(|_| !event_list_occupied));
                if panel_admission::planning_mouse(
                    planning,
                    view.pointer.filter(|_| !event_list_occupied),
                    view.toolbar_right_held,
                    button,
                    pressed,
                ) {
                    let control = planning.take_tutorial_control();
                    if planning.take_placement_request() {
                        let (reply, receiver) = mpsc::channel();
                        if view._fresh_session.as_ref().is_some_and(|sender| {
                            sender
                                .stall_send(
                                    FreshRequest::BuildDrag {
                                        category: planning.context.category,
                                        reply,
                                    },
                                    openmt2001::stall_site!("channel send"),
                                )
                                .is_ok()
                        }) {
                            planning.placement_pending = Some(receiver);
                        } else {
                            planning.fail("Build placement session disconnected".into());
                            planning.dirty = true;
                        }
                    }
                    if planning.pointer_click_cue()
                        && let Err(error) = view
                            .gameplay_sound_player
                            .apply(crate::gameplay_sound::Operation::UiLightClick)
                    {
                        eprintln!("Planning button press sound: {error}");
                    }
                    if let Some(id) = control {
                        view.send_tutorial_control(id);
                    }
                }
                return;
            }
            if view.planning_pending.is_some() {
                return;
            }
            if button == winit::event::MouseButton::Left
                && let Some(menu) = &self.menu
            {
                let (consumed, category) = view.auction_notice.mouse(
                    menu.auction_notice_assets(),
                    view.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    pressed,
                );
                if consumed {
                    if let Some(category) = category
                        && let Some(category) = self
                            .assets
                            .selection
                            .blocks
                            .iter()
                            .position(|block| block.id == category as usize)
                    {
                        view.focus_category(category, &self.assets.selection);
                    }
                    view.mouse_buttons = [false; 2];
                    view.double_click.clear();
                    return;
                }
            }
            if view.citizen.active.is_some() {
                let point = view.pointer.filter(|_| {
                    view.main_panel_visible()
                        && view.main_body_active()
                        && !view.strategic
                        && !view.toolbar_right_held
                });
                // Only the link owns its gesture. scene_pointer excludes the
                // report body from world picking; sibling controls keep input.
                let (consumed, link) = view.citizen.link_mouse(
                    button,
                    point.map(|p| p.map(|v| v as f32 * 0.5)),
                    pressed,
                );
                if let Some(link) = link
                    && let Some(hit) = super::citizen::link_hit(
                        &link,
                        &self.assets.selection.blocks,
                        &view.scene.inspection_buildings,
                    )
                    && let Err(error) = view.queue_actor_camera(
                        hit,
                        &self.assets.selection,
                        camera_producer::ActorOrigin::Hyperlink,
                        None,
                        false,
                    )
                {
                    view.save_dialog.fail(error);
                }
                if consumed {
                    view.mouse_buttons[0] = false;
                    view.double_click.clear();
                    return;
                }
            }
            if let Some(menu) = &self.menu
                && let Some((policy, consumed, action)) = view.ordinary_toolbar_mouse(
                    menu,
                    &self.assets.selection.blocks,
                    button,
                    pressed,
                )
            {
                if view.toolbar_input.take_click_cue()
                    && let Err(error) = view
                        .gameplay_sound_player
                        .apply(crate::gameplay_sound::Operation::UiLightClick)
                {
                    eprintln!("Toolbar button press sound: {error}");
                }
                if let Some(action) = action {
                    use crate::locator::toolbar_collapse::Action;
                    // Original Info/lease reveal BEFORE dispatching their modes.
                    action.reveal(&mut view.details_visible);
                    view.utility_report.select(Some(policy.category));
                    match action {
                        Action::Info => {
                            view.utility_report.close_property_offer();
                            view.utility_report.close_property_rights();
                            view.send_tutorial_control(9);
                        }
                        Action::Lease => {
                            if !view.utility_report.property_offer_open() {
                                view.utility_report.open_property_offer(policy.category);
                            }
                            view.send_tutorial_control(10);
                        }
                        Action::Build => view.begin_toolbar_planning(policy.category),
                    }
                    view.title_state = None;
                    view.utility_report.dirty = true;
                }
                if consumed {
                    view.mouse_buttons[0] = false;
                    view.double_click.clear();
                    return;
                }
            }
            if !view.strategic
                && view.main_panel_visible()
                && view.main_body_active()
                && view._fresh_session.is_some()
                && view
                    .ordinary_toolbar_category(&self.assets.selection.blocks)
                    .is_none()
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
                && let Some(menu) = &self.menu
            {
                let [l, t, r, b] = menu.planning_assets().entry_bounds;
                let over = view.pointer.is_some_and(|p| {
                    let [x, y] = p.map(|v| v as f32 * 0.5);
                    x >= l && x <= r && y >= t && y <= b
                });
                if button == winit::event::MouseButton::Left && (over || view.planning_pressed) {
                    if pressed {
                        view.planning_pressed = over;
                    } else {
                        let activate = view.planning_pressed && over;
                        view.planning_pressed = false;
                        if activate {
                            let category =
                                self.assets.selection.blocks[view.selected.unwrap().category].id;
                            let (reply, result) = mpsc::channel();
                            if view
                                ._fresh_session
                                .as_ref()
                                .unwrap()
                                .stall_send(
                                    FreshRequest::Planning { category, reply },
                                    openmt2001::stall_site!("channel send"),
                                )
                                .is_ok()
                            {
                                view.planning_pending = Some(result);
                                view.send_tutorial_control(11);
                            }
                        }
                    }
                    view.mouse_buttons = [false; 2];
                    view.double_click.clear();
                    return;
                }
            }
            if let Some(menu) = &self.menu
                && management::mouse(view, menu.business_assets(), button, pressed)
            {
                return;
            }
            if let Some(adjustment) = &mut view.adjustment
                && (adjustment.captured() || view.pointer.is_some_and(|p| adjustment.contains(p)))
            {
                if button == winit::event::MouseButton::Left
                    && pressed
                    && let Ok(counter) = self.assets.process_runtime.count822d38()
                {
                    adjustment.ui_tick = counter;
                }
                if let Some(menu) = &self.menu {
                    adjustment.pointer(menu.adjustment_assets(), view.pointer);
                }
                let close = button == winit::event::MouseButton::Left && adjustment.mouse(pressed);
                let requested = adjustment.requested_building.take();
                let tutorial_control = adjustment.take_tutorial_control();
                if close {
                    view.adjustment = None;
                } else if let Some(building) = requested
                    && let Some(menu) = &self.menu
                {
                    match menu
                        .adjustment_assets()
                        .navigate(&view.scene, adjustment, building)
                    {
                        Ok(panel) => {
                            let b = &view.scene.inspection_buildings[building];
                            let Some(hit) = inspection_hit(
                                &self.assets.selection.blocks,
                                b.category,
                                Some(building),
                            ) else {
                                return;
                            };
                            if view.camera_producer.is_some() {
                                if let Err(error) = view.queue_actor_camera(
                                    hit,
                                    &self.assets.selection,
                                    camera_producer::ActorOrigin::Adjustment,
                                    Some(panel),
                                    false,
                                ) {
                                    view.save_dialog.fail(error);
                                }
                                if let Some(id) = tutorial_control {
                                    view.send_tutorial_control(id);
                                }
                                return;
                            }
                            view.adjustment = Some(panel);
                            view.selected = Some(hit);
                            if let Some((controls, angle)) = crate::navigation::building_entry(
                                self.assets.selection.blocks[hit.category].center,
                                [b.translation[0], b.translation[2]],
                                b.camera_entrance,
                                b.kind == 2,
                                view.controls.angle,
                                view.building_angle,
                            ) {
                                view.controls = controls;
                                view.building_angle = angle;
                                view.building_camera = true;
                            } else {
                                view.building_camera = false;
                                view.controls.center = self.assets.selection.center(hit.category);
                                view.controls.height =
                                    openmt2001::gameplay_values::camera::BLOCK_CAMERA_HEIGHT;
                                view.controls.radius =
                                    openmt2001::gameplay_values::camera::BLOCK_CAMERA_RADIUS;
                            }
                        }
                        Err(error) => {
                            eprintln!("Business Adjustment navigation unavailable: {error}")
                        }
                    }
                }
                if let Some(id) = tutorial_control
                    && view
                        .live_status
                        .as_ref()
                        .is_some_and(|s| s.tutorial_enabled_controls.contains(&id))
                {
                    view.send_tutorial_control(id);
                }
                return;
            }
            let city_view = view.city_view();
            if view.statistics_visible()
                && let (Some(comparison), Some(menu)) = (&mut view.comparison, &self.menu)
            {
                comparison.set_city_view(city_view);
                comparison.pointer(
                    menu.comparison_assets(),
                    view.pointer.filter(|_| !view.toolbar_right_held),
                );
                if view.pointer.is_some_and(|p| comparison.contains(p)) || comparison.pressed() {
                    if button == winit::event::MouseButton::Left {
                        let (activated, player) = panel_admission::comparison_mouse(
                            comparison,
                            menu.comparison_assets(),
                            view.pointer,
                            view.toolbar_right_held,
                            pressed,
                            false,
                            view.live_status.as_ref(),
                        );
                        if let Some(player) = player
                            && let Some(chat) =
                                view.live_status.as_ref().and_then(|s| s.chat.as_ref())
                        {
                            view.chat_panel.select_player(player, chat);
                        }
                        if matches!(activated, Some(1 | 2))
                            && let Some(sender) = &view._fresh_session
                        {
                            let _ = sender.stall_send(
                                FreshRequest::ComparisonMode(comparison.state.mode),
                                openmt2001::stall_site!("channel send"),
                            );
                        }
                        if let Some(id) =
                            activated.and_then(|button| [76, 77, 78].get(button).copied())
                            && view.live_status.as_ref().is_some_and(|status| {
                                status.tutorial_enabled_controls.contains(&id)
                            })
                        {
                            view.send_tutorial_control(id);
                        }
                        view.mouse_buttons[0] = false;
                        view.double_click.clear();
                    } else if button == winit::event::MouseButton::Right {
                        comparison.leave_pointer();
                        view.mouse_buttons[1] = false;
                        view.drag = [0; 2];
                    }
                    return;
                }
            }
            if event_list_occupied
                && !(view.strategic
                    && view.locator.as_ref().is_some_and(|locator| {
                        locator.pressed()
                            || self.menu.as_ref().is_some_and(|menu| {
                                view.pointer.is_some_and(|point| {
                                    menu.locator_assets().contains(locator, point)
                                })
                            })
                    }))
            {
                view.mouse_buttons = [false; 2];
                view.drag = [0; 2];
                view.double_click.clear();
                return;
            }
            view.locator_blocked = view.strategic
                && (view.ui_graph.is_none() || view.graph_input(camera_live::ui_graph::PanelId::C))
                && view.locator.as_ref().is_some_and(|locator| {
                    self.menu.as_ref().is_some_and(|menu| {
                        view.pointer
                            .is_some_and(|p| menu.locator_assets().contains(locator, p))
                    })
                });
            match button {
                winit::event::MouseButton::Left => {
                    if view.mouse_buttons[0] != pressed && view.mouse_buttons[1] {
                        // Do not reinterpret accumulated orbit deltas as pan, or vice versa.
                        view.drag = [0; 2];
                    }
                    view.mouse_buttons[0] = pressed;
                    if view.strategic
                        && (view.locator_blocked
                            || view.locator.as_ref().is_some_and(|l| l.pressed()))
                        && let (Some(locator), Some(menu)) = (&mut view.locator, &self.menu)
                        && let Some(selected) = (locator_input::Route {
                            locator,
                            assets: menu.locator_assets(),
                            point: view.pointer,
                            enabled: true,
                            right_held: view.mouse_buttons[1],
                        })
                        .button_with_selection(
                            &view.scene,
                            pressed,
                            &mut view.selected,
                        )
                    {
                        view.double_click.clear();
                        let tutorial_control = locator.take_tutorial_control();
                        if let Some(id) = tutorial_control
                            && view.live_status.as_ref().is_some_and(|status| {
                                status.tutorial_enabled_controls.contains(&id)
                            })
                        {
                            view.send_tutorial_control(id);
                        }
                        if let Some(i) = selected {
                            let building = &view.scene.inspection_buildings[i];
                            let Some(category) = self
                                .assets
                                .selection
                                .blocks
                                .iter()
                                .position(|b| b.id == building.category)
                            else {
                                return;
                            };
                            let hit = crate::selection::Hit {
                                category,
                                building: Some(i),
                            };
                            if view.camera_producer.is_some() {
                                if let Err(error) = view.queue_actor_camera(
                                    hit,
                                    &self.assets.selection,
                                    camera_producer::ActorOrigin::Locator,
                                    None,
                                    false,
                                ) {
                                    view.save_dialog.fail(error);
                                }
                                return;
                            }
                            view.selected = Some(hit);
                            let close_up = crate::navigation::building_entry(
                                self.assets.selection.blocks[category].center,
                                [building.translation[0], building.translation[2]],
                                building.camera_entrance,
                                building.kind == 2,
                                view.controls.angle,
                                view.building_angle,
                            );
                            if let Some((controls, angle)) = close_up {
                                view.controls = controls;
                                view.building_angle = angle;
                                view.building_camera = true;
                            } else {
                                view.controls = crate::navigation::block_entry(
                                    self.assets.selection.center(category),
                                );
                                view.building_camera = false;
                            }
                            view.inertia = openmt2001::camera::BlockCameraInertia::new(
                                view.camera.eye,
                                view.camera.target,
                            );
                            view.strategic = false;
                            view.return_camera = None;
                            view.reframe_pending = true;
                            view.title_state = None;
                            if let Some(comparison) = &mut view.comparison {
                                comparison.cancel_press();
                            }
                            view.keys = [false; 4];
                            view.taps = [false; 4];
                            view.drag = [0; 2];
                            view.hovered = None;
                            eprintln!("Locator saved business -> building {i}, paused inspection");
                        }
                        return;
                    }
                    let over_navigator = view.over_navigator();
                    if view.ui_graph.is_none()
                        && !view.mouse_buttons[1]
                        && navigator_input::button(
                            &mut view.navigator_pressed,
                            pressed,
                            over_navigator,
                        )
                    {
                        view.double_click.clear();
                        return;
                    }
                    if !view.strategic
                        && view.main_panel_visible()
                        && view.main_body_active()
                        && view
                            .utility_category(&self.assets.selection.blocks)
                            .is_some()
                        && let Some(menu) = &self.menu
                    {
                        view.utility_report
                            .select(view.utility_category(&self.assets.selection.blocks));
                        menu.locator_assets()
                            .utility_pointer(&mut view.utility_report, view.pointer);
                        let category = view
                            .utility_category(&self.assets.selection.blocks)
                            .unwrap();
                        if view
                            .ordinary_toolbar_category(&self.assets.selection.blocks)
                            .is_some()
                        {
                            menu.locator_assets().ordinary_body_pointer(
                                &mut view.utility_report,
                                view.pointer,
                                view.block_information.as_ref().unwrap(),
                                category,
                            );
                        } else {
                            menu.locator_assets().land_rent_pointer(
                                &mut view.utility_report,
                                view.pointer,
                                view.block_information.as_ref().unwrap(),
                                category,
                            );
                        }
                        let rights_enabled = view.live_status.as_ref().is_none_or(|status| {
                            !status.tutorial_session
                                || status.tutorial_enabled_controls.contains(&91)
                        });
                        if pressed && let Ok(counter) = self.assets.process_runtime.count822d38() {
                            view.utility_report.ui_tick = counter;
                        }
                        if view
                            .utility_report
                            .mouse_with_rights_admission(pressed, rights_enabled)
                        {
                            if let Some(category) = view.utility_report.take_property_reselect()
                                && let Some(index) = self
                                    .assets
                                    .selection
                                    .blocks
                                    .iter()
                                    .position(|block| block.id == category)
                            {
                                // 404460 clears the old selection before
                                // 4c3a20 -> 4c38d0 initializes the block camera.
                                // Do not skip an already-selected block.
                                view.focus_property_title(index, &self.assets.selection);
                            }
                            let tutorial_after = view.utility_report.take_tutorial_control();
                            let camera_post = (tutorial_after == Some(6))
                                .then(|| view.camera_control_post(6))
                                .flatten();
                            let mut hyperlink_committed = false;
                            if let Some(slot) = view.utility_report.requested_slot.take()
                                && let Some(i) =
                                    view.scene.inspection_buildings.iter().position(|b| {
                                        b.category == category
                                            && (b.saved_slot == Some(slot)
                                                || b.runtime_slot == Some(slot))
                                    })
                                && let Some(hit) =
                                    inspection_hit(&self.assets.selection.blocks, category, Some(i))
                            {
                                if view.camera_producer.is_some() {
                                    match view.queue_actor_camera(
                                        hit,
                                        &self.assets.selection,
                                        camera_producer::ActorOrigin::Hyperlink,
                                        None,
                                        false,
                                    ) {
                                        Ok(pending) => {
                                            pending.posts.extend(camera_post);
                                            hyperlink_committed = true;
                                        }
                                        Err(error) => view.save_dialog.fail(error),
                                    }
                                } else {
                                    let building = &view.scene.inspection_buildings[i];
                                    view.selected = Some(hit);
                                    if let Some((controls, angle)) =
                                        crate::navigation::building_entry(
                                            self.assets.selection.blocks[hit.category].center,
                                            [building.translation[0], building.translation[2]],
                                            building.camera_entrance,
                                            building.kind == 2,
                                            view.controls.angle,
                                            view.building_angle,
                                        )
                                    {
                                        view.controls = controls;
                                        view.building_angle = angle;
                                        view.building_camera = true;
                                    } else {
                                        view.controls = crate::navigation::block_entry(
                                            self.assets.selection.center(hit.category),
                                        );
                                        view.building_camera = false;
                                    }
                                    view.inertia = openmt2001::camera::BlockCameraInertia::new(
                                        view.camera.eye,
                                        view.camera.target,
                                    );
                                    view.reframe_pending = true;
                                    view.title_state = None;
                                    hyperlink_committed = true;
                                }
                            }
                            if let Some(id) = tutorial_after
                                && (id != 6 || hyperlink_committed)
                            {
                                // Only6 is conditional on the camera/UI hyperlink
                                // commit. Other handler actions remain unconditional.
                                if id != 6 || view.camera_producer.is_none() {
                                    view.send_tutorial_control(id);
                                }
                            }
                            view.mouse_buttons[0] = false;
                            view.double_click.clear();
                            return;
                        }
                    }
                    if pressed && view.over_details() {
                        view.details_pressed = true;
                        view.double_click.clear();
                        return;
                    }
                    if !pressed && view.details_pressed {
                        view.details_pressed = false;
                        if view.over_details() {
                            view.details_visible = !view.details_visible;
                            view.toolbar_input.cancel();
                        }
                        return;
                    }
                    if pressed && view.over_navigation() {
                        view.navigation_pressed = true;
                        view.double_click.clear();
                        return;
                    }
                    if !pressed && view.navigation_pressed {
                        view.navigation_pressed = false;
                        if view.over_navigation() {
                            view.toggle_navigation(&self.assets.navigation);
                        }
                        return;
                    }
                    scene_mouse::mouse(
                        view,
                        &self.assets.selection,
                        &self.camera_physical,
                        self.menu.as_ref(),
                        button,
                        pressed,
                    );
                }
                winit::event::MouseButton::Right => {
                    view.mouse_buttons[1] = pressed;
                    if pressed {
                        if let Some(locator) = &mut view.locator {
                            locator.cancel_press();
                        }
                        view.navigator_pressed = false;
                        view.double_click.clear();
                    }
                }
                _ => (),
            }
        }
    }
    pub fn inspection_unfocus(&mut self) {
        Self::unfocus_inspection(self.inspection.as_mut());
    }
    pub(super) fn unfocus_inspection(inspection: Option<&mut Inspection>) {
        if let Some(view) = inspection {
            view.city_click = Default::default();
            view.toolbar_input.cancel();
            view.utility_report.dirty |= view.utility_report.report_scroll.pressed.is_some()
                || view.utility_report.report_scroll.hover.is_some();
            view.utility_report.report_scroll.cancel();
            view.toolbar_right_held = false;
            if let Some(planning) = &mut view.planning {
                planning.cancel_press();
            }
            view.settings_menu.cancel_input();
            view.game_options.quit_prompt.cancel_press();
            view.utility_report.cancel_press();
            view.operations.cancel_press();
            if let Some(comparison) = &mut view.comparison {
                comparison.cancel_press();
            }
            if let Some(planning) = &mut view.planning {
                planning.cancel_press();
            }
            if let Some(adjustment) = &mut view.adjustment {
                adjustment.cancel_press();
            }
            if let Some(locator) = &mut view.locator {
                locator.cancel_press();
            }
            if let Some(result) = &mut view.result {
                result.bypass.clear();
            }
            view.chat_panel.cancel_press();
            view.keys = [false; 4];
            view.navigation_pressed = false;
            view.details_pressed = false;
            let _ = view.cancel_navigator_input();
            view.double_click.clear();
            view.stats_panel.cancel_input();
            view.time_panel.cancel_input();
            view.time_pressed = None;
            view.taps = [false; 4];
            view.mouse_buttons = [false; 2];
            view.drag = [0; 2];
            view.cursor = None;
            view.world_pointer = None;
        }
    }
}

/// A new Escape press in a live city that In-Game Options and the prompt
/// queue passed on: the central check opens Options or ignores it, and no
/// city panel closes (see `city_keys::city_escape`).
pub(super) fn escape_in_city(
    view: &mut Inspection,
    panel: city_keys::EscapePanel,
    pause_active: bool,
) -> Result<(), String> {
    if view._fresh_session.is_some() && city_keys::city_escape(panel, pause_active) {
        view.open_options()?;
    }
    Ok(())
}

#[cfg(test)]
mod property_focus_tests {
    use super::*;

    #[test]
    #[ignore = "requires original city/audio assets; CPU-only focus-loss caller"]
    fn property_report_focus_loss_cancels_held_arrow_through_inspection_handler() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(|| {
                let scratch = openmt2001::fixtures::ScratchDirectory::new("PROPERTY_FOCUS");
                let root = scratch.0.clone();
                let (mut view, _process) =
                    crate::intro::process_review_tests::audio_view(root.clone());
                let layout = crate::utility_report::property_scroll::Layout::new(
                    [30., 40., 190., 320.],
                    16.,
                    false,
                    60,
                );
                view.utility_report.report_scroll.pointer(
                    Some(layout),
                    1,
                    Some([182., 312.]),
                    &mut view.utility_report.scroll,
                );
                view.utility_report
                    .report_scroll
                    .mouse(true, &mut view.utility_report.scroll);
                view.mouse_buttons[0] = true;
                let offset = view.utility_report.scroll;
                assert_eq!(offset, 1);
                Intro::unfocus_inspection(Some(&mut view));
                assert!(!view.mouse_buttons[0]);
                assert!(view.utility_report.report_scroll.pressed.is_none());
                assert!(view.utility_report.report_scroll.hover.is_none());
                for _ in 0..50 {
                    view.utility_report
                        .report_scroll
                        .service(&mut view.utility_report.scroll);
                }
                assert_eq!(
                    view.utility_report.scroll, offset,
                    "release outside the window cannot keep scrolling"
                );
                std::fs::remove_dir_all(root).unwrap();
            })
            .unwrap()
            .join()
            .unwrap();
    }
    #[test]
    fn save_as_name_box_admits_named_space_through_inspection_key_route() {
        use crate::chat_panel::{InspectionKey, inspection_key_route};
        use winit::{
            event::ElementState,
            keyboard::{Key, ModifiersState, NamedKey},
        };
        let mut view = Box::new(
            camera_live::host_primary_containing_tests::inspection_products(
                openmt2001::render_scene::Scene::routing_test_fixture(),
                [0.; 4],
                [0.; 4],
                [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            ),
        );
        let save_assets = crate::save_dialog::scroll_test_support::synthetic_assets();
        view.game_options.open = true;
        view.save_dialog = crate::save_dialog::scroll_test_support::view(0);
        assert!(!view.text_focused(), "save list alone does not focus text");
        view.save_dialog = crate::save_dialog::scroll_test_support::naming();
        assert!(view.text_focused(), "Save As name modal must focus text");

        let mut dispatch =
            |key: Key, state: ElementState, modifiers: ModifiersState, synthetic: bool| {
                match inspection_key_route(&key, state, modifiers, view.text_focused(), synthetic) {
                    Some(InspectionKey::Text(text)) => view.save_dialog.input(&save_assets, text),
                    Some(InspectionKey::Named(named)) if state == ElementState::Pressed => {
                        let _ = view.save_dialog.key(named);
                    }
                    _ => (),
                }
            };
        dispatch(
            Key::Character("a".into()),
            ElementState::Pressed,
            ModifiersState::empty(),
            false,
        );
        dispatch(
            Key::Named(NamedKey::Space),
            ElementState::Pressed,
            ModifiersState::empty(),
            false,
        );
        dispatch(
            Key::Named(NamedKey::Space),
            ElementState::Released,
            ModifiersState::empty(),
            false,
        );
        // Ctrl+Space and synthetic Space must not insert spaces.
        dispatch(
            Key::Named(NamedKey::Space),
            ElementState::Pressed,
            ModifiersState::CONTROL,
            false,
        );
        dispatch(
            Key::Named(NamedKey::Space),
            ElementState::Pressed,
            ModifiersState::empty(),
            true,
        );
        dispatch(
            Key::Character("b".into()),
            ElementState::Pressed,
            ModifiersState::empty(),
            false,
        );

        assert_eq!(
            view.save_dialog.key(NamedKey::Enter),
            Some(crate::save_dialog::Action::NewName("a b".into()))
        );
        assert!(!view.text_focused(), "closing the modal drops text focus");
    }
}

#[path = "panel_admission.rs"]
mod panel_admission;

impl Inspection {
    pub(crate) fn chat_text_focused(&self) -> bool {
        self.chat_panel.open
            && !self.options_visible()
            && !self.settings_visible()
            && !self.save_visible()
            && self.interface_input_enabled()
            && !self.stats_requested
            && self.result.is_none()
            && self.result_pending.is_none()
            && !self
                .live_status
                .as_ref()
                .is_some_and(|status| status.stats.is_some() || status.result_request.is_some())
    }
    pub(crate) fn save_name_focused(&self) -> bool {
        self.options_visible() && self.save_visible() && self.save_dialog.naming()
    }
    pub(crate) fn text_focused(&self) -> bool {
        self.chat_text_focused() || self.save_name_focused()
    }
    /// True whenever text entry, a modal overlay, or a script camera-input lock
    /// must block opt-in modern camera controls and turbo speed hotkeys.
    pub(crate) fn modern_camera_blocked(&self) -> bool {
        self.text_focused()
            || self.chat_panel.open
            || self.save_visible()
            || self.options_visible()
            || self.settings_visible()
            || self.auction_visible()
            || self.stats_requested
            || self.result.is_some()
            || self.result_pending.is_some()
            || self.live_status.as_ref().is_some_and(|s| {
                s.stats.is_some()
                    || s.result_request.is_some()
                    || s.tutorial_controls.camera_input_disabled()
            })
            || self.ui_graph.as_ref().is_some_and(|graph| {
                graph.body(camera_live::ui_graph::PanelId::OtherPrimary(3))
                    || [
                        camera_live::navigation::Group::Primary,
                        camera_live::navigation::Group::Secondary,
                        camera_live::navigation::Group::Tertiary,
                    ]
                    .into_iter()
                    .any(|group| graph.group(group).key_target.is_some())
            })
    }
    pub(super) fn apply_player_pause_reason(&mut self, reason3: i8, suppressed: bool) {
        let enabled = reason3 <= 0 && !suppressed;
        if let Some(status) = &mut self.live_status {
            status.interface_input_enabled = enabled;
            status.input_suppressed = suppressed;
        }
        // Keep every effect from an older queued status, but do not let its
        // admission overwrite the reason already delivered by the pause prefix.
        self.pending_input_admission = self.status_pending.as_ref().map(|_| (enabled, suppressed));
        self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
    }
    pub(super) fn apply_pending_input_admission(&mut self, status: &mut crate::live_host::Status) {
        if let Some((enabled, suppressed)) = self.pending_input_admission.take() {
            status.interface_input_enabled = enabled;
            status.input_suppressed = suppressed;
        }
    }
    pub(super) fn pause_blocks_options(&self) -> bool {
        self.live_status
            .as_ref()
            .is_some_and(|status| status.script_paused || !status.interface_input_enabled)
    }
    /// The only mouse input the player pause leaves live. Everything else was
    /// cleared by the caller; no camera drag or held button survives it.
    pub(super) fn paused_mouse(
        &mut self,
        selection: &crate::selection::Assets,
        physical: &camera_live::PhysicalInput,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
        button: winit::event::MouseButton,
        pressed: bool,
    ) {
        if button == winit::event::MouseButton::Left && self.paused_world_click_admitted(time, menu)
        {
            scene_mouse::mouse(self, selection, physical, menu, button, pressed);
            self.mouse_buttons = [false; 2];
            self.drag = [0; 2];
        }
    }
    /// While the player pause freezes the widget traversal (0x4ba580), a click
    /// on the bare world still reaches the selection hand-off. Only the world
    /// pointer that the hover caption uses qualifies, so a click on any panel,
    /// icon, tab, speed button, minimap or open prompt stays inert.
    pub(super) fn paused_world_click_admitted(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
    ) -> bool {
        self.live_status.as_ref().is_some_and(|status| {
            !status.interface_input_enabled
                && !status.input_suppressed
                && !status.tutorial_controls.all_disabled
                && status.result_request.is_none()
                && status.result_review.is_none()
        }) && self.result.is_none()
            && self.result_pending.is_none()
            && self.world_caption_pointer(time, menu).is_some()
    }
    pub(super) fn interface_input_enabled(&self) -> bool {
        self.live_status
            .as_ref()
            .is_none_or(|status| status.interface_input_enabled)
    }
    pub(super) fn dialog_key_event1(
        &mut self,
        keys: &mut dialog_keys::Input,
    ) -> Result<(), String> {
        // Consume paused edges too: a released press must not become a reply
        // when 0x4ba580 resumes the primary group's event-1 delivery.
        if !self.interface_input_enabled() {
            keys.event1(None);
        } else {
            let callback = keys.event1(Some(&mut self.prompts.lock()));
            if let Some(id) = callback {
                self.dismiss_prompt(id)?;
            }
        }
        Ok(())
    }
    pub(super) fn prompt_mouse(
        &mut self,
        assets: &crate::prompt::Assets,
        button: winit::event::MouseButton,
        pressed: bool,
    ) {
        if self.interface_input_enabled()
            && let Some(snapshot) = self.prompts.snapshot(
                self.pointer
                    .map(|p| p.map(|v| v as f32 * 0.5))
                    .unwrap_or([-1.; 2]),
            )
            && button == winit::event::MouseButton::Left
        {
            if let Some(dialog) = snapshot.state().request().and_then(|r| r.dialog) {
                let offset = self.live_status.as_ref().map_or([0.; 2], |status| {
                    status.tutorial_interaction.prompt_offset()
                });
                let buttons = assets
                    .dialog_buttons(dialog.button_count)
                    .into_iter()
                    .map(|b| {
                        [
                            b[0] + offset[0],
                            b[1] + offset[1],
                            b[2] + offset[0],
                            b[3] + offset[1],
                        ]
                    })
                    .collect::<Vec<_>>();
                self.prompts
                    .dialog_mouse(snapshot.generation(), pressed, &buttons);
            } else if let Some(id) = self.prompts.request_left_button(
                snapshot.generation(),
                pressed,
                assets.button_at(self.live_status.as_ref().map_or([0.; 2], |status| {
                    status.tutorial_interaction.prompt_offset()
                })),
            ) {
                let _ = self.dismiss_prompt(id);
            }
        }
    }
    pub(super) fn card_mouse(
        &mut self,
        assets: &crate::card_panel::Assets,
        button: winit::event::MouseButton,
        pressed: bool,
    ) -> bool {
        if let Some(status) = &self.live_status {
            let pointer = self.pointer.map(|p| p.map(|v| v as f32 * 0.5));
            let [l, t, r, b] = assets.entry;
            let entry_hit = pointer.is_some_and(|[x, y]| x >= l && x <= r && y >= t && y <= b);
            if status.card.is_some() && assets.contains(pointer)
                || entry_hit
                || self.card_input.captured()
            {
                if self.interface_input_enabled()
                    && !self.toolbar_right_held
                    && !crate::spectator_overlay::blocks_gameplay_mutation(status.is_spectating)
                    && button == winit::event::MouseButton::Left
                    && let Some(action) = self.card_input.mouse(
                        assets,
                        status.card,
                        status.card_entry,
                        pointer,
                        pressed,
                    )
                    && let Some(sender) = &self._fresh_session
                {
                    let _ = sender.stall_send(
                        FreshRequest::Card(action),
                        openmt2001::stall_site!("channel send"),
                    );
                    self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                }
                self.mouse_buttons = [false; 2];
                self.drag = [0; 2];
                return true;
            }
        }
        false
    }
    pub(super) fn time_mouse(&mut self, hit: Option<crate::time_panel::Button>, pressed: bool) {
        if !self.interface_input_enabled() {
            return;
        }
        self.time_panel.graph_cursor(hit, false);
        if self.time_panel.mouse(pressed).is_some()
            && let Err(error) = self
                .gameplay_sound_player
                .apply(crate::gameplay_sound::Operation::UiLightClick)
        {
            eprintln!("Time button press sound: {error}");
        }
        if pressed {
            self.time_pressed = hit;
        } else if hit.is_some() && hit == self.time_pressed {
            match hit.unwrap() {
                crate::time_panel::Button::Speed => {
                    if let Some(sender) = &self._fresh_session {
                        let _ = sender.stall_send(
                            FreshRequest::ToggleSpeed,
                            openmt2001::stall_site!("channel send"),
                        );
                        self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    }
                }
                crate::time_panel::Button::Options => {
                    if let Err(error) = self.open_options() {
                        eprintln!("[Options] {error}");
                    }
                }
                crate::time_panel::Button::ScenarioReminder => {
                    if let Some(sender) = &self._fresh_session {
                        let _ = sender.stall_send(
                            FreshRequest::ScenarioReminder,
                            openmt2001::stall_site!("channel send"),
                        );
                        self.keys = [false; 4];
                        self.taps = [false; 4];
                        self.drag = [0; 2];
                        self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    }
                }
                crate::time_panel::Button::Manager => {
                    if let Some(sender) = &self._fresh_session {
                        let _ = sender.stall_send(
                            FreshRequest::Stats(openmt2001::stats_panel::Action::Open),
                            openmt2001::stall_site!("channel send"),
                        );
                        self.stats_requested = true;
                        self.keys = [false; 4];
                        self.taps = [false; 4];
                        self.drag = [0; 2];
                        self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    }
                }
            }
        }
        if !pressed {
            self.time_pressed = None;
        }
    }
}

#[cfg(test)]
#[path = "pause_gate_tests.rs"]
mod pause_gate_tests;
#[cfg(test)]
#[path = "room_prompt_input_tests.rs"]
mod room_prompt_input_tests;

/// 0x409ec0 builds this report without a wheel indicator. Other overlays
/// retain their own wheel recipient when the resident body is not active.
pub(super) fn resident_report_wheel(view: &mut Inspection, _delta: i32) -> bool {
    view.citizen.active.is_some() && !view.strategic && view.planning.is_none()
}

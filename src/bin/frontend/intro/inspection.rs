//! `impl Inspection`, split out of `intro.rs` (#99). Behaviour lives here unchanged.
use super::*;
use openmt2001::stall::SenderExt;

/// Combine the per-frame 25 Hz `LogicTick` sample (`environment_tick`) with the
/// slower 4 Hz `Status` poll (`status_ticks`) using wrapping-safe ordering so
/// 25 Hz animated markers, arrows, and blink clocks advance smoothly.
fn newest_logic_tick(environment_tick: u32, status_ticks: Option<u32>) -> u32 {
    let status = status_ticks.unwrap_or(0);
    if (environment_tick.wrapping_sub(status) as i32) >= 0 {
        environment_tick
    } else {
        status
    }
}

impl Inspection {
    /// Freshest observed 25 Hz logic tick (`world.clock.timing[0]` / 0x822d40),
    /// combining the per-frame `LogicTick` sample (`environment_tick`) with the
    /// slower `Status` poll so 25 Hz markers, arrows, and blink clocks never
    /// stall at the 4 Hz `Status` polling cadence.
    pub(in crate::intro) fn logic_tick(&self) -> u32 {
        newest_logic_tick(
            self.environment_tick,
            self.live_status.as_ref().map(|s| s.ticks),
        )
    }

    /// Animation tick for the 32-frame selection pulses and the ownership arrow:
    /// the whole logic tick, or under Smooth Animations that tick advanced by the
    /// sub-tick fraction. Visual only; never feeds simulation state.
    pub(in crate::intro) fn pulse_tick(&self, now: Instant) -> f64 {
        self.pulse_clock.pulse_tick(self.logic_tick(), now)
    }

    /// Whether the simulation is advancing (running, not script-paused, not
    /// failed): the sub-tick clocks hold their fraction while it is not.
    pub(in crate::intro) fn world_running(&self) -> bool {
        self.live_status
            .as_ref()
            .is_some_and(|s| s.running && !s.script_paused && s.failure.is_none())
    }

    /// Feed the pulse clock this frame's logic tick. Call it only after every
    /// reply that can advance `logic_tick` has been applied (`LogicTick` and
    /// `Status`, in `poll_session_replies`): a clock that is one tick behind the
    /// tick `pulse_tick` is asked about falls back to the whole tick, then
    /// restarts at the previous one on the next frame, so the pulses would jump
    /// forward and snap back at every tick arrival.
    pub(in crate::intro) fn track_pulse(&mut self, now: Instant) {
        let running = self.world_running();
        self.pulse_clock.track(self.logic_tick(), running, now);
    }

    /// Apply the Engine Settings View Distance to this city and refresh its
    /// projection at the next frame. A stationary or paused camera never
    /// reframes on its own, so without the flag the new far plane and fog
    /// distances would wait for the next camera move.
    pub(in crate::intro) fn set_draw_distance_scale(&mut self, scale: f32) {
        let _ = self.scene.set_draw_distance_scale(scale);
        self.reframe_pending = true;
    }

    /// The loaded city's pause override precedes every cursor requester (0x4391e0).
    pub(super) fn cursor_paused(&self) -> bool {
        self.live_status
            .as_ref()
            .is_some_and(|s| s.running && s.script_paused)
    }

    pub(super) fn refresh_cursor_pause(&mut self) {
        if self.live_status.is_some() {
            let paused = self.cursor_paused();
            if let Some(state) = &mut self.camera_ui {
                state.globals.force_default_cursor = paused;
            }
        }
    }

    pub(super) fn pick_policy(&self) -> crate::selection::PickPolicy {
        let Some(status) = &self.live_status else {
            return Default::default();
        };
        status
            .source_picking
            .map(crate::selection::PickPolicy::from_projection)
            .unwrap_or(crate::selection::PickPolicy {
                disabled: status.tutorial_controls.picking_disabled,
                restriction: status.tutorial_interaction.restriction(),
            })
    }

    pub(super) fn city_layers(&self) -> city_ui::Layers {
        city_ui::Layers::new(
            self.options_visible(),
            self.stats_requested,
            self.live_status.as_ref().and_then(|s| s.stats.as_ref()),
        )
    }
    pub(super) fn statistics_mouse(
        &mut self,
        assets: &crate::stats_panel::Assets,
        button: winit::event::MouseButton,
        pressed: bool,
    ) -> bool {
        let city_ui::MouseRoute::Statistics(action) = self.city_layers().mouse(
            &mut self.stats_panel,
            assets,
            self.live_status.as_ref().and_then(|s| s.stats.as_ref()),
            self.pointer.map(|point| point.map(|v| v as f32 * 0.5)),
            button == winit::event::MouseButton::Left,
            pressed,
        ) else {
            return false;
        };
        if self.stats_panel.take_click_cue()
            && let Err(error) = self
                .gameplay_sound_player
                .apply(crate::gameplay_sound::Operation::UiLightClick)
        {
            eprintln!("Statistics button sound: {error}");
        }
        self.time_panel.cancel_input();
        self.time_pressed = None;
        self.auction_panel.cancel_press();
        if button == winit::event::MouseButton::Left {
            if let Some(action) = action
                && let Some(sender) = &self._fresh_session
            {
                let _ = sender.stall_send(
                    FreshRequest::Stats(action),
                    openmt2001::stall_site!("channel send"),
                );
                self.stats_requested = true;
                self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
            }
            self.mouse_buttons[0] = pressed;
        }
        self.drag = [0; 2];
        true
    }
    pub(super) fn apply_status_camera_events(
        &mut self,
        status: &crate::live_host::Status,
        selection: &crate::selection::Assets,
        navigation: &crate::navigation::Navigation,
    ) -> Result<(), String> {
        if status.tutorial_camera_events.len() < self.tutorial_camera_seen {
            return Err("tutorial camera event log regressed".into());
        }
        if self.camera_endpoint.is_some()
            && status.tutorial_camera_events.len() != self.tutorial_camera_seen
        {
            return Err("Bridged camera received unordered Status camera effects".into());
        }
        for &action in &status.tutorial_camera_events[self.tutorial_camera_seen..] {
            self.apply_tutorial_camera(action, selection, navigation)?;
        }
        self.tutorial_camera_seen = status.tutorial_camera_events.len();
        Ok(())
    }
    pub(super) fn service_camera_turns(
        &mut self,
        selection: &crate::selection::Assets,
        adjustment_assets: Option<&crate::business_adjustment::Assets>,
    ) {
        let view = self;
        while let Some(front) = view.camera_turns.front() {
            let result = match front.reply.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err("Camera selection Session closed".into())
                }
            };
            let mut pending = view.camera_turns.pop_front().expect("front pending turn");
            let payload = match result {
                Ok(payload) => payload,
                Err(error) => {
                    view.save_dialog.message = Some(error);
                    continue;
                }
            };
            if matches!(
                payload.input,
                camera_producer::Resolved::Suppressed | camera_producer::Resolved::UnlinkedBlock(_)
            ) {
                payload.receipt.complete(Ok(Vec::new()));
                continue;
            }
            let prepared = (|| {
                if view.camera_epoch != Some(payload.turn.epoch) {
                    return Err("Retired camera selection origin".to_owned());
                }
                if let camera_producer::Event::Actor {
                    selected,
                    auto_rotate,
                    origin,
                } = pending.event
                {
                    let identity = pending.turn.building.ok_or("Actor turn omitted identity")?;
                    let index = view
                        .scene
                        .inspection_buildings
                        .iter()
                        .position(|b| {
                            b.runtime_slot.or(b.saved_slot) == Some(identity.building_slot as usize)
                                && b.category as u32 == identity.category_id
                        })
                        .ok_or("Live selected building is not in current presentation")?;
                    let category = selection
                        .blocks
                        .iter()
                        .position(|b| b.id as u32 == identity.category_id)
                        .ok_or("Selected category no longer presented")?;
                    let _ = selected; // Scene vector position is presentation only.
                    pending.event = camera_producer::Event::Actor {
                        selected: crate::selection::Hit {
                            category,
                            building: Some(index),
                        },
                        auto_rotate,
                        origin,
                    };
                    if pending.open_adjustment
                        && let Some(assets) = adjustment_assets
                    {
                        pending.adjustment = assets.open_for_owner(
                            &view.scene,
                            index,
                            view.live_status
                                .as_ref()
                                .and_then(|status| status.business_owner),
                        )?;
                    }
                }
                Ok::<(), String>(())
            })();
            if let Err(error) = prepared {
                payload.receipt.complete(Err(error.clone()));
                view.save_dialog.message = Some(error);
                continue;
            }
            if matches!(
                pending.event,
                camera_producer::Event::Actor {
                    origin: camera_producer::ActorOrigin::Scene
                        | camera_producer::ActorOrigin::Action,
                    ..
                }
            ) && let Err(error) = view.close_citizen()
            {
                payload.receipt.complete(Err(error.clone()));
                view.save_dialog.message = Some(error);
                continue;
            }
            let Some(mut producer) = view.camera_producer.take() else {
                payload
                    .receipt
                    .complete(Err("Camera producer retired".into()));
                continue;
            };
            let mut state = camera_producer::View::read(view);
            let result = camera_producer::complete_with_posts(
                &mut producer,
                &mut state,
                pending.turn,
                pending.event,
                payload,
                selection,
                std::mem::take(&mut pending.posts),
                |state| {
                    if state.strategic && !view.strategic {
                        view.citizen.enter_strategic();
                        view.hide_adjustment();
                        view.planning = None;
                        view.planning_pending = None;
                    }
                    if !state.strategic && view.strategic && state.active.selected.is_none() {
                        // Observed in the original (Wine, G Tab Tab and G Alt+F
                        // Tab Tab): with nothing picked in strategic view the
                        // resident is still the selection after the return.
                        view.citizen.leave_strategic();
                    }
                    if state.active.selected != view.selected {
                        view.hide_adjustment();
                    }
                    state.put(view);
                    if let Some(adjustment) = pending.adjustment.take() {
                        view.adjustment = Some(adjustment);
                    }
                    view.hovered = None;
                    view.title_state = None;
                    view.reframe_pending = true;
                    let (reset_keys, reset_mouse) = match pending.event {
                        camera_producer::Event::Actor {
                            origin: camera_producer::ActorOrigin::Tutorial,
                            ..
                        } => (true, true),
                        camera_producer::Event::Actor {
                            origin:
                                camera_producer::ActorOrigin::Scene
                                | camera_producer::ActorOrigin::Action,
                            ..
                        } => (pending.open_adjustment, pending.open_adjustment),
                        camera_producer::Event::Actor {
                            origin: camera_producer::ActorOrigin::Locator,
                            ..
                        } => (true, false),
                        camera_producer::Event::Actor { .. } => (false, false),
                        camera_producer::Event::ChooseView { .. } => (true, true),
                        camera_producer::Event::Compass { .. } => (false, false),
                        _ => (true, false),
                    };
                    if reset_keys {
                        view.keys = [false; 4];
                        view.taps = [false; 4];
                        view.drag = [0; 2];
                    }
                    if reset_mouse {
                        view.mouse_buttons = [false; 2];
                    }
                    if let Some(locator) = &mut view.locator {
                        if matches!(pending.event, camera_producer::Event::Compass { .. }) {
                            locator.cancel_press();
                        }
                        locator.dirty = true;
                    }
                    if matches!(
                        pending.event,
                        camera_producer::Event::Block {
                            origin: camera_producer::BlockOrigin::Locator,
                            ..
                        }
                    ) {
                        view.finish_locator_property_selection();
                    }
                    if matches!(
                        pending.event,
                        camera_producer::Event::Actor {
                            origin: camera_producer::ActorOrigin::Locator,
                            ..
                        }
                    ) && let Some(comparison) = &mut view.comparison
                    {
                        comparison.cancel_press();
                    }
                },
            );
            view.camera_producer = Some(producer);
            if let Err(error) = result {
                view.save_dialog.message = Some(error);
            }
        }
    }
    pub(super) fn time_target(
        &self,
        assets: &crate::time_panel::Assets,
        point: [f32; 2],
        auction: bool,
    ) -> Option<crate::time_panel::Button> {
        let target = self.time_hover_target(assets, point, auction)?;
        if target == crate::time_panel::Button::Speed
            && (self.live_status.as_ref().is_some_and(|s| s.network_enabled)
                || self
                    .ui_graph
                    .as_ref()
                    .is_some_and(|g| g.speed_disabled != 0))
        {
            return None;
        }
        Some(target)
    }
    // Disabled speed buttons still participate in the original caption lookup.
    fn time_hover_target(
        &self,
        assets: &crate::time_panel::Assets,
        point: [f32; 2],
        auction: bool,
    ) -> Option<crate::time_panel::Button> {
        let target = assets.button_in_mode(point, auction)?;
        let Some(g) = &self.ui_graph else {
            return Some(target);
        };
        use camera_live::ui_graph::PanelId;
        match target {
            crate::time_panel::Button::Options | crate::time_panel::Button::ScenarioReminder => {
                g.input(PanelId::Clock).then_some(target)
            }
            crate::time_panel::Button::Manager | crate::time_panel::Button::Speed => {
                g.input(PanelId::E).then_some(target)
            }
        }
    }
    /// A press of the clock's Options button is in progress.
    pub(super) fn options_button_pressed(&self) -> bool {
        self.time_pressed == Some(crate::time_panel::Button::Options)
    }
    /// Whether this left-button edge belongs to the clock's Options button:
    /// a press over it, or the release of a press that began on it.
    pub(super) fn options_button_input(&self, assets: &crate::time_panel::Assets) -> bool {
        if self._fresh_session.is_none()
            || !self
                .live_status
                .as_ref()
                .is_some_and(|status| status.time_display.visible)
        {
            return false;
        }
        if self.options_button_pressed() {
            return true;
        }
        let auction = self
            .live_status
            .as_ref()
            .is_some_and(|status| status.auction.is_some());
        self.pointer
            .map(|p| p.map(|v| v as f32 * 0.5))
            .and_then(|point| self.time_target(assets, point, auction))
            == Some(crate::time_panel::Button::Options)
    }
    /// Ordinary city panel children share the 43e310 focus/dwell owner.
    pub(super) fn panel_tooltip(
        &self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
    ) -> Option<(camera_live::focus::ChildKey, u32)> {
        use camera_live::{focus::ChildKey, ui_graph::PanelId};
        let enabled_business_child = !self.strategic
            && self.details_visible
            && self.operations.building.is_some()
            && self
                .operations
                .caption_at(
                    menu.business_assets(),
                    self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                )
                .is_some_and(|(target, _)| {
                    let control = if target < 6 {
                        9 + target as u32
                    } else {
                        15 + (target - 100) as u32
                    };
                    self.live_status
                        .as_ref()
                        .is_some_and(|s| s.tutorial_enabled_controls.contains(&control))
                });
        if self.toolbar_right_held
            || !self.city_layers().hud_visible()
            || self.settings_visible()
            || self.save_visible()
            || self.planning.is_some()
            || self.adjustment.is_some()
            || self.auction.scene.is_some()
            || self.chat_panel.open
            || self.prompts.blocks_controls() && !enabled_business_child
            || self.market_share_captures_pointer()
        {
            return None;
        }
        let point = self.pointer?;
        if self.prompts.request().is_some()
            && (self.prompts.input_captured()
                || menu.prompt_assets().input_occupied(
                    point.map(|v| v as f32 * 0.5),
                    self.live_status
                        .as_ref()
                        .map_or([0.; 2], |s| s.tutorial_interaction.prompt_offset()),
                ))
        {
            return None;
        }
        // 48dd40 re-enables a single control after 48dca0 disables the tree.
        // 43e800 tests that child's byte, including the packed toggle (4276b2).
        if !self.city_view() && self.comparison_cursor_hover(menu) {
            return self
                .comparison
                .as_ref()?
                .toggle_tooltip_at(menu.comparison_assets(), point)
                .map(|id| (ChildKey::ComparisonToggle, id));
        }
        if self
            .live_status
            .as_ref()
            .is_some_and(|s| s.tutorial_controls.all_disabled)
            && !enabled_business_child
        {
            return None;
        }
        if self.main_panel_visible() && (self.ui_graph.is_none() || self.graph_input(PanelId::A)) {
            if self.over_details() {
                return Some((
                    ChildKey::MainToggle,
                    if self.details_visible { 2 } else { 1 },
                ));
            }
            if !self.strategic
                && self.main_body_active()
                && self.operations.building.is_some()
                && let Some((target, id)) = self
                    .operations
                    .caption_at(menu.business_assets(), Some(point.map(|v| v as f32 * 0.5)))
            {
                let control = if target < 6 {
                    9 + target as u32
                } else {
                    15 + (target - 100) as u32
                };
                if self.live_status.as_ref().is_none_or(|s| {
                    !s.tutorial_session || s.tutorial_enabled_controls.contains(&control)
                }) {
                    return Some((ChildKey::BusinessControl(target), id));
                }
            }
            if !self.strategic && self.main_body_active() && self.operations.building.is_none() {
                let tab = self.utility_category(blocks).and_then(|category| {
                    menu.locator_assets().property_tab_tooltip_at(
                        &self.utility_report,
                        point,
                        self.block_information.as_ref()?,
                        category,
                    )
                });
                if let Some((index, id)) = tab
                    && self.live_status.as_ref().is_none_or(|s| {
                        !s.tutorial_session
                            || s.tutorial_enabled_controls.contains(&(15 + index as u32))
                    })
                {
                    return Some((ChildKey::MainTab(index), id));
                }
            }
        }
        None
    }
    /// The clock's Card (4281e0), bottom graph (425120), and compass
    /// (425400) use the same secondary-focus path as the speed control.
    /// Disabled Card actions still retain their hover caption.
    pub(super) fn hud_tooltip(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
    ) -> Option<(camera_live::focus::ChildKey, u32)> {
        use camera_live::{focus::ChildKey, ui_graph::PanelId};
        if self.toolbar_right_held
            || !self.city_layers().hud_visible()
            || self.settings_visible()
            || self.save_visible()
            || self.prompts.request().is_some()
        {
            return None;
        }
        if let Some((button, id)) = self.time_tooltip(time) {
            return Some((ChildKey::Time(button), id));
        }
        if self.auction_toggle_hover(menu) {
            // The strip's button shares the open/close captions of the main
            // and comparison panels.
            return Some((
                ChildKey::AuctionToggle,
                if self.auction_notice.expanded() { 2 } else { 1 },
            ));
        }
        if self
            .live_status
            .as_ref()
            .is_some_and(|s| s.time_display.visible)
            && (self.ui_graph.is_none() || self.graph_input(PanelId::Clock))
            && let (Some(menu), Some(point)) = (menu, self.pointer)
            && crate::tooltip::hud_card_at(menu.card_assets().entry, point)
        {
            return Some((ChildKey::Card, 1489));
        }
        if !self.over_navigation() {
            return None;
        }
        // A live graph keeps its installed mode caption. Imported saves use
        // the same City/Block mode carried by their retained presentation.
        let identifier = if self.ui_graph.is_some() {
            self.camera_navigation.as_ref()?.compass_identifier()
        } else if self.city_view() {
            1143
        } else {
            1142
        };
        Some((ChildKey::Compass, identifier))
    }
    /// The pointer is over the auction announcement's open/close button and
    /// the strip admits input: the same gates as its click target.
    pub(super) fn auction_toggle_hover(&self, menu: Option<&crate::menu::Menu>) -> bool {
        let Some(menu) = menu else {
            return false;
        };
        !(self.auction_visible()
            || self.planner_open()
            || self.chat_panel.open
            || self.options_visible()
            || self.save_visible()
            || self.settings_visible()
            || self.toolbar_right_held
            || self.prompts.blocks_controls()
            || self
                .live_status
                .as_ref()
                .is_some_and(|s| s.tutorial_controls.all_disabled))
            && self.auction_notice.over_button(
                menu.auction_notice_assets(),
                self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
            )
    }
    pub(super) fn time_tooltip(
        &self,
        assets: &crate::time_panel::Assets,
    ) -> Option<(crate::time_panel::Button, u32)> {
        if self.toolbar_right_held
            || self.options_visible()
            || self.settings_visible()
            || self.save_visible()
            || self.stats_requested
            || self.prompts.request().is_some()
            || self.market_share_captures_pointer()
            || self.live_status.as_ref().is_none_or(|s| {
                !s.time_display.visible || s.stats.is_some() || s.tutorial_controls.all_disabled
            })
        {
            return None;
        }
        let point = self.pointer?.map(|v| v as f32 * 0.5);
        let auction = self
            .live_status
            .as_ref()
            .is_some_and(|s| s.auction.is_some());
        let target = self.time_hover_target(assets, point, auction)?;
        let status = self.live_status.as_ref()?;
        let speed = self.time_panel.displayed_speed().unwrap_or(status.speed);
        target.tooltip(speed).map(|id| (target, id))
    }
    pub(super) fn time_occupied(
        &self,
        assets: &crate::time_panel::Assets,
        point: [f32; 2],
        auction: bool,
    ) -> bool {
        let Some(g) = &self.ui_graph else {
            return assets.contains_in_mode(point, auction);
        };
        if !assets.contains_in_mode(point, auction) {
            return false;
        }
        match assets.button_in_mode(point, auction) {
            Some(crate::time_panel::Button::Speed | crate::time_panel::Button::Manager) => {
                g.input(camera_live::ui_graph::PanelId::E)
            }
            _ => g.input(camera_live::ui_graph::PanelId::Clock),
        }
    }
    pub(super) fn secondary_enabled(&self) -> bool {
        self.ui_graph
            .as_ref()
            .is_none_or(|g| g.group_enabled(camera_live::navigation::Group::Secondary))
    }
    pub(super) fn options_visible(&self) -> bool {
        self.secondary_enabled() && self.game_options.open
    }
    pub(super) fn save_visible(&self) -> bool {
        self.secondary_enabled() && self.save_dialog.visible
    }
    /// Whether an 88c0d4 confirmation is raised into the secondary group:
    /// Save Game's Overwrite or Delete, or Options Quit.
    pub(super) fn secondary_confirmation_open(&self) -> bool {
        self.save_visible() && self.save_dialog.generic_prompt().is_some()
            || self.options_visible() && self.game_options.quit_prompt.request().is_some()
    }
    /// Advance the secondary group's fade to the worker's interface samples.
    pub(super) fn observe_secondary_fade(&mut self, interface_ticks: u64) {
        let modal = self.secondary_confirmation_open();
        self.secondary_fade.observe(interface_ticks, modal);
    }
    pub(super) fn settings_visible(&self) -> bool {
        self.secondary_enabled() && self.settings_menu.page.is_some()
    }
    pub(super) fn auction_visible(&self) -> bool {
        self.auction.scene.is_some()
            && self
                .ui_graph
                .as_ref()
                .is_none_or(|g| g.group_enabled(camera_live::navigation::Group::Tertiary))
    }
    pub(super) fn graph_input(&self, id: camera_live::ui_graph::PanelId) -> bool {
        self.ui_graph.as_ref().is_some_and(|graph| graph.input(id))
    }
    pub(super) fn graph_body(&self, id: camera_live::ui_graph::PanelId) -> bool {
        self.ui_graph.as_ref().is_some_and(|graph| graph.body(id))
    }
    pub(super) fn normal_star_detail(&self) -> Option<u8> {
        (self.result.is_none()
            && self.result_pending.is_none()
            && !self
                .live_status
                .as_ref()
                .is_some_and(|status| status.result_request.is_some()))
        .then_some(self.settings_menu.graphics.detail)
    }
    pub(super) fn open_options(&mut self) -> Result<(), String> {
        if self
            .live_status
            .as_ref()
            .is_some_and(|status| status.result_notice)
        {
            return Ok(());
        }
        self.cancel_navigator_input()?;
        self.game_options
            .open(self.live_status.as_ref().is_some_and(|s| s.running));
        // Before the first worker status, keep Save inert; authoritative
        // tutorial state refreshes the row as soon as Status arrives.
        self.game_options.set_save_disabled(true);
        self.options_ack.cancel();
        if let Some(sender) = &self._fresh_session {
            let (reply, result) = mpsc::channel();
            sender
                .stall_send(
                    FreshRequest::Options { open: true, reply },
                    openmt2001::stall_site!("channel send"),
                )
                .map_err(|e| e.to_string())?;
            self.options_ack.begin(true, result);
        }
        // Status carries drained, exactly-once prompt events. Retain its
        // receiver across menu transitions, then request current state again.
        self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
        self.chat_panel.cancel_press();
        self.keys = [false; 4];
        self.taps = [false; 4];
        self.drag = [0; 2];
        self.mouse_buttons = [false; 2];
        Ok(())
    }
    pub(super) fn close_options(&mut self) -> Result<(), String> {
        self.game_options.close();
        self.options_ack.cancel();
        if let Some(sender) = &self._fresh_session {
            let (reply, result) = mpsc::channel();
            sender
                .stall_send(
                    FreshRequest::Options { open: false, reply },
                    openmt2001::stall_site!("channel send"),
                )
                .map_err(|e| e.to_string())?;
            self.options_ack.begin(false, result);
        }
        self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
        Ok(())
    }
    pub(super) fn queue_camera_event(
        &mut self,
        event: camera_producer::Event,
        building: Option<camera_producer::ExpectedBuilding>,
        adjustment: Option<crate::business_adjustment::State>,
        open_adjustment: bool,
    ) -> Result<&mut camera_producer::Pending, String> {
        self.queue_camera_event_with_picks(event, building, adjustment, open_adjustment, Vec::new())
    }
    pub(super) fn queue_camera_event_with_picks(
        &mut self,
        event: camera_producer::Event,
        building: Option<camera_producer::ExpectedBuilding>,
        adjustment: Option<crate::business_adjustment::State>,
        open_adjustment: bool,
        picks: Vec<crate::tutorial_two_interaction::Pick>,
    ) -> Result<&mut camera_producer::Pending, String> {
        // Compass retains resident follow; scene actors retire it only after
        // the worker admits their related building. Alt+F (0x4ba8bf) only seeds
        // the flight origin and selects kind 0: the committed resident, its
        // panel and the stored follow target all stay.
        if !matches!(
            event,
            camera_producer::Event::Compass { .. }
                | camera_producer::Event::FreeCamera
                | camera_producer::Event::Actor {
                    origin: camera_producer::ActorOrigin::Scene
                        | camera_producer::ActorOrigin::Action,
                    ..
                }
        ) {
            self.close_citizen()?;
        }
        let turn = camera_producer::Turn {
            epoch: self
                .camera_epoch
                .ok_or("Camera UI has no actual Session origin")?,
            building,
        };
        let sender = self
            ._fresh_session
            .as_ref()
            .ok_or("Camera UI Session closed")?;
        if picks.is_empty() {
            camera_producer::enqueue(
                &mut self.camera_turns,
                sender,
                turn,
                event,
                adjustment,
                open_adjustment,
            )?;
        } else {
            camera_producer::enqueue_with_picks(
                &mut self.camera_turns,
                sender,
                turn,
                event,
                adjustment,
                open_adjustment,
                picks,
            )?;
        }
        Ok(self.camera_turns.back_mut().expect("enqueued camera turn"))
    }
    pub(super) fn queue_actor_camera(
        &mut self,
        selected: crate::selection::Hit,
        assets: &crate::selection::Assets,
        origin: camera_producer::ActorOrigin,
        adjustment: Option<crate::business_adjustment::State>,
        open_adjustment: bool,
    ) -> Result<&mut camera_producer::Pending, String> {
        let expected = camera_producer::identity_for_hit(&self.scene, assets, selected)?;
        self.queue_camera_event(
            camera_producer::Event::Actor {
                selected,
                auto_rotate: self.settings_menu.gameplay.auto_rotate,
                origin,
            },
            Some(expected),
            adjustment,
            open_adjustment,
        )
    }
    pub(super) fn commit_camera(&mut self) {
        if let Some(producer) = &mut self.camera_producer {
            match producer.commit(self.camera, if self.strategic { 3 } else { 0 }) {
                Ok(()) => {}
                // One refused commit: the producer logged it and kept the
                // previous camera. Saving and the game carry on.
                Err(camera_producer::CommitError::Refused(_)) => {}
                Err(camera_producer::CommitError::Broken(error)) => {
                    self.game_options.set_save_disabled(true);
                    self.save_dialog.fail(format!("Save failed: {error}"));
                }
            }
        }
    }
    /// The one route from an admitted camera key edge (0x4ba580) to its
    /// transaction, shared by the live window and the input tests.
    pub(super) fn apply_camera_action(
        &mut self,
        action: super::camera_keys::Action,
        strategic: CameraSample,
        selection: &crate::selection::Assets,
    ) {
        use super::camera_keys::Action;
        match action {
            // The compass transaction owns both raw records and the return pose.
            Action::CityView => self.toggle_navigation_camera(strategic),
            Action::ParentBlock => self.focus_parent_block(selection),
            Action::NextResident => self.citizen.queue_next(),
            Action::FreeCamera => {
                if let Err(error) =
                    self.queue_camera_event(camera_producer::Event::FreeCamera, None, None, false)
                {
                    self.save_dialog.message = Some(error);
                }
            }
        }
    }
    pub(super) fn toggle_navigation(&mut self, navigation: &crate::navigation::Navigation) {
        self.toggle_navigation_camera(navigation.camera);
    }
    pub(super) fn toggle_navigation_camera(&mut self, strategic: CameraSample) {
        if self.camera_producer.is_some() {
            let post = self.camera_control_post(73);
            match self.queue_camera_event(
                camera_producer::Event::Compass { strategic },
                None,
                None,
                false,
            ) {
                Ok(pending) => pending.posts.extend(post),
                Err(error) => self.save_dialog.message = Some(error),
            }
            return;
        }
        if let Some(locator) = &mut self.locator {
            locator.cancel_press();
        }
        let current = camera_producer::Controls::read(self);
        if let Some(normal) = self.return_camera.take() {
            let selected = self.selected;
            normal.put(self);
            self.selected = selected;
            self.strategic = false;
        } else {
            self.return_camera = Some(current);
            self.hide_adjustment();
            self.planning = None;
            self.planning_pending = None;
            self.camera = strategic;
            self.selected = None;
            self.strategic = true;
        }
        self.commit_camera();
        self.send_tutorial_control(73);
        self.hovered = None;
        self.title_state = None;
        self.reframe_pending = true;
        self.taps = [false; 4];
        self.drag = [0; 2];
    }
    pub(super) fn apply_tutorial_camera(
        &mut self,
        action: crate::live_host::TutorialCameraAction,
        selection: &crate::selection::Assets,
        navigation: &crate::navigation::Navigation,
    ) -> Result<(), String> {
        use crate::live_host::TutorialCameraAction;
        if self.camera_producer.is_some() {
            match action {
                TutorialCameraAction::Mode {
                    mode: mode @ (3 | 6),
                    ..
                } => {
                    self.queue_camera_event(
                        camera_producer::Event::ScriptKind(mode),
                        None,
                        None,
                        false,
                    )?;
                }
                TutorialCameraAction::Mode {
                    mode: mode @ (11 | 15),
                    target,
                } => {
                    let event = if mode == 11 {
                        camera_producer::Event::ScriptDistrict {
                            center: selection.camera_district_center(target)?,
                            district: target,
                        }
                    } else {
                        camera_producer::Event::ScriptOrbit {
                            center: selection
                                .camera_block_initialization(target, 0, 0)?
                                .actor_translation,
                        }
                    };
                    self.queue_camera_event(event, None, None, false)?;
                }
                TutorialCameraAction::Mode { mode: 12, target } => {
                    self.queue_camera_event(
                        camera_producer::Event::script_block(target, selection)?,
                        None,
                        None,
                        false,
                    )?;
                }
                TutorialCameraAction::Mode { mode: 13, target } => {
                    let index = self
                        .scene
                        .inspection_buildings
                        .iter()
                        .position(|b| {
                            b.business().is_some_and(|b| b.slot == target as usize)
                                || b.initialized_apartment
                                    .as_ref()
                                    .is_some_and(|b| b.slot == target as usize)
                        })
                        .ok_or("Tutorial live building identity not presented")?;
                    let b = &self.scene.inspection_buildings[index];
                    let hit = inspection_hit(&selection.blocks, b.category, Some(index))
                        .ok_or("Tutorial category identity missing")?;
                    self.queue_actor_camera(
                        hit,
                        selection,
                        camera_producer::ActorOrigin::Tutorial,
                        None,
                        false,
                    )?;
                }
                TutorialCameraAction::PlanView => {
                    self.queue_camera_event(
                        camera_producer::Event::ChooseView {
                            mode: 3,
                            strategic: navigation.camera,
                        },
                        None,
                        None,
                        false,
                    )?;
                }
                TutorialCameraAction::CityView => {
                    self.queue_camera_event(
                        camera_producer::Event::ChooseView {
                            mode: 0,
                            strategic: navigation.camera,
                        },
                        None,
                        None,
                        false,
                    )?;
                }
                TutorialCameraAction::Mode { mode, target } => {
                    return Err(format!(
                        "Unsupported tutorial camera mode{mode} target{target}"
                    ));
                }
            }
            return Ok(());
        }
        match action {
            TutorialCameraAction::Mode { mode: 12, target } => {
                let category = selection
                    .blocks
                    .iter()
                    .position(|block| block.id == target as usize)
                    .ok_or_else(|| format!("tutorial block {target} leaves original board"))?;
                self.focus_category(category, selection);
            }
            TutorialCameraAction::PlanView => {
                // SetPlanView calls choose_view(3), not the compass's4baf10
                // copy transaction. Its unjoined raw boundary cannot invent S.
                self.return_camera = Some(camera_producer::Controls::read(self));
                self.camera = navigation.camera;
                self.selected = None;
                self.strategic = true;
                self.reframe_pending = true;
            }
            TutorialCameraAction::CityView => {
                self.inertia = openmt2001::camera::BlockCameraInertia::new(
                    self.camera.eye,
                    self.camera.target,
                );
                self.strategic = false;
                self.return_camera = None;
                self.reframe_pending = true;
            }
            TutorialCameraAction::Mode { mode: 13, target } => {
                // Native 4d9d80 interprets target as a business slot, then
                // 462f30 resolves its parent building before 4c3a20 frames it.
                let building_index = self
                    .scene
                    .inspection_buildings
                    .iter()
                    .position(|building| {
                        building
                            .initialized_business
                            .as_ref()
                            .is_some_and(|business| business.slot == target as usize)
                            || building
                                .saved_business
                                .as_ref()
                                .is_some_and(|business| business.slot == target as usize)
                    })
                    .ok_or_else(|| {
                        format!("tutorial business {target} has no rendered building")
                    })?;
                let building = &self.scene.inspection_buildings[building_index];
                let hit =
                    inspection_hit(&selection.blocks, building.category, Some(building_index))
                        .ok_or("tutorial building category leaves original board")?;
                let category = hit.category;
                let (controls, angle) = crate::navigation::building_entry(
                    selection.blocks[category].center,
                    [building.translation[0], building.translation[2]],
                    building.camera_entrance,
                    building.kind == 2,
                    self.controls.angle,
                    self.building_angle,
                )
                .ok_or("tutorial building camera lacks original entrance")?;
                self.selected = Some(hit);
                self.inertia = openmt2001::camera::BlockCameraInertia::new(
                    self.camera.eye,
                    self.camera.target,
                );
                self.controls = controls;
                self.building_angle = angle;
                self.building_camera = true;
                self.strategic = false;
                self.return_camera = None;
                self.reframe_pending = true;
            }
            TutorialCameraAction::Mode { mode, target } => {
                return Err(format!(
                    "tutorial camera mode {mode} target {target} is unsupported"
                ));
            }
        }
        self.keys = [false; 4];
        self.taps = [false; 4];
        self.drag = [0; 2];
        self.mouse_buttons = [false; 2];
        self.commit_camera();
        Ok(())
    }
    pub(super) fn camera_control_post(&self, id: u32) -> Option<camera_producer::Post> {
        (self.live_status.as_ref().is_some_and(|status| {
            status.failure.is_none() && status.tutorial_enabled_controls.contains(&id)
        }) && self._fresh_session.is_some())
        .then_some(camera_producer::Post::TutorialControl(id))
    }
    pub(super) fn send_tutorial_control(&mut self, id: u32) {
        if self.live_status.as_ref().is_some_and(|status| {
            status.failure.is_none() && status.tutorial_enabled_controls.contains(&id)
        }) && let Some(sender) = &self._fresh_session
        {
            let _ = sender.stall_send(
                FreshRequest::TutorialControl(id),
                openmt2001::stall_site!("channel send"),
            );
            self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
        }
    }
    pub(super) fn send_tutorial_producer(&mut self, control: u32, event: u32) {
        if self
            .live_status
            .as_ref()
            .is_some_and(|s| s.tutorial_enabled_controls.contains(&control))
            && let Some(sender) = &self._fresh_session
        {
            let _ = sender.stall_send(
                FreshRequest::TutorialProducer { control, event },
                openmt2001::stall_site!("channel send"),
            );
            self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
        }
    }
    pub(super) fn send_tutorial_pick(&mut self, pick: crate::tutorial_two_interaction::Pick) {
        if let Some(sender) = &self._fresh_session {
            let _ = sender.stall_send(
                FreshRequest::TutorialPick(pick),
                openmt2001::stall_site!("channel send"),
            );
            self.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
        }
    }
    /// Shared by the business panel's parent-block control and Home (manual p49).
    pub(super) fn focus_parent_block(&mut self, selection: &crate::selection::Assets) {
        let Some(hit) = self.selected.filter(|hit| hit.building.is_some()) else {
            return;
        };
        if self.camera_producer.is_some() {
            let post = self.camera_control_post(14);
            match self.queue_camera_event(
                camera_producer::Event::select_block(hit.category, selection),
                None,
                None,
                false,
            ) {
                Ok(pending) => pending.posts.extend(post),
                Err(error) => self.save_dialog.message = Some(error),
            }
        } else {
            self.focus_category(hit.category, selection);
            self.send_tutorial_control(14);
        }
    }
    /// 0x42de00 commits the linked property after leaving City View, then
    /// sends its tutorial callback after the camera/UI transaction completes.
    pub(super) fn service_locator_property_selection(
        &mut self,
        selection: &crate::selection::Assets,
    ) -> Result<(), String> {
        let Some(category) = self
            .locator
            .as_mut()
            .and_then(|l| l.take_category_selection())
        else {
            return Ok(());
        };
        let Some(hit) = inspection_hit(&selection.blocks, category, None) else {
            return Ok(());
        };
        if self.camera_producer.is_some() {
            self.queue_camera_event(
                camera_producer::Event::Block {
                    category: category as u32,
                    selected: hit,
                    origin: camera_producer::BlockOrigin::Locator,
                },
                None,
                None,
                false,
            )?
            .posts
            .push(camera_producer::Post::TutorialLink);
        } else {
            self.focus_category(hit.category, selection);
            self.finish_locator_property_selection();
            if let Some(sender) = &self._fresh_session {
                sender
                    .send(FreshRequest::TutorialLink)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    fn finish_locator_property_selection(&mut self) {
        self.operations = Default::default();
        if let Some(status) = &mut self.live_status {
            status.player_panels[0] = true;
        }
        if let Some(locator) = &mut self.locator {
            locator.cancel_press();
        }
    }
    pub(super) fn focus_category(&mut self, category: usize, selection: &crate::selection::Assets) {
        self.focus_category_inner(category, selection, false);
    }
    pub(super) fn focus_property_title(
        &mut self,
        category: usize,
        selection: &crate::selection::Assets,
    ) {
        self.focus_category_inner(category, selection, true);
    }
    fn focus_category_inner(
        &mut self,
        category: usize,
        selection: &crate::selection::Assets,
        retain_yaw: bool,
    ) {
        if self.camera_producer.is_some() {
            if let Err(error) = self.queue_camera_event(
                camera_producer::Event::select_block(category, selection),
                None,
                None,
                false,
            ) {
                self.save_dialog.message = Some(error);
            }
            return;
        }
        self.selected = Some(crate::selection::Hit {
            category,
            building: None,
        });
        self.inertia =
            openmt2001::camera::BlockCameraInertia::new(self.camera.eye, self.camera.target);
        let center = selection.center(category);
        self.controls = if retain_yaw {
            crate::navigation::block_reselection(self.controls, center)
        } else {
            crate::navigation::block_entry(center)
        };
        self.building_camera = false;
        self.strategic = false;
        self.return_camera = None;
        self.reframe_pending = true;
        self.title_state = None;
        self.hovered = None;
        self.adjustment = None;
        self.keys = [false; 4];
        self.taps = [false; 4];
        self.drag = [0; 2];
        self.commit_camera();
    }
    pub(super) fn reply_human_dialog(
        &mut self,
        response: crate::human_dialog::Reply,
    ) -> Result<(), String> {
        let sender = self
            ._fresh_session
            .as_ref()
            .ok_or("Human dialog has no live session")?;
        let (reply, answer) = mpsc::channel();
        sender
            .stall_send(
                FreshRequest::HumanDialog(response, reply),
                openmt2001::stall_site!("channel send"),
            )
            .map_err(|e| e.to_string())?;
        self.prompt_reply = Some(answer);
        Ok(())
    }
    pub(super) fn dismiss_prompt(&mut self, id: u32) -> Result<(), String> {
        let sender = self
            ._fresh_session
            .as_ref()
            .ok_or("prompt has no live session")?;
        let (reply, answer) = mpsc::channel();
        sender
            .stall_send(
                FreshRequest::DismissPrompt(id, Some(reply)),
                openmt2001::stall_site!("channel send"),
            )
            .map_err(|e| e.to_string())?;
        self.prompt_reply = Some(answer);
        Ok(())
    }
    pub(super) fn ordinary_toolbar_category(
        &self,
        blocks: &[openmt2001::board::Block],
    ) -> Option<usize> {
        if self.strategic
            || self.operations.building.is_some()
            || !self.selected.is_some_and(|hit| hit.building.is_none())
        {
            return None;
        }
        self.utility_category(blocks).filter(|&category| {
            self.block_information.as_ref().is_some_and(|report| {
                report.available(category) && report.categories[category].is_some()
            })
        })
    }
    pub(super) fn toolbar_policy(
        &self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
        input: bool,
    ) -> Option<crate::locator::toolbar_collapse::Policy> {
        use crate::locator::toolbar_collapse::Action;
        let resident = self.citizen.active.as_ref().filter(|_| !self.strategic);
        let category = if let Some(active) = resident {
            blocks.len() + active.snapshot.query.id
        } else {
            self.ordinary_toolbar_category(blocks)?
        };
        let mut shown = self.main_panel_visible()
            && !self.game_options.open
            && self.planning.is_none()
            && self.adjustment.is_none();
        let mut allowed = Action::ALL.map(|a| {
            self.live_status.as_ref().is_none_or(|s| {
                !s.tutorial_session || s.tutorial_enabled_controls.contains(&a.tutorial())
            })
        });
        if input {
            shown &= !self.toolbar_right_held
                && self.settings_menu.page.is_none()
                && !self.save_dialog.visible
                && !self.stats_requested
                && !self.live_status.as_ref().is_some_and(|s| s.stats.is_some())
                && self.planning_pending.is_none()
                && self.auction.scene.is_none();
            let pointer = self.pointer.map(|p| p.map(|v| v as f32 * 0.5));
            let [l, t, r, b] = menu.card_assets().entry;
            let entry_hit = pointer.is_some_and(|[x, y]| x >= l && x <= r && y >= t && y <= b);
            if entry_hit
                || self.card_input.captured()
                || self.live_status.as_ref().is_some_and(|s| s.card.is_some())
                    && menu.card_assets().contains(pointer)
            {
                shown = false;
            }
            if self.prompts.request().is_some() {
                let occupied = self.prompts.input_captured()
                    || self.pointer.is_some_and(|p| {
                        menu.prompt_assets().input_occupied(
                            p.map(|v| v as f32 * 0.5),
                            self.live_status
                                .as_ref()
                                .map_or([0.; 2], |s| s.tutorial_interaction.prompt_offset()),
                        )
                    });
                shown &= !occupied;
                if self.prompts.blocks_controls() {
                    for a in Action::ALL {
                        allowed[a.index()] &= self
                            .live_status
                            .as_ref()
                            .is_some_and(|s| s.tutorial_enabled_controls.contains(&a.tutorial()));
                    }
                }
            }
            if self
                .live_status
                .as_ref()
                .is_some_and(|s| s.event_list_visible && self.auction.scene.is_none())
                && self
                    .pointer
                    .is_some_and(|p| menu.event_list_assets().contains(p.map(|v| v as f32 * 0.5)))
            {
                shown = false;
            }
        }
        if resident.is_some() {
            return Some(crate::locator::toolbar_collapse::Policy {
                category,
                shown,
                nonzero_kind: false,
                lease_available: false,
                build_allowed: false,
                tutorial_allowed: allowed,
            });
        }
        let build = self.block_information.as_ref()?.build_available[category]
            && self._fresh_session.is_some()
            && !self
                .live_status
                .as_ref()
                .is_some_and(|s| s.auction_locked_categories.contains(&category));
        Some(menu.locator_assets().ordinary_toolbar_policy(
            self.block_information.as_ref()?,
            category,
            shown,
            build,
            allowed,
        ))
    }
    pub(super) fn toolbar_target(
        &self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
    ) -> Option<crate::locator::toolbar_collapse::Action> {
        let policy = self.toolbar_policy(menu, blocks, true)?;
        policy.target(self.toolbar_bounds, self.pointer?.map(|v| v as f32 * 0.5))
    }
    pub(super) fn toolbar_tooltip(
        &self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
    ) -> Option<crate::locator::toolbar_collapse::Action> {
        let policy = self.toolbar_policy(menu, blocks, true)?;
        policy.caption_target(self.toolbar_bounds, self.pointer?.map(|v| v as f32 * 0.5))
    }
    /// 43e800 admits individually enabled children even after DisableAllControls.
    fn comparison_cursor_hover(&self, menu: &crate::menu::Menu) -> bool {
        self.statistics_visible()
            && (self.ui_graph.is_none()
                || self.graph_input(camera_live::ui_graph::PanelId::Comparison))
            && self.comparison.as_ref().is_some_and(|view| {
                let enabled = self.live_status.as_ref().and_then(|s| {
                    (s.tutorial_session || s.tutorial_controls.all_disabled)
                        .then_some(s.tutorial_enabled_controls.as_slice())
                });
                view.enabled_cursor_hover(menu.comparison_assets(), self.pointer, enabled)
            })
    }
    /// Modal controls take precedence over the retained world hover, including
    /// Options opened over an auction. Both cursor implementations use this.
    pub(super) fn modal_control_cursor(
        &self,
        assets: &crate::game_options::Assets,
    ) -> Option<bool> {
        if self.options_visible() && !self.settings_visible() && !self.save_visible() {
            return Some(
                !self.toolbar_right_held
                    && self.game_options.enabled_cursor_hover(
                        assets,
                        self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    ),
            );
        }
        if self.settings_visible() || self.save_visible() {
            return None;
        }
        if !self.city_layers().hud_visible()
            || self.chat_panel.open
            || self.market_share_captures_pointer()
        {
            return None;
        }
        if let Some(planning) = &self.planning {
            let allowed = self.live_status.as_ref().is_none_or(|status| {
                !(status.tutorial_session || status.tutorial_controls.all_disabled)
                    || planning
                        .tutorial_input_control_at()
                        .is_some_and(|id| status.tutorial_enabled_controls.contains(&id))
            });
            // Outside the buttons the footprint placement still uses the world cursor.
            return (allowed && !self.toolbar_right_held && planning.enabled_cursor_hover())
                .then_some(true);
        }
        if let Some(adjustment) = &self.adjustment {
            let allowed = self.live_status.as_ref().is_none_or(|status| {
                !(status.tutorial_session || status.tutorial_controls.all_disabled)
                    || adjustment
                        .tutorial_hover_control()
                        .is_some_and(|id| status.tutorial_enabled_controls.contains(&id))
            });
            return Some(
                allowed && !self.toolbar_right_held && adjustment.click_target().is_some(),
            );
        }
        None
    }
    /// Enabled HUD children request the shared control cursor (0x425120,
    /// 0x4281e0, 0x442760), using the same targets as pointer input.
    pub(super) fn hud_control_cursor_hover(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
    ) -> bool {
        if !self.city_layers().hud_visible()
            || self.options_visible()
            || self.settings_visible()
            || self.save_visible()
            || self.toolbar_right_held
            || self.chat_panel.open
            || self.stats_requested
            || self.market_share_captures_pointer()
            || self.live_status.as_ref().is_some_and(|s| s.stats.is_some())
        {
            return false;
        }
        let prompt_occupied = self.prompts.request().is_some()
            && (self.prompts.input_captured()
                || menu.is_some_and(|menu| {
                    self.pointer.is_some_and(|point| {
                        menu.prompt_assets().input_occupied(
                            point.map(|v| v as f32 * 0.5),
                            self.live_status
                                .as_ref()
                                .map_or([0.; 2], |s| s.tutorial_interaction.prompt_offset()),
                        )
                    })
                }));
        if prompt_occupied {
            return false;
        }
        let prompt_blocks = self.prompts.blocks_controls();
        if self.auction_toggle_hover(menu) {
            return true;
        }
        let disabled = self
            .live_status
            .as_ref()
            .is_some_and(|s| s.tutorial_session || s.tutorial_controls.all_disabled);
        if self.over_navigation()
            && self.auction.scene.is_none()
            && (!(disabled || prompt_blocks)
                || self
                    .live_status
                    .as_ref()
                    .is_some_and(|s| s.tutorial_enabled_controls.contains(&73)))
            && crate::cursor::control_hover(
                self.navigation_bounds,
                self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
            )
        {
            return true;
        }
        if !self
            .live_status
            .as_ref()
            .is_some_and(|s| s.time_display.visible)
        {
            return false;
        }
        let auction = self
            .live_status
            .as_ref()
            .is_some_and(|s| s.auction.is_some());
        let pointer = self.pointer.map(|p| p.map(|v| v as f32 * 0.5));
        pointer
            .and_then(|point| self.time_target(time, point, auction))
            .is_some_and(|button| {
                button == crate::time_panel::Button::Options
                    || !prompt_blocks
                        && self
                            .live_status
                            .as_ref()
                            .is_none_or(|s| !s.tutorial_controls.all_disabled)
            })
            || (!auction
                && !prompt_blocks
                && self
                    .live_status
                    .as_ref()
                    .is_none_or(|s| !s.tutorial_controls.all_disabled)
                && (self.ui_graph.is_none()
                    || self.graph_input(camera_live::ui_graph::PanelId::Clock))
                && self
                    .live_status
                    .as_ref()
                    .is_some_and(|s| s.card_entry.can_open())
                && menu.is_some_and(|menu| {
                    crate::cursor::control_hover(menu.card_assets().entry, pointer)
                }))
    }
    /// All in-city panel children share the widget hover cursor. Keep this
    /// query common to the native arbiter and the retained city's fallback.
    pub(super) fn control_cursor_hover(
        &self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
    ) -> bool {
        use camera_live::ui_graph::PanelId;
        if !self.city_layers().hud_visible()
            || self.settings_visible()
            || self.save_visible()
            || self.toolbar_right_held
            || self.planning.is_some()
            || self.planning_pending.is_some()
            || self.adjustment.is_some()
            || self.auction.scene.is_some()
            || self.market_share_captures_pointer()
        {
            return false;
        }
        if self.chat_panel.open {
            return !self.prompts.blocks_controls()
                && self
                    .live_status
                    .as_ref()
                    .and_then(|s| s.chat.as_ref())
                    .is_some_and(|chat| {
                        self.chat_panel
                            .enabled_cursor_hover(menu.comparison_assets().chat_layout(), chat)
                    });
        }
        // 43e81f..43e838 tests each control's own disabled byte, and 43e870
        // applies its hover cursor. The toolbar policy already checks prompt
        // occupancy and the tutorial's per-control whitelist.
        if self.toolbar_target(menu, blocks).is_some() {
            return true;
        }
        if !self.prompts.blocks_controls() && self.comparison_cursor_hover(menu) {
            return true;
        }
        if self.prompts.blocks_controls()
            || self
                .live_status
                .as_ref()
                .is_some_and(|s| s.tutorial_controls.all_disabled)
        {
            return false;
        }
        let allowed = |id| {
            self.live_status
                .as_ref()
                .is_none_or(|s| !s.tutorial_session || s.tutorial_enabled_controls.contains(&id))
        };
        if self.main_panel_visible() && (self.ui_graph.is_none() || self.graph_input(PanelId::A)) {
            if crate::cursor::control_hover(
                self.detail_bounds,
                self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
            ) {
                return true;
            }
            if self.over_header_strip(menu) {
                return true;
            }
            if !self.strategic && self.main_body_active() {
                if self.operations.building.is_some() {
                    if self.operations.enabled_cursor_hover(
                        menu.business_assets(),
                        self.pointer.map(|p| p.map(|v| v as f32 * 0.5)),
                    ) {
                        return true;
                    }
                } else if let (Some(category), Some(report)) =
                    (self.utility_category(blocks), &self.block_information)
                {
                    let assets = menu.locator_assets();
                    let control = assets.property_tutorial_control_at(
                        &self.utility_report,
                        self.pointer,
                        report,
                        category,
                    );
                    let ordinary_side = self.ordinary_toolbar_category(blocks).is_some()
                        && matches!(control, Some(9..=11));
                    if !ordinary_side
                        && control.is_none_or(allowed)
                        && assets.property_cursor_hover(
                            &self.utility_report,
                            self.pointer,
                            report,
                            category,
                        )
                    {
                        return true;
                    }
                }
            }
        }
        if self.strategic
            && (self.ui_graph.is_none() || self.graph_input(PanelId::C))
            && let Some(locator) = &self.locator
        {
            let assets = menu.locator_assets();
            if locator
                .tutorial_control_at(assets, self.pointer)
                .is_none_or(allowed)
                && locator.enabled_cursor_hover(assets, self.pointer)
            {
                return true;
            }
        }
        false
    }
    /// The open left panel's header strip is the main panel's own title child
    /// (41e1e8): the original gives it the control cursor, with no caption, in
    /// the welcome, block and business states alike.
    fn over_header_strip(&self, menu: &crate::menu::Menu) -> bool {
        self.main_body_active()
            && (!self.strategic || self.locator.as_ref().is_some_and(|l| l.header_visible()))
            && self
                .pointer
                .is_some_and(|point| menu.locator_assets().header_strip_at(point))
    }
    pub(super) fn begin_toolbar_planning(&mut self, category: usize) {
        if let Some(sender) = &self._fresh_session {
            let (reply, result) = mpsc::channel();
            if sender
                .stall_send(
                    FreshRequest::Planning { category, reply },
                    openmt2001::stall_site!("channel send"),
                )
                .is_ok()
            {
                self.planning_pending = Some(result);
                self.send_tutorial_control(11);
            }
        }
    }
    pub(super) fn main_panel_visible(&self) -> bool {
        if !self.city_layers().hud_visible() {
            return false;
        }
        if self.ui_graph.is_some() {
            return self.graph_body(camera_live::ui_graph::PanelId::A);
        }
        self.live_status.as_ref().is_none_or(|s| s.player_panels[0])
    }
    /// Interface mode 3 (4b52f0), the City View. Without an installed
    /// navigation state, the strategic camera flag carries the same mode.
    pub(super) fn city_view(&self) -> bool {
        self.camera_navigation
            .as_ref()
            .map_or(self.strategic, |n| n.mode() == 3)
    }
    pub(super) fn statistics_visible(&self) -> bool {
        if !self.city_layers().hud_visible() {
            return false;
        }
        if self.ui_graph.is_some() {
            return self.graph_body(camera_live::ui_graph::PanelId::Comparison);
        }
        self.live_status.as_ref().is_none_or(|s| s.player_panels[1])
    }
    pub(super) fn over_navigation(&self) -> bool {
        self.city_layers().hud_visible()
            && (self.ui_graph.is_none() || self.graph_input(camera_live::ui_graph::PanelId::E))
            && self.pointer.is_some_and(|[x, y]| {
                let [l, t, r, b] = self.navigation_bounds;
                let x = x as f32 * 0.5;
                let y = y as f32 * 0.5;
                x >= l && x <= r && y >= t && y <= b
            })
    }
    pub(super) fn main_body_active(&self) -> bool {
        self.details_transition.body_active(self.details_visible)
    }
    pub(super) fn detail_scene_index(&self) -> usize {
        let target =
            self.over_details() && !self.toolbar_right_held && self.interface_input_enabled();
        usize::from(self.details_visible) * 3
            + if target && self.details_pressed {
                1
            } else if target {
                2
            } else {
                0
            }
    }
    pub(super) fn over_details(&self) -> bool {
        self.main_panel_visible()
            && self.pointer.is_some_and(|[x, y]| {
                let [l, t, r, b] = self.detail_bounds;
                let x = x as f32 * 0.5;
                let y = y as f32 * 0.5;
                x >= l && x <= r && y >= t && y <= b
            })
    }
    pub(super) fn over_navigator(&self) -> bool {
        self.city_layers().hud_visible()
            && !self.strategic
            && (self.ui_graph.is_none() || self.graph_input(camera_live::ui_graph::PanelId::F))
            && self.pointer.is_some_and(|[x, y]| {
                let [l, t, r, b] = self.navigator_bounds;
                let x = x as f32 * 0.5;
                let y = y as f32 * 0.5;
                x >= l && x <= r && y >= t && y <= b
            })
    }
    pub(super) fn utility_category(&self, blocks: &[openmt2001::board::Block]) -> Option<usize> {
        let selected = self.selected.map(|hit| {
            if hit.building.is_some_and(|i| {
                self.scene
                    .inspection_buildings
                    .get(i)
                    .is_some_and(|building| !building_has_management_link(building))
            }) {
                crate::selection::Hit {
                    category: hit.category,
                    building: None,
                }
            } else {
                hit
            }
        });
        utility_report_category(selected, blocks, self.block_information.as_ref())
    }

    pub(super) fn world_caption_pointer(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
    ) -> Option<[i32; 2]> {
        if !self.city_layers().hud_visible()
            || self.options_visible()
            || self.save_visible()
            || self.settings_visible()
            // 4c2ba0 tests neither disabled controls (48dca0) nor an open
            // script message; those messages only cover their own window.
            || self.prompts.blocks_controls()
            || self.auction_visible()
            || self.chat_panel.open
            || self.market_share_captures_pointer()
        {
            return None;
        }
        self.scene_pointer()
            .filter(|_| !self.world_caption_panel_occupied(time, menu))
    }
    /// Presentation fallback for 4ba68d..4ba6b7's selected UI groups. Use the
    /// existing panel hit regions while the native group graph is absent.
    /// Occupancy skips a world caption update; it is not an empty city pick.
    pub(super) fn world_caption_panel_occupied(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
    ) -> bool {
        self.panel_occupied(time, menu, true)
    }
    /// The UI-lock operand of 0x4c2ba0 (fed by 0x4ba6b2): the pointer is over a
    /// control. An open planner is not a lock; it only skips the world pick.
    pub(super) fn controller_ui_lock(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
    ) -> bool {
        self.panel_occupied(time, menu, false)
    }
    fn panel_occupied(
        &self,
        time: &crate::time_panel::Assets,
        menu: Option<&crate::menu::Menu>,
        planner_blocks: bool,
    ) -> bool {
        let Some(point) = self.pointer.map(|p| p.map(|v| v as f32 * 0.5)) else {
            return false;
        };
        let time_covered = self
            .live_status
            .as_ref()
            .is_some_and(|s| s.time_display.visible)
            && time.contains(point);
        let panel_covered = menu.is_some_and(|menu| {
            self.live_status.as_ref().is_some_and(|s| {
                s.event_list_visible && menu.event_list_assets().contains(point)
                    || s.card.is_some() && menu.card_assets().contains(Some(point))
            }) || self.city_layers().hud_visible()
                && self
                    .auction_notice
                    .covers(menu.auction_notice_assets(), Some(point))
                || message_covers(
                    &self.prompts,
                    menu.prompt_assets(),
                    point,
                    self.live_status
                        .as_ref()
                        .map_or([0.; 2], |s| s.tutorial_interaction.prompt_offset()),
                )
        });
        self.scene_pointer_with(planner_blocks).is_none() || time_covered || panel_covered
    }
    /// 0x4c3a20 hides adjustments when a different world target is committed.
    /// Keep the hidden edit owner alive until its queued edits and Apply reply finish.
    pub(super) fn hide_adjustment(&mut self) {
        if let Some(mut state) = self.adjustment.take() {
            state.cancel_press();
            state.activity = None;
            if !state.request_close() {
                self.retiring_adjustments.push(state);
            }
        }
    }
    pub(super) fn poll_retiring_adjustments(&mut self) {
        let sender = self._fresh_session.as_ref();
        self.retiring_adjustments.retain_mut(|state| {
            !state.poll_edits(|target, action, steps, reply| {
                sender
                    .ok_or("Business session unavailable")?
                    .send(FreshRequest::EditBusiness {
                        target,
                        action,
                        steps,
                        reply,
                    })
                    .map_err(|e| e.to_string())
            })
        });
    }
    pub(super) fn scene_pointer(&self) -> Option<[i32; 2]> {
        self.scene_pointer_with(true)
    }
    /// Whether the build planner (the original's build manager) is open or
    /// opening. 0x4c2ba0 then skips the world pick but still runs its footer.
    pub(super) fn planner_open(&self) -> bool {
        self.planning.is_some() || self.planning_pending.is_some()
    }
    /// The pointer over the city, optionally not counting an open planner as a
    /// UI region. `scene_pointer` treats the planner as covering the city (no
    /// world pick, no caption); the controller's UI-lock operand must not.
    pub(super) fn scene_pointer_with(&self, planner_blocks: bool) -> Option<[i32; 2]> {
        let planner = planner_blocks && self.planner_open();
        if self.pointer.is_none() {
            return self
                .world_pointer
                .filter(|_| !planner && !self.locator_blocked);
        }
        let point = self.pointer.filter(|[x, y]| {
            if self
                .adjustment
                .as_ref()
                .is_some_and(|s| s.contains([*x, *y]) || s.captured())
                || planner
                || (self.statistics_visible()
                    && self
                        .comparison
                        .as_ref()
                        .is_some_and(|c| c.contains([*x, *y])))
                || (self.operations.building.is_some()
                    && self.main_panel_visible()
                    && self.main_body_active()
                    && !self.strategic
                    && *x >= 0
                    && *x <= 392
                    && *y >= 0
                    && *y <= 640)
                || (self.citizen.active.is_some()
                    && self.main_body_active()
                    && *x >= 0
                    && *x <= 392
                    && *y >= 0
                    && *y <= 640)
                || self.locator_blocked
                || self.over_navigation()
                || self.over_details()
                || (self.main_panel_visible()
                    && !self.strategic
                    && self.operations.building.is_none()
                    && self.toolbar_regions.iter().flatten().any(|b| {
                        crate::locator::toolbar_collapse::hit(
                            *b,
                            [*x as f32 * 0.5, *y as f32 * 0.5],
                        )
                    }))
                || self.over_navigator()
            {
                return false;
            }
            self.information
                .iter()
                .filter(|_| self.main_panel_visible() && self.main_body_active() && !self.strategic)
                .all(|(_, [l, t, r, b])| {
                    let x = *x as f32 * 0.5;
                    let y = *y as f32 * 0.5;
                    x < *l || x > *r || y < *t || y > *b
                })
        });
        point.map(|point| self.world_pointer.unwrap_or(point))
    }
}

/// A script message occupies the pointer only over its own window (43bc70).
fn message_covers(
    prompts: &crate::prompt::SharedState,
    assets: &crate::prompt::Assets,
    point: [f32; 2],
    offset: [f32; 2],
) -> bool {
    prompts.request().is_some() && assets.input_occupied(point, offset)
}

#[cfg(test)]
mod message_cover_tests {
    use super::*;
    use openmt2001::lua4::Value;

    #[test]
    fn tutorial_message_covers_only_its_window_and_leaves_controls_unblocked() {
        let assets = crate::prompt::Assets::synthetic_frontend(Vec::new());
        let mut prompts = crate::prompt::SharedState::default();
        let inside = [200., 150.];
        assert!(!message_covers(&prompts, &assets, inside, [0.; 2]));
        let arguments = [Value::Number(1.), Value::Number(2.), Value::Number(3.)];
        prompts.apply_requests(
            vec![openmt2001::prompt_queue::script_request(&arguments, true, false).unwrap()],
            &[],
        );
        assert!(!prompts.blocks_controls());
        assert!(message_covers(&prompts, &assets, inside, [0.; 2]));
        assert!(!message_covers(&prompts, &assets, [20., 20.], [0.; 2]));
        // Interface.PositionPrompt moves the occupied window with the message.
        assert!(!message_covers(&prompts, &assets, inside, [0., 150.]));
    }
}

#[cfg(test)]
mod held_routing_tests {
    use super::*;
    use winit::event::MouseButton;

    #[test]
    fn mode3_statistics_inspection_dispatch_cues_in_game_and_final_review() {
        for running in [true, false] {
            let mut view = camera_live::host_primary_containing_tests::inspection_products(
                openmt2001::render_scene::Scene::routing_test_fixture(),
                [0.; 4],
                [0.; 4],
                [0.; 4],
                crate::auction_audio::Assets::routing_test_fixture(),
                crate::transport_audio::Assets::routing_test_fixture(),
                crate::era_audio::Assets::routing_test_fixture(),
                crate::gameplay_sound::Assets::default(),
            );
            let (sound, _output) = crate::gameplay_sound::Player::routing_test_fixture();
            view.gameplay_sound_player = sound;
            let assets = crate::stats_panel::Assets::routing_test_fixture();
            let snapshot = crate::stats_panel::Snapshot {
                state: crate::stats_panel::State::show(1, running, 6).unwrap(),
                players: (0..6)
                    .map(|character| crate::stats_panel::Player {
                        character,
                        name: format!("Trial{character}").into_bytes(),
                    })
                    .collect(),
                history: vec![],
                years_per_day: 1,
            };
            let mut status = crate::live_host::Status::routing_test_fixture();
            status.stats = Some(snapshot.clone());
            status.running = running;
            status.result_review = (!running).then_some(crate::live_host::ResultReview::Statistics);
            view.live_status = Some(status);
            let (sender, receiver) = mpsc::channel();
            view._fresh_session = Some(sender);
            let mut sample = |point: [i32; 2], down, cue| {
                view.pointer = Some(point);
                assert!(view.statistics_mouse(&assets, MouseButton::Left, down));
                assert_eq!(view.mouse_buttons[0], down);
                assert_eq!(view.drag, [0; 2]);
                assert_eq!(
                    view.gameplay_sound_player.routing_test_click_count(),
                    usize::from(cue)
                );
                // Retire the voice so shared same-name overlap admission does
                // not hide the next input request in this sequence.
                view.gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::Reset)
                    .unwrap();
                assert!(
                    !view.stats_panel.take_click_cue(),
                    "dispatch consumes the cue"
                );
                assert_eq!(
                    view.live_status.as_ref().unwrap().stats.as_ref(),
                    Some(&snapshot)
                );
            };
            let off = [-40, -40];
            for index in 0..9 {
                let point = [160 + index * 100, 230]; // Inspection coordinates are doubled.
                let across = [160 + ((index + 1) % 9) * 100, 230];
                for (point, down, cue) in [
                    (point, false, false),
                    (point, true, true),
                    (point, true, false),
                    (across, true, true),
                    (point, true, true),
                    (off, true, false),
                    (point, true, true),
                    (off, true, false),
                    (off, false, false),
                ] {
                    sample(point, down, cue);
                }
                assert!(matches!(
                    receiver.try_recv(),
                    Err(mpsc::TryRecvError::Empty)
                ));
            }
            // Non-button content and an undisplayed player icon remain silent.
            for point in [[640, 400], off] {
                sample(point, true, false);
                sample(off, false, false);
            }
            drop(sample);
            view.live_status
                .as_mut()
                .unwrap()
                .stats
                .as_mut()
                .unwrap()
                .players
                .truncate(1);
            view.pointer = Some([660, 230]); // fourth displayed-player position is absent
            assert!(view.statistics_mouse(&assets, MouseButton::Left, true));
            assert_eq!(view.gameplay_sound_player.routing_test_click_count(), 0);
            view.pointer = Some(off);
            assert!(view.statistics_mouse(&assets, MouseButton::Left, false));
            assert!(matches!(
                receiver.try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
            // A right edge cannot request a button or mutate left-button state.
            view.pointer = Some([160, 230]);
            assert!(view.statistics_mouse(&assets, MouseButton::Right, true));
            assert!(!view.mouse_buttons[0]);
            assert_eq!(view.gameplay_sound_player.routing_test_click_count(), 0);
            assert!(view.statistics_mouse(&assets, MouseButton::Left, true));
            assert!(matches!(
                receiver.try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
            assert!(view.statistics_mouse(&assets, MouseButton::Left, false));
            assert!(matches!(
                receiver.try_recv(),
                Ok(FreshRequest::Stats(crate::stats_panel::Action::Close))
            ));
            assert!(view.stats_requested);
        }
    }
}

#[cfg(test)]
mod locator_property_link_tests {
    use super::*;

    #[test]
    fn strategic_property_link_release_focuses_property_and_routes_main_panel() {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                for (prestige, live) in [(true, false), (false, false), (true, true), (false, true)]
                {
                    let scene = openmt2001::render_scene::Scene::routing_test_fixture();
                    let (assets, locator, point) =
                        crate::locator::refresh_ui_tests::property_link_fixture(prestige);
                    let selection = crate::selection::Assets::descriptor_test_assets(
                        vec![openmt2001::board::Block {
                            id: 7,
                            name: "Alpha Street".into(),
                            text_id: 0,
                            kind: 0,
                            center: [230., -170.],
                            size: [90.; 2],
                            pavement_color: 0,
                            flags: 0,
                            street_sides: 0,
                        }],
                        [0; 116],
                    );
                    let mut view = camera_live::host_primary_containing_tests::inspection_products(
                        scene,
                        [0.; 4],
                        [0.; 4],
                        [0.; 4],
                        crate::auction_audio::Assets::routing_test_fixture(),
                        crate::transport_audio::Assets::routing_test_fixture(),
                        crate::era_audio::Assets::routing_test_fixture(),
                        crate::gameplay_sound::Assets::default(),
                    );
                    view.locator = Some(locator);
                    view.strategic = true;
                    view.details_visible = true;
                    view.live_status = Some(crate::live_host::Status::routing_test_fixture());
                    let (sender, requests) = mpsc::channel();
                    view._fresh_session = Some(sender);
                    if live {
                        let epoch = citizen::tests::epoch();
                        let (publisher, _reader) = crate::save_menu::camera_source::channel(epoch);
                        let initial = camera_producer::Initial::prepare(
                            None,
                            None,
                            camera_producer::Controls::read(&view),
                        )
                        .unwrap();
                        let mut parked = Some(camera_producer::new_process_owner().unwrap());
                        view.camera_producer = Some(
                            camera_producer::Producer::attach(&mut parked, publisher, &initial)
                                .unwrap(),
                        );
                        view.camera_epoch = Some(epoch);
                    }
                    assert_eq!(
                        view.locator
                            .as_ref()
                            .unwrap()
                            .click_target(&assets, Some(point)),
                        Some(crate::locator::Action::OwnershipBlock(7))
                    );
                    view.locator
                        .as_mut()
                        .unwrap()
                        .mouse(&assets, &view.scene, Some(point), true);
                    view.service_locator_property_selection(&selection).unwrap();
                    assert!(view.strategic, "press must not activate a link");
                    assert!(requests.try_recv().is_err());
                    view.locator
                        .as_mut()
                        .unwrap()
                        .mouse(&assets, &view.scene, Some(point), false);
                    view.service_locator_property_selection(&selection).unwrap();
                    if live {
                        let FreshRequest::CameraTurn { turn, reply } = requests.try_recv().unwrap()
                        else {
                            panic!("expected linked property turn");
                        };
                        let (payload, completed) = camera_producer::tests::selection_payload(
                            turn,
                            camera_producer::Resolved::Local,
                        );
                        reply.send(Ok(payload)).unwrap();
                        view.service_camera_turns(&selection, None);
                        assert_eq!(
                            completed.try_recv().unwrap(),
                            Ok(vec![camera_producer::Post::TutorialLink])
                        );
                    }
                    assert!(!view.strategic);
                    assert_eq!(
                        view.selected,
                        Some(crate::selection::Hit {
                            category: 0,
                            building: None
                        })
                    );
                    assert_eq!(view.controls.center, [230., 0., -170.]);
                    assert!(!view.building_camera && view.details_visible);
                    assert!(view.live_status.as_ref().unwrap().player_panels[0]);
                    if !live {
                        assert!(matches!(
                            requests.try_recv(),
                            Ok(FreshRequest::TutorialLink)
                        ));
                    }
                    view.service_locator_property_selection(&selection).unwrap();
                    assert!(requests.try_recv().is_err(), "one callback per release");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }
}

impl Intro {
    pub(super) fn advance_panel_transitions(&mut self) {
        let active = !self.focus_pending() && self.loading.is_none();
        if let Some(view) = &mut self.inspection
            && active
            && view.city_layers().hud_visible()
            && view.interface_input_enabled()
        {
            if view.main_panel_visible() {
                view.details_transition.advance(view.details_visible);
            }
            let city_view = view.city_view();
            if view.statistics_visible()
                && let Some(comparison) = &mut view.comparison
            {
                comparison.set_city_view(city_view);
                comparison.advance_animation();
            }
        }
    }
}

impl Inspection {
    pub(super) fn market_share_pointer_feedback(&mut self, menu: &crate::menu::Menu) {
        let point = self.pointer.filter(|_| {
            self.live_status
                .as_ref()
                .is_some_and(|s| s.market_share.is_some())
                && !self.prompts.blocks_controls()
                && !self.toolbar_right_held
                && self.interface_input_enabled()
        });
        self.market_share_panel.move_pointer(
            menu.market_share_assets(),
            point.map(|p| p.map(|v| v as f32 * 0.5)),
        );
    }
    pub(super) fn panel_pointer_feedback(&mut self, menu: &crate::menu::Menu) {
        self.market_share_pointer_feedback(menu);
        self.comparison_feedback(menu.comparison_assets());
    }
}

#[cfg(test)]
mod logic_tick_tests {
    use super::newest_logic_tick;

    #[test]
    fn prefers_fresher_25hz_environment_tick_over_stale_status_poll() {
        // Status poll frozen at tick 100 while LogicTick advances at 25 Hz.
        assert_eq!(newest_logic_tick(106, Some(100)), 106);
        // Before LogicTick catches up right after a Status poll, keep the newer Status tick.
        assert_eq!(newest_logic_tick(100, Some(102)), 102);
        // Missing Status still yields environment_tick.
        assert_eq!(newest_logic_tick(42, None), 42);
        // Wrapping-safe ordering across u32::MAX.
        assert_eq!(newest_logic_tick(3, Some(u32::MAX - 2)), 3);
        assert_eq!(newest_logic_tick(u32::MAX - 2, Some(3)), 3);
    }
}

#[cfg(test)]
mod smooth_pulse_tests {
    use super::super::camera_live::host_primary_containing_tests::inspection_products;
    use super::*;
    use std::time::Duration;

    fn view() -> Inspection {
        inspection_products(
            openmt2001::render_scene::Scene::routing_test_fixture(),
            [0.; 4],
            [0.; 4],
            [0.; 4],
            crate::auction_audio::Assets::routing_test_fixture(),
            crate::transport_audio::Assets::routing_test_fixture(),
            crate::era_audio::Assets::routing_test_fixture(),
            crate::gameplay_sound::Assets::default(),
        )
    }

    #[test]
    fn pulse_tick_is_the_exact_whole_tick_unless_smooth_animations_is_on() {
        let mut view = view();
        let start = Instant::now();
        view.environment_tick = 100;
        for clock in [
            &mut view.pulse_clock,
            &mut view.people_motion_clock,
            &mut view.transport_motion_clock,
        ] {
            clock.track(100, true, start);
        }
        view.environment_tick = 101;
        view.pulse_clock
            .track(101, true, start + Duration::from_millis(40));
        // Off (the Original preset): the clock never leaves idle.
        for millis in [40, 50, 60, 80, 500] {
            assert_eq!(view.pulse_tick(start + Duration::from_millis(millis)), 101.);
        }
        assert_eq!(view.pulse_clock.span(), 0);

        // On: the same tick advances continuously across the 40 ms firing.
        view.pulse_clock.set_enabled(true);
        view.environment_tick = 100;
        view.pulse_clock.track(100, true, start);
        view.environment_tick = 101;
        view.pulse_clock
            .track(101, true, start + Duration::from_millis(40));
        {
            let at = |millis| view.pulse_tick(start + Duration::from_millis(millis));
            assert_eq!(at(40), 100.);
            assert!((at(50) - 100.25).abs() < 1e-6);
            assert!((at(60) - 100.5).abs() < 1e-6);
            assert_eq!(at(80), 101.);
            assert_eq!(at(500), 101.);
        }
        // A tick the clock has not seen yet falls back to the whole tick.
        view.environment_tick = 102;
        assert_eq!(view.pulse_tick(start + Duration::from_millis(60)), 102.);
    }

    fn running_view() -> Inspection {
        let mut view = view();
        let mut status = crate::live_host::Status::routing_test_fixture();
        status.running = true;
        status.script_paused = false;
        status.failure = None;
        status.ticks = 0;
        view.live_status = Some(status);
        view
    }

    /// Run 2 s of a 60 Hz display against a 25 Hz logic tick whose `LogicTick`
    /// reply lands in the frame after it is due. `Intro::draw` orders a frame as
    /// reply application (`poll_session_replies`), then `track_pulse`, then
    /// `pulse_tick` (`draw_inspection`); `track_first` swaps the first two, as
    /// the frame was ordered before the fix. Returns each frame's pulse tick.
    fn pulse_ticks(track_first: bool) -> Vec<f64> {
        let mut view = running_view();
        view.pulse_clock.set_enabled(true);
        let start = Instant::now();
        view.environment_tick = 100;
        view.track_pulse(start);
        let mut pulses = vec![view.pulse_tick(start)];
        for frame in 1..=120u64 {
            let now = start + Duration::from_micros(frame * 16_667);
            let due = 100 + (now.duration_since(start).as_millis() as u32 - 5) / 40;
            if track_first {
                view.track_pulse(now);
            }
            if due > view.environment_tick {
                view.environment_tick = due;
            }
            if !track_first {
                view.track_pulse(now);
            }
            pulses.push(view.pulse_tick(now));
        }
        pulses
    }

    #[test]
    fn pulse_tick_never_steps_back_across_logic_tick_arrivals() {
        let pulses = pulse_ticks(false);
        for pair in pulses.windows(2) {
            assert!(
                pair[1] >= pair[0] - 1e-9,
                "pulse tick went backwards: {} -> {}",
                pair[0],
                pair[1]
            );
        }
        // It advances on (nearly) every frame instead of stalling between ticks.
        let moving = pulses
            .windows(2)
            .filter(|pair| pair[1] > pair[0] + 1e-9)
            .count();
        assert!(moving >= 100, "only {moving} of 120 frames advanced");
        // And ends at the whole tick it is catching up to.
        assert!((pulses.last().unwrap() - 149.).abs() <= 1., "{pulses:?}");
    }

    #[test]
    fn tracking_the_pulse_clock_before_the_replies_jumps_ahead_then_snaps_back() {
        // The pre-fix frame order: the clock is one tick behind the tick that
        // `pulse_tick` is asked about, so it reports the whole tick (ahead of
        // the blend) and the next frame restarts at the previous one.
        let pulses = pulse_ticks(true);
        let worst = pulses
            .windows(2)
            .map(|pair| pair[0] - pair[1])
            .fold(0., f64::max);
        assert!(
            worst > 0.2,
            "expected a visible backwards step, got {worst}"
        );
    }

    #[test]
    fn original_preset_pulse_tick_is_the_whole_logic_tick_in_any_frame_order() {
        let mut view = running_view();
        let start = Instant::now();
        view.environment_tick = 100;
        for frame in 0..60u64 {
            let now = start + Duration::from_micros(frame * 16_667);
            view.environment_tick = 100 + (frame / 3) as u32;
            view.track_pulse(now);
            assert_eq!(view.pulse_tick(now), f64::from(view.logic_tick()));
        }
        assert_eq!(view.pulse_clock.span(), 0);
    }

    #[test]
    fn world_running_follows_the_live_status() {
        let mut view = running_view();
        assert!(view.world_running());
        view.live_status.as_mut().unwrap().script_paused = true;
        assert!(!view.world_running());
        view.live_status.as_mut().unwrap().script_paused = false;
        view.live_status.as_mut().unwrap().running = false;
        assert!(!view.world_running());
        view.live_status = None;
        assert!(!view.world_running());
    }

    #[test]
    fn changing_view_distance_reframes_a_stationary_camera() {
        let mut view = view();
        view.reframe_pending = false;
        view.set_draw_distance_scale(1.5);
        assert!(view.reframe_pending);
        // A rejected scale still asks for a reframe: it is cheap and harmless.
        view.reframe_pending = false;
        view.set_draw_distance_scale(7.);
        assert!(view.reframe_pending);
    }

    #[test]
    fn paused_world_holds_the_pulse_phase_so_nothing_is_re_uploaded() {
        let mut view = view();
        let start = Instant::now();
        view.pulse_clock.set_enabled(true);
        view.environment_tick = 100;
        view.pulse_clock.track(100, true, start);
        view.environment_tick = 101;
        view.pulse_clock
            .track(101, true, start + Duration::from_millis(40));
        let paused = view
            .pulse_clock
            .track(101, false, start + Duration::from_millis(50))
            .unwrap();
        assert!(!paused.changed || paused.alpha == 0.25);
        let held = view.pulse_tick(start + Duration::from_millis(50));
        for millis in [100, 1_000, 60_000] {
            assert_eq!(view.pulse_tick(start + Duration::from_millis(millis)), held);
            let frame = view
                .pulse_clock
                .track(101, false, start + Duration::from_millis(millis))
                .unwrap();
            assert!(!frame.changed);
        }
    }
}

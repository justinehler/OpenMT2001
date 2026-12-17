//! `Intro::poll_session_replies`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

/// With `OPENMT2001_PROFILE_PACE`, the cost of the logic-tick scene update is
/// summed over two-second windows and printed as one `TICKCOST` line: the
/// wall time of each stage per tick, how many draws were re-uploaded and how
/// many vertices they held.
mod tick_cost {
    use std::{
        sync::{Mutex, OnceLock},
        time::{Duration, Instant},
    };
    pub const ENVIRONMENT: usize = 0;
    pub const DAYLIGHT: usize = 1;
    pub const TREES: usize = 2;
    pub const ACTORS: usize = 3;
    pub const NORMAL: usize = 4;
    pub const UPLOAD: usize = 5;
    pub const CAMERAS: usize = 6;
    const NAMES: [&str; 7] = [
        "environment",
        "daylight",
        "trees",
        "actors",
        "normal",
        "upload",
        "cameras",
    ];

    struct Window {
        started: Option<Instant>,
        ticks: u32,
        spent: [Duration; 7],
        draws: usize,
        vertices: usize,
    }
    static WINDOW: Mutex<Window> = Mutex::new(Window {
        started: None,
        ticks: 0,
        spent: [Duration::ZERO; 7],
        draws: 0,
        vertices: 0,
    });

    pub struct Timer(Option<std::cell::Cell<Instant>>);
    impl Timer {
        pub fn start() -> Self {
            static ENABLED: OnceLock<bool> = OnceLock::new();
            let enabled =
                *ENABLED.get_or_init(|| std::env::var_os("OPENMT2001_PROFILE_PACE").is_some());
            Self(enabled.then(|| std::cell::Cell::new(Instant::now())))
        }
        /// Charge the time since the previous stage to `stage`.
        pub fn stage(&self, stage: usize) {
            let Some(last) = &self.0 else {
                return;
            };
            let now = Instant::now();
            if let Ok(mut window) = WINDOW.lock() {
                window.spent[stage] += now.saturating_duration_since(last.get());
            }
            last.set(now);
        }
        pub fn finish(&self, draws: usize, vertices: usize) {
            if self.0.is_none() {
                return;
            }
            let Ok(mut window) = WINDOW.lock() else {
                return;
            };
            window.ticks += 1;
            window.draws += draws;
            window.vertices += vertices;
            let started = *window.started.get_or_insert_with(Instant::now);
            if started.elapsed() < Duration::from_secs(2) {
                return;
            }
            let n = window.ticks.max(1);
            let ms = |d: Duration| d.as_secs_f64() * 1000. / f64::from(n);
            let stages = NAMES
                .iter()
                .zip(window.spent)
                .map(|(name, spent)| format!("{name}={:.2}", ms(spent)))
                .collect::<Vec<_>>()
                .join(" ");
            eprintln!(
                "TICKCOST ticks={n} per-tick ms: {stages} draws_uploaded={:.1} vertices_uploaded={}",
                window.draws as f64 / f64::from(n),
                window.vertices / n as usize
            );
            *window = Window {
                started: Some(Instant::now()),
                ticks: 0,
                spent: [Duration::ZERO; 7],
                draws: 0,
                vertices: 0,
            };
        }
    }
}

enum ReplyError {
    Other(String),
    End(String),
}
impl From<String> for ReplyError {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}
impl From<&str> for ReplyError {
    fn from(error: &str) -> Self {
        Self::Other(error.into())
    }
}

impl Intro {
    /// Returns whether the fresh city should be refreshed after the result
    /// screen has had its turn.
    pub(in crate::intro) fn poll_session_replies(&mut self) -> Result<bool, String> {
        match self.poll_session_replies_inner() {
            Ok(refresh) => Ok(refresh),
            Err(ReplyError::Other(error)) => Err(error),
            Err(ReplyError::End(error)) => {
                self.recover_direct_end(error)?;
                Ok(false)
            }
        }
    }

    fn poll_session_replies_inner(&mut self) -> Result<bool, ReplyError> {
        let mut refresh = false;
        let mut tutorial_completed = false;
        if let Some(view) = &mut self.inspection {
            // Continue asynchronous effects even without a fresh Status reply.
            let effects = view
                .live_status
                .as_mut()
                .map(|status| std::mem::take(&mut status.end_presentation))
                .unwrap_or_default();
            let pending = apply_end_effects(
                view,
                &mut self.assets,
                &mut self.menu_camera,
                &mut self.started,
                &mut self.last_sample,
                effects,
            )
            .map_err(ReplyError::End)?;
            if let Some(status) = &mut view.live_status {
                status.end_presentation = pending;
            }
            if let Some(receiver) = &view.save_pending {
                let outcome = match receiver.try_recv() {
                    Ok(result) => Some(result),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some(Err("Session closed before saving".into()))
                    }
                };
                if let Some(result) = outcome {
                    // The original confirms nothing after a save (#510) and
                    // has no failure text for one, so both are only logged.
                    match &result {
                        Ok(path) => eprintln!("Saved V2 game: {}", path.display()),
                        Err(error) => eprintln!("Save failed: {error}"),
                    }
                    if let Some(root) = view.save_profile_root.as_deref() {
                        view.save_dialog.saved(result, root);
                    }
                    view.save_pending = None;
                }
            }
            quicksave::poll_reply(view, &mut self.quicksave_banner, Instant::now());
            if let Some(receiver) = &view.save_delete_pending {
                let outcome = match receiver.try_recv() {
                    Ok(result) => Some(result),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some(Err("Session closed before deletion".into()))
                    }
                };
                if let Some(result) = outcome {
                    if let Some(root) = view.save_profile_root.as_deref() {
                        view.save_dialog.deleted(result, root);
                    }
                    view.save_delete_pending = None;
                }
            }
            if let Some(hit) = view.selected {
                let selected = (
                    self.assets.selection.blocks[hit.category].id as i32,
                    hit.building
                        .and_then(|i| view.scene.inspection_buildings[i].runtime_slot)
                        .map_or(-1, |i| i as i32),
                );
                if view.card_selection != Some(selected)
                    && let Some(sender) = &view._fresh_session
                {
                    sender
                        .stall_send(
                            FreshRequest::Card(crate::fresh_city::cards::Action::Select {
                                category: selected.0,
                                building: selected.1,
                            }),
                            openmt2001::stall_site!("channel send"),
                        )
                        .map_err(|e| e.to_string())?;
                    view.card_selection = Some(selected);
                }
            }
            if let Some(reply) = &view.game_options.quit_reply {
                match reply.try_recv() {
                    Ok(requests) => {
                        view.game_options.quit_reply = None;
                        view.game_options.quit_prompt.finish_dismiss(vec![]);
                        for request in requests {
                            view.prompts.submit(request);
                        }
                        view.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        return Err("Abandonment session disconnected".into());
                    }
                }
            }
            for response in view.game_options.quit_prompt.take_dialog_replies() {
                let sender = view
                    ._fresh_session
                    .as_ref()
                    .ok_or("Abandonment has no live session")?;
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::HumanDialog(response, reply),
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.game_options.quit_reply = Some(answer);
            }
            if let Some(reply) = &view.prompt_reply {
                match reply.try_recv() {
                    Ok(requests) => {
                        view.prompt_reply = None;
                        view.prompts.finish_dismiss(requests);
                        // Immediately refresh live status so cleared script pause
                        // and resumed simulation state do not lag up to 250 ms.
                        view.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        return Err("Prompt session disconnected".into());
                    }
                }
            }
            for response in view.prompts.take_dialog_replies() {
                view.reply_human_dialog(response)?;
            }
            if let Some(receiver) = &view.status_pending {
                match receiver.try_recv() {
                    Ok(mut status) => {
                        if status.direct_end_pending
                            && let Some(error) = &status.failure
                        {
                            return Err(ReplyError::End(error.clone()));
                        }
                        if let Some(previous) = &mut view.live_status {
                            status
                                .end_presentation
                                .append(&mut previous.end_presentation);
                        }
                        let effects = std::mem::take(&mut status.end_presentation);
                        status.end_presentation = apply_end_effects(
                            view,
                            &mut self.assets,
                            &mut self.menu_camera,
                            &mut self.started,
                            &mut self.last_sample,
                            effects,
                        )
                        .map_err(ReplyError::End)?;
                        view.prompts = status.prompt_state.clone();
                        // Live queues are advanced on the worker inside the
                        // panel walk. Standalone presenters retain their clock
                        // driver and admit snapshot requests afterward.
                        if !view.prompts.worker_owned() {
                            apply_prompt_updates(
                                &mut view.prompts.lock(),
                                view._fresh_session.as_ref(),
                                &mut view.prompt_reply,
                                status.prompt_updates,
                            )?;
                        }
                        view.observe_secondary_fade(status.interface_ticks);
                        if let Some(image) = &status.window_texture {
                            self.renderer.publish_window_texture(image.pixels.clone())?;
                            for index in view.scene.set_window_pixels(image.pixels.clone())? {
                                self.renderer.update_dynamic_vertices(
                                    &mut view.prepared,
                                    index,
                                    &view.scene.draws[index].borrowed(),
                                )?;
                            }
                            view.window_texture_revision = Some(image.revision);
                            if let Some(sender) = &view._fresh_session {
                                sender
                                    .stall_send(
                                        FreshRequest::WindowTexturePublished(image.revision),
                                        openmt2001::stall_site!("channel send"),
                                    )
                                    .map_err(|error| error.to_string())?;
                            }
                        }
                        crate::live_host::report_status(&status, view.live_status.as_ref());
                        view.stats_requested = status.stats.is_some();
                        tutorial_completed =
                            status.tutorial_completed && status.result_review.is_none();
                        if let Some(category) = refresh::demolished_category(
                            view.selected,
                            &view.scene.inspection_buildings,
                            &status.demolished_buildings,
                        ) {
                            view.focus_category(category, &self.assets.selection);
                        }
                        for &building in &status.traded_buildings {
                            view.operations.trade_completed(building);
                        }
                        view.apply_status_camera_events(
                            &status,
                            &self.assets.selection,
                            &self.assets.navigation,
                        )?;
                        let created = !status.prompts.is_empty();
                        view.prompts.apply_requests(
                            std::mem::take(&mut status.prompts),
                            &status.prompt_closes,
                        );
                        if created {
                            view.keys = [false; 4];
                            view.taps = [false; 4];
                            view.drag = [0; 2];
                            view.mouse_buttons = [false; 2];
                        }
                        view.auction_notice.update(status.auction_notice.clone());
                        if let Some(planning) = &mut view.planning {
                            planning.set_tutorial_build_type(status.tutorial_build_type);
                            planning.set_tutorial_build_use(status.tutorial_build_use);
                        }
                        if !status.player_panels[0] {
                            view.planning = None;
                            view.planning_pending = None;
                            view.adjustment = None;
                            view.details_visible = false;
                        }
                        if !status.current_player_active {
                            view.planning = None;
                            view.planning_pending = None;
                        }
                        apply_auction_locks(
                            view,
                            &self.assets.selection,
                            &status.auction_locked_categories,
                        );
                        update_locator_financial(&mut view.locator, &status)?;
                        if let Some(locator) = &mut view.locator {
                            locator.refresh_scene(&view.scene);
                        }
                        if let (Some(locator), Some(rows)) =
                            (&mut view.locator, status.city_people_rows.take())
                            && !locator.activity_watched()
                        {
                            locator.apply_people_rows(rows);
                        }
                        if let (Some(comparison), Some(snapshot)) =
                            (&mut view.comparison, &status.comparison)
                        {
                            comparison.apply_live(snapshot);
                        }
                        if view.pulse_state.as_ref() != Some(&status.pulse_lights)
                            || view.smoke_state.as_ref() != Some(&status.chimney_smoke)
                        {
                            view.pulse_state = Some(status.pulse_lights.clone());
                            view.smoke_state = Some(status.chimney_smoke.clone());
                            view.effects_revision = view.effects_revision.wrapping_add(1);
                        }
                        view.time_panel
                            .update(&self.assets.time_panel, &self.renderer, &status)?;
                        view.cash_arrow.update(
                            &self.assets.cash_arrow,
                            &self.renderer,
                            status.cash_arrow,
                        )?;
                        if let Some(error) = &status.failure {
                            if let Some(state) = &mut view.camera_ui {
                                state.reject_save_captures(error);
                            }
                            if view.camera_capture_pending.take().is_some() {
                                view.save_dialog.busy = false;
                                view.save_dialog.fail(format!("Save failed: {error}"));
                            }
                        }
                        if status.result_notice {
                            view.game_options.close();
                            view.options_ack.cancel();
                        }
                        view.game_options.set_save_disabled(
                            !view.options_ack.ready()
                                || status.tutorial_session
                                || status.result_notice
                                || status.network_enabled
                                || status.failure.is_some()
                                || view
                                    .camera_producer
                                    .as_ref()
                                    .is_some_and(|p| p.error().is_some()),
                        );
                        if status.financial.is_some() {
                            openmt2001::stall::hud_delivered();
                        }
                        view.apply_pending_input_admission(&mut status);
                        view.live_status = Some(status);
                        view.status_pending = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        view.status_pending = None;
                        if view
                            .live_status
                            .as_ref()
                            .is_some_and(|s| s.direct_end_pending)
                        {
                            return Err(ReplyError::End(
                                "Direct End: session disconnected before completion".into(),
                            ));
                        }
                    }
                }
            }
            if view.status_pending.is_none()
                && view.last_status_query.elapsed().as_millis()
                    >= if view.auction.scene.is_some() || view.cash_arrow.active || view.dust.active
                    {
                        50
                    } else {
                        250
                    }
                && let Some(sender) = &view._fresh_session
            {
                let (reply, result) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::Status {
                            camera: view.camera.eye,
                            reply,
                        },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.status_pending = Some(result);
                view.last_status_query = Instant::now();
            }
            if let Some(reply) = &view.environment_pending {
                match reply.try_recv() {
                    Ok(clock) => {
                        view.environment_pending = None;
                        if !view.prompts.worker_owned() {
                            apply_prompt_updates(
                                &mut view.prompts.lock(),
                                view._fresh_session.as_ref(),
                                &mut view.prompt_reply,
                                clock.prompt_updates,
                            )?;
                        }
                        view.observe_secondary_fade(clock.interface_ticks);
                        view.time_panel.update_clock(
                            &self.assets.time_panel,
                            &self.renderer,
                            clock,
                        )?;
                        let (tick, hour, counter) = (clock.ticks, clock.hour, clock.fraction);
                        if tick != view.environment_tick
                            || view.environment_time != Some((hour, counter))
                        {
                            let timer = tick_cost::Timer::start();
                            let mut changed =
                                view.scene.advance_environment(tick, view.camera.eye)?;
                            timer.stage(tick_cost::ENVIRONMENT);
                            let daylight =
                                view.scene
                                    .advance_daylight_table(hour, counter, view.camera)?;
                            changed.extend(daylight.geometry);
                            timer.stage(tick_cost::DAYLIGHT);
                            if let Some(trees) = &mut view.trees {
                                changed.extend(trees.reframe(
                                    &mut view.scene,
                                    view.camera,
                                    view.settings_menu.graphics.detail,
                                )?);
                            }
                            timer.stage(tick_cost::TREES);
                            let distance = u32::from(view.settings_menu.graphics.distance);
                            changed.extend(draw::world_sessions::ActorReframes::ALL.apply(
                                &mut view.scene,
                                view.camera,
                                distance,
                                view.people.as_ref(),
                                view.vehicles.as_ref(),
                                view.transport.as_ref(),
                            )?);
                            timer.stage(tick_cost::ACTORS);
                            let star_detail = view.normal_star_detail();
                            let changed = normal_city_scene_updates(
                                &mut view.scene,
                                view.camera,
                                star_detail,
                                changed,
                            )?;
                            timer.stage(tick_cost::NORMAL);
                            // Lit static city draws read the per-tick light-key table
                            // directly in the vertex shader: upload only the small
                            // deduplicated table instead of rewriting per-vertex colours.
                            self.renderer.sync_light_table(
                                &mut view.prepared,
                                view.scene.light_table(),
                                view.scene.light_table_generation(),
                            )?;
                            let mut vertices = 0;
                            let draws = changed.len();
                            for index in changed {
                                let draw = &view.scene.draws[index];
                                vertices += draw.vertices.len();
                                self.renderer.update_dynamic_vertices(
                                    &mut view.prepared,
                                    index,
                                    &draw.borrowed(),
                                )?;
                            }
                            timer.stage(tick_cost::UPLOAD);
                            let cameras = view
                                .scene
                                .draws
                                .iter()
                                .map(|draw| draw.view_projection.unwrap_or(view.scene.camera))
                                .collect::<Vec<_>>();
                            self.renderer.update_cameras(
                                &view.prepared,
                                &cameras,
                                view.scene.fog,
                            )?;
                            timer.stage(tick_cost::CAMERAS);
                            timer.finish(draws, vertices);
                            // This pass rebuilt the actor draws from their latest layers.
                            self.actor_reframes = Default::default();
                            view.environment_tick = tick;
                            view.environment_time = Some((hour, counter));
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => view.environment_pending = None,
                }
            }
            if view.environment_pending.is_none()
                && view.auction.scene.is_none()
                && view.result.is_none()
                && let Some(sender) = &view._fresh_session
            {
                let (reply, result) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::LogicTick(reply),
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.environment_pending = Some(result);
            }
            // Ordinary periodic snapshots pause while the Build Planner is open
            // so quotes stay responsive, but a structural building change
            // (admission, completion, or demolition) must still refresh the city
            // as soon as no planner quote/placement request is in flight—otherwise
            // a just-built building stays invisible while placing the next one.
            let planning_idle = view.planning_pending.is_none()
                && view
                    .planning
                    .as_ref()
                    .is_none_or(|p| p.pending.is_none() && p.placement_pending.is_none());
            let periodic_due = view.planning.is_none()
                && view.planning_pending.is_none()
                && view.last_snapshot.elapsed() >= city_snapshot_interval(view.construction_active)
                && view.live_status.is_some()
                && view.logic_tick() != view.snapshot_tick;
            let structural_due = view.snapshot_needed && planning_idle;
            refresh = self.loading.is_none()
                && self.refresh_retry.error.is_none()
                && view.auction.scene.is_none()
                && view.adjustment.is_none()
                && (periodic_due || structural_due);
        }
        if tutorial_completed {
            refresh = false;
            self.retire_inspection();
            if let Some(menu) = &mut self.menu {
                menu.refresh_campaign()?;
            }
            self.last_sample = None;
        }
        Ok(refresh)
    }
}

/// Apply on the event thread; acknowledge only completed work. In particular a
/// spawned music decoder is pending until its output is decoded and attached.
pub(in crate::intro) fn apply_end_effects(
    view: &mut Inspection,
    assets: &mut Assets,
    menu_camera: &mut Option<MenuCamera>,
    started: &mut Instant,
    last_sample: &mut Option<usize>,
    effects: Vec<crate::live_host::camera_bridge::EndEffect>,
) -> Result<Vec<crate::live_host::camera_bridge::EndEffect>, String> {
    let mut pending = Vec::new();
    for effect in effects {
        // The receipt records an error before it leaves this draw boundary.
        let step = effect.step().clone();
        if !effect
            .apply(|step, first| {
                let frontend = step == crate::live_host::camera_bridge::EndPresentation::Frontend;
                let ready = camera_live::direct_end::legacy(view, assets, step, first)?;
                if frontend && first {
                    // Complete4952f0/4836e0 here, inside the receipt. A queued
                    // end_menu_camera must not hide a later setup failure.
                    let camera = assets
                        .end_menu_camera
                        .take()
                        .ok_or("End menu camera absent")?;
                    let mut orbit = MenuCamera::new(camera);
                    if assets
                        .process_runtime
                        .performance_nonzero()
                        .map_err(|e| e.to_string())?
                    {
                        orbit.target_height =
                            openmt2001::gameplay_values::camera::MENU_ORBIT_RETURN_TARGET_HEIGHT;
                    }
                    *menu_camera = Some(orbit);
                    *started = Instant::now();
                    *last_sample = None;
                }
                Ok(ready)
            })
            .map_err(|error| format!("Direct End {step:?}: {error}"))?
        {
            pending.push(effect);
        }
    }
    Ok(pending)
}

/// Dispatch expiry in the same draw pass that consumes the delivered updates.
/// Keep the queue slot until the worker replies, preserving callback admission.
fn apply_prompt_updates(
    prompts: &mut crate::prompt::State,
    sender: Option<&mpsc::Sender<FreshRequest>>,
    pending: &mut Option<mpsc::Receiver<Vec<crate::prompt::Request>>>,
    delivered: u64,
) -> Result<(), String> {
    for id in prompts.advance_to(delivered) {
        let sender = sender.ok_or("Prompt has no live session")?;
        let (reply, answer) = mpsc::channel();
        sender
            .stall_send(
                FreshRequest::DismissPrompt(id, Some(reply)),
                openmt2001::stall_site!("channel send"),
            )
            .map_err(|error| error.to_string())?;
        *pending = Some(answer);
    }
    for response in prompts.take_dialog_replies() {
        let sender = sender.ok_or("Human dialog has no live session")?;
        let (reply, answer) = mpsc::channel();
        sender
            .stall_send(
                FreshRequest::HumanDialog(response, reply),
                openmt2001::stall_site!("channel send"),
            )
            .map_err(|error| error.to_string())?;
        *pending = Some(answer);
    }
    Ok(())
}

#[cfg(test)]
mod modal_frame_tests {
    use super::*;
    use crate::{human_dialog::Dialog, prompt, time_panel::ClockSample};

    #[test]
    fn modal_expires_on_frame_sample_without_status_poll() {
        // Ordinary script messages and prompts use the same queue as native
        // dialogs. Tutorial records retain their disabled timeout policy.
        for (script, tutorial, buttons) in [
            (false, false, 0),
            (true, false, 0),
            (true, false, 1),
            (true, true, 0),
            (true, true, 1),
        ] {
            let (sender, requests) = mpsc::channel();
            let mut pending = None;
            let mut prompts = prompt::State::default();
            let mut sample = ClockSample {
                interface_ticks: 70,
                prompt_updates: 70,
                ticks: 0,
                year: 1930,
                hour: 9,
                fraction: 0,
                speed: 1,
            };
            apply_prompt_updates(
                &mut prompts,
                Some(&sender),
                &mut pending,
                sample.prompt_updates,
            )
            .unwrap();
            let mut request = if script {
                crate::live_host::script_request(
                    &[
                        openmt2001::lua4::Value::Number(1.),
                        openmt2001::lua4::Value::Number(2.),
                        openmt2001::lua4::Value::Number(17.),
                    ],
                    tutorial,
                    buttons != 0,
                )
                .unwrap()
            } else {
                prompt::Request {
                    script: None,
                    dialog: Some(Dialog {
                        context: 17,
                        context_written: true,
                        ..Default::default()
                    }),
                    title: 0,
                    body: 0,
                    dismissal_id: 0,
                    card: None,
                }
            };
            request.dialog.as_mut().unwrap().timeout_ticks = Some(2);
            prompts.submit(request);
            // Interface samples continue while normal modal updates are
            // paused/suppressed; only the delivered count ages the modal.
            for delivered in [70, 70, 71, 72, 72, 72] {
                sample.interface_ticks += 1;
                sample.prompt_updates = delivered;
                apply_prompt_updates(
                    &mut prompts,
                    Some(&sender),
                    &mut pending,
                    sample.prompt_updates,
                )
                .unwrap();
                assert!(prompts.visible());
                assert!(requests.try_recv().is_err());
                assert!(pending.is_none());
            }
            sample.interface_ticks += 1;
            sample.prompt_updates = 73; // N+1, with no Status ever requested.
            apply_prompt_updates(
                &mut prompts,
                Some(&sender),
                &mut pending,
                sample.prompt_updates,
            )
            .unwrap();
            if tutorial {
                assert!(prompts.visible());
                assert!(requests.try_recv().is_err());
                continue;
            }
            assert!(!prompts.visible(), "expiry frame no longer draws the modal");
            assert!(prompts.request().is_some(), "keep callback admission order");
            let FreshRequest::HumanDialog(response, reply) = requests.try_recv().unwrap() else {
                panic!("expiry did not dispatch a human dialog reply");
            };
            assert_eq!((response.context, response.button), (17, 0));
            assert!(requests.try_recv().is_err());
            // The worker's continuation can create a successor before the
            // old head is unlinked, without making the old modal visible.
            let mut next = prompts.request().unwrap();
            next.dialog.as_mut().unwrap().context = 29;
            reply
                .stall_send(vec![next], openmt2001::stall_site!("channel send"))
                .unwrap();
            prompts.finish_dismiss(pending.take().unwrap().try_recv().unwrap());
            assert!(prompts.visible());
            assert_eq!(prompts.request().unwrap().dialog.unwrap().context, 29);
        }
    }
}

// 0x4652b0 / 0x407cd0 retire planning modes during the warning, while
// price/rent adjustment remains owned until its actual hide transition.
fn apply_auction_locks(
    view: &mut Inspection,
    selection: &crate::selection::Assets,
    locked: &[usize],
) {
    if view
        .selected
        .is_some_and(|selected| locked.contains(&selection.blocks[selected.category].id))
    {
        view.planning = None;
        view.planning_pending = None;
    }
}

#[cfg(test)]
mod auction_warning_tests {
    use super::*;
    #[test]
    fn warning_keeps_adjustment_edits_until_the_normal_hide_path_submits() {
        for apartment in [false, true] {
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
            let block = openmt2001::board::Block {
                id: 7,
                name: "Alpha Street".into(),
                text_id: 0,
                kind: 0,
                center: [0.; 2],
                size: [3.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            };
            let selection = crate::selection::Assets::descriptor_test_assets(vec![block], [0; 116]);
            view.selected = Some(crate::selection::Hit {
                category: 0,
                building: Some(0),
            });
            view.planning = Some(crate::build_view::State::mouse_admission_test_fixture());
            let mut adjustment =
                crate::business_adjustment::State::input_test_fixture(apartment, true);
            let edit = crate::business_edit::Action::Rent { increase: true };
            adjustment.edit_request = Some(edit);
            view.adjustment = Some(adjustment);
            let (sender, requests) = mpsc::channel();
            view._fresh_session = Some(sender);
            apply_auction_locks(&mut view, &selection, &[7]);
            assert!(view.planning.is_none());
            assert_eq!(view.adjustment.as_ref().unwrap().edit_request, Some(edit));
            assert!(view.retiring_adjustments.is_empty());
            view.hide_adjustment();
            view.poll_retiring_adjustments();
            let FreshRequest::EditBusiness { action, reply, .. } = requests.try_recv().unwrap()
            else {
                panic!("expected retained edit")
            };
            assert_eq!(action, edit);
            let mut record = [0; 544];
            if apartment {
                record[0] = 1;
            }
            reply.send(Ok(record)).unwrap();
            view.poll_retiring_adjustments();
            assert!(matches!(
                requests.try_recv().unwrap(),
                FreshRequest::EditBusiness {
                    action: crate::business_edit::Action::Apply,
                    ..
                }
            ));
        }
    }
}

//! `impl Intro`: draw_result .. draw, split out of `intro.rs` (#99).
use super::*;
use openmt2001::stall::SenderExt;
#[path = "draw/adjustment.rs"]
mod adjustment;
#[path = "draw/auction.rs"]
mod auction;
#[path = "draw/camera_requests.rs"]
mod camera_requests;
#[path = "draw/camera_worker.rs"]
mod camera_worker;
#[path = "draw/city_overlays.rs"]
mod city_overlays;
#[path = "draw/city_panel_order.rs"]
mod city_panel_order;
#[path = "draw/inspection.rs"]
mod inspection;
#[path = "draw/loading.rs"]
pub(super) mod loading;
#[path = "draw/planning.rs"]
mod planning;
#[path = "draw/selection.rs"]
mod selection;
#[path = "draw/session_replies.rs"]
pub(super) mod session_replies;
#[path = "draw/start_routes.rs"]
mod start_routes;
#[path = "draw/world_sessions.rs"]
pub(super) mod world_sessions;

impl Intro {
    pub(super) fn draw_result(&mut self, presenter: &Presenter) -> Result<bool, String> {
        if let Some(camera) = self.assets.end_menu_camera.take() {
            //4952f0/4836e0 keeps the current triples, resetting orbit angle and
            //the performance-dependent target height before the return UI.
            let mut orbit = MenuCamera::new(camera);
            if self
                .assets
                .process_runtime
                .performance_nonzero()
                .map_err(|e| e.to_string())?
            {
                orbit.target_height =
                    openmt2001::gameplay_values::camera::MENU_ORBIT_RETURN_TARGET_HEIGHT;
            }
            self.menu_camera = Some(orbit);
            self.started = Instant::now();
            self.last_sample = None;
        }
        let Some(view) = self.inspection.as_mut() else {
            return Ok(false);
        };
        if view.result.is_none()
            && let Some(review) = view.live_status.as_ref().and_then(|s| s.result_review)
        {
            match review {
                crate::live_host::ResultReview::Statistics => {
                    self.draw_frontend(presenter, Some(review))?;
                    return Ok(true);
                }
                crate::live_host::ResultReview::Menu(target) => {
                    let lost_notice = view
                        .live_status
                        .as_ref()
                        .and_then(|s| s.session_lost_notice.clone());
                    let reconnect_creds = view
                        .live_status
                        .as_ref()
                        .filter(|s| s.connected_host_lost || s.session_lost_notice.is_some())
                        .and_then(|s| s.reconnect_credentials.clone());
                    self.retire_inspection();
                    if let Some(menu) = &mut self.menu {
                        menu.finish_result(target)?;
                        menu.multiplayer.retain_reconnect(reconnect_creds);
                        if let Some(notice) = lost_notice {
                            menu.post_network_notice(notice);
                        }
                    }
                    return Ok(false);
                }
            }
        }
        if view.result.is_none()
            && view.result_pending.is_none()
            && view
                .live_status
                .as_ref()
                .is_some_and(|status| status.result_request.is_some())
        {
            let sender = view
                ._fresh_session
                .as_ref()
                .ok_or("Result has no retained worker")?;
            let (reply, answer) = mpsc::channel();
            sender
                .stall_send(
                    FreshRequest::ResultState { reply },
                    openmt2001::stall_site!("channel send"),
                )
                .map_err(|e| e.to_string())?;
            view.result_pending = Some(answer);
        }
        if let Some(receiver) = &view.result_pending {
            match focus::poll_result(receiver, view.music_admission.as_ref()) {
                Ok(result) => {
                    view.result_pending = None;
                    let snapshot = result?;
                    let state = snapshot.presentation;
                    view.environment_pending = None;
                    view.environment_tick = snapshot.tick;
                    if view.environment_time != Some((snapshot.hour, snapshot.counter)) {
                        let mut changed = view.scene.advance_daylight(
                            snapshot.hour,
                            snapshot.counter,
                            view.camera,
                        )?;
                        if let Some(trees) = &mut view.trees {
                            changed.extend(trees.reframe(
                                &mut view.scene,
                                view.camera,
                                view.settings_menu.graphics.detail,
                            )?);
                        }
                        for index in changed {
                            let draw = &view.scene.draws[index];
                            self.renderer.update_dynamic_surface(
                                &mut view.prepared,
                                index,
                                &draw.borrowed(),
                                draw.view_projection.unwrap_or(view.scene.camera),
                                view.scene.fog,
                            )?;
                        }
                        for (index, draw) in view.scene.draws.iter().enumerate() {
                            self.renderer.update_camera(
                                &view.prepared,
                                index,
                                draw.view_projection.unwrap_or(view.scene.camera),
                                view.scene.fog,
                            )?;
                        }
                        self.renderer.sync_light_table(
                            &mut view.prepared,
                            view.scene.light_table(),
                            view.scene.light_table_generation(),
                        )?;
                        view.environment_time = Some((snapshot.hour, snapshot.counter));
                    }
                    let flyby = state
                        .flyby
                        .as_ref()
                        .ok_or("Result script did not set flyby")?;
                    let name = flyby
                        .rsplit('/')
                        .next()
                        .ok_or("Result flyby has no filename")?;
                    let path = self
                        .assets
                        .inputs
                        .installer
                        .content_join("Standard/Cut_scenes")
                        .content_join(name);
                    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                    let track = Flyby::parse(&bytes)?;
                    let mut flyby = Playback::new(&track)?;
                    flyby.restart(view.camera)?;
                    // 4b3230 submits each owned block's four token quads during
                    // the same city draw as the result flyby. Keep their scene
                    // depth and camera, ahead of the actor/title passes.
                    let medallions = self
                        .assets
                        .result_medallions
                        .draws(&self.assets.selection.blocks, &state.medallion_characters)?;
                    let fireworks = match (state.fireworks, state.fireworks_seed) {
                        (Some(setting), Some(seed)) => {
                            let image = self.assets.inputs.image()?;
                            Some(crate::result_presentation::fireworks::Fireworks::new(
                                &image, setting, seed,
                            )?)
                        }
                        (None, None) => None,
                        _ => return Err("result firework setting and seed differ".into()),
                    };
                    let fireworks_draw = fireworks
                        .as_ref()
                        .map(|_| view.scene.draws.len() + medallions.len());
                    // The retained city already carries the normal-play
                    // medallions from its last snapshot. 4b3c70 calls 4b3230
                    // once, so collapse those to degenerate triangles; later
                    // layers keep their draw indices.
                    let retired = view.landlord_medallion_draws.clone();
                    for draw in view
                        .scene
                        .draws
                        .get_mut(retired.clone())
                        .ok_or("landlord medallion draws left the result city")?
                    {
                        draw.vertices.fill([0.; 8]);
                    }
                    if !medallions.is_empty() || fireworks.is_some() || !retired.is_empty() {
                        view.scene.draws.extend(medallions);
                        if fireworks.is_some() {
                            view.scene
                                .draws
                                .push(self.assets.result_firework_texture.empty_draw());
                        }
                        let draws = view
                            .scene
                            .draws
                            .iter()
                            .map(|draw| draw.borrowed())
                            .collect::<Vec<_>>();
                        view.prepared = self.renderer.prepare_city(
                            &draws,
                            view.scene.camera,
                            view.scene.fog,
                        )?;
                        self.renderer.sync_light_table(
                            &mut view.prepared,
                            view.scene.light_table(),
                            view.scene.light_table_generation(),
                        )?;
                    }
                    let (hour, counter) = view
                        .environment_time
                        .ok_or("result city lacks retained environment time")?;
                    let actor_light =
                        openmt2001::lighting::SunColors::parse(&self.assets.inputs.suncols)?
                            .sample(hour, counter)?;
                    let actor_poses = crate::auction_scene::result_layout(state.characters)?;
                    let actor_draws = self.assets.result_actors.draws_result(
                        &actor_poses,
                        &actor_light,
                        view.camera.eye,
                    )?;
                    let actors = self.renderer.prepare(
                        &actor_draws
                            .iter()
                            .map(|draw| draw.borrowed())
                            .collect::<Vec<_>>(),
                        view.scene.camera,
                        view.scene.fog,
                    )?;
                    let mut controller = crate::result_controller::Controller::new(
                        state.bypass_enabled,
                        state.credits,
                        state.credit_rows,
                    );
                    state.update_controller(&mut controller);
                    let music_address = view
                        .live_status
                        .as_ref()
                        .and_then(|status| status.result_request)
                        .ok_or("Result request disappeared before music selection")?
                        .music_address;
                    view.era_audio_player
                        .apply(crate::era_audio::Operation::Stop)?;
                    let music = match self.assets.result_audio.play_with_audio(
                        music_address,
                        view.era_audio_player.music_output(),
                        &self
                            .process_frontend
                            .as_ref()
                            .ok_or("Result requires process audio owner")?
                            .borrow()
                            .audio,
                    ) {
                        Ok(playing) => Some(playing),
                        Err(error) => {
                            eprintln!("{error}");
                            None
                        }
                    };
                    view.result = Some(ResultView {
                        state,
                        fireworks,
                        fireworks_draw,
                        music,
                        flyby,
                        flyby_step: None,
                        started: Instant::now(),
                        phase: ResultPhase::Flyby,
                        controller,
                        serviced_ticks: 0,
                        bypass: Default::default(),
                        pending: None,
                        credit_pending: None,
                        cutscene_pending: None,
                        completed: None,
                        actor_light,
                        actors,
                        actor_draws: actor_draws.len(),
                        title: None,
                        logo: None,
                        letterbox: None,
                    });
                    view.keys = [false; 4];
                    view.taps = [false; 4];
                    view.drag = [0; 2];
                    view.mouse_buttons = [false; 2];
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(true),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("Result worker disconnected".into());
                }
            }
        }
        let Some(result) = view.result.as_mut() else {
            return Ok(false);
        };
        if let Some(music) = &mut result.music
            && let Err(error) = music.poll(view.era_audio_player.music_output())
        {
            eprintln!("{error}");
        }
        let service_tick = (result.started.elapsed().as_secs_f64() * 50.) as usize;
        if let Some(fireworks) = &mut result.fireworks {
            for cue in result_fireworks_frame(fireworks)? {
                view.gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::ResultFirework(cue))?;
            }
        }
        while result.serviced_ticks < service_tick
            && result.cutscene_pending.is_none()
            && result.credit_pending.is_none()
        {
            result.serviced_ticks += 1;
            let ended = result.controller.tick(result.bypass.sample());
            if result.controller.take_credit_construction_edge() {
                let sender = view
                    ._fresh_session
                    .as_ref()
                    .ok_or("Result worker missing at credits edge")?;
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::ResultCredits { reply },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                result.credit_pending = Some(answer);
            }
            if ended {
                let sender = view
                    ._fresh_session
                    .as_ref()
                    .ok_or("Result worker missing at cutscene end")?;
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::ResultEvent {
                            name: "CutSceneEnded",
                            reply,
                        },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                result.cutscene_pending = Some(answer);
            }
        }
        if let Some(receiver) = &result.credit_pending {
            match receiver.try_recv() {
                Ok(state) => {
                    result.state = state?;
                    result.credit_pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("Result credits worker disconnected".into());
                }
            }
        }
        if matches!(result.phase, ResultPhase::Flyby) {
            let time = result.started.elapsed().as_secs_f64() * 50.;
            let tick = time as usize;
            if let Some(receiver) = &result.pending {
                match receiver.try_recv() {
                    Ok(state) => {
                        result.state = state?;
                        let step = result.flyby_step.take().ok_or("Result flyby wrap lost")?;
                        result
                            .flyby
                            .finish_step(step, result.state.flyby_ended_handled)?;
                        result.state.update_controller(&mut result.controller);
                        result.pending = None;
                        // A catch can exist without changing camera mode. Only
                        // the script's actual fixed-camera command leaves kind17.
                        if result.state.fixed_camera {
                            result.phase = ResultPhase::CutScene;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        return Err("Result event worker disconnected".into());
                    }
                }
            }
            while matches!(result.phase, ResultPhase::Flyby)
                && result.pending.is_none()
                && result.flyby.callbacks() < tick.saturating_add(1)
            {
                let step = result.flyby.next_step();
                if step.wrapped {
                    let sender = view
                        ._fresh_session
                        .as_ref()
                        .ok_or("Result worker missing at flyby end")?;
                    let (reply, answer) = mpsc::channel();
                    sender
                        .stall_send(
                            FreshRequest::ResultEvent {
                                name: "FlybyEnded",
                                reply,
                            },
                            openmt2001::stall_site!("channel send"),
                        )
                        .map_err(|e| e.to_string())?;
                    result.flyby_step = Some(step);
                    result.pending = Some(answer);
                } else {
                    result.flyby.finish_step(step, false)?;
                }
            }
            let sample = result.flyby.sample((time - tick as f64) as f32)?;
            if view.camera != sample {
                view.camera = sample;
                if let Some(producer) = &mut view.camera_producer {
                    let _ = producer.commit(sample, if view.strategic { 3 } else { 0 });
                }
                let mut changed = view.scene.reframe(sample)?;
                if let Some(trees) = &mut view.trees {
                    changed.extend(trees.reframe(
                        &mut view.scene,
                        sample,
                        view.settings_menu.graphics.detail,
                    )?);
                }
                let draw_distance = u32::from(view.settings_menu.graphics.distance);
                changed.extend(view.detail_visibility.reframe(
                    &mut view.scene,
                    sample,
                    view.settings_menu.graphics.distance,
                )?);
                let residents = if let Some(people) = &view.people {
                    people.reframe(&mut view.scene, sample, draw_distance)?
                } else {
                    0..0
                };
                changed.extend(residents);
                if let Some(vehicles) = &view.vehicles {
                    changed.extend(vehicles.reframe(&mut view.scene, sample, draw_distance)?);
                }
                if let Some(transport) = &view.transport {
                    changed.extend(transport.reframe(&mut view.scene, sample, draw_distance)?);
                }
                for (i, draw) in view.scene.draws.iter().enumerate() {
                    if changed.contains(&i) {
                        self.renderer.update_dynamic_surface(
                            &mut view.prepared,
                            i,
                            &draw.borrowed(),
                            draw.view_projection.unwrap_or(view.scene.camera),
                            view.scene.fog,
                        )?;
                    } else {
                        self.renderer.update_camera(
                            &view.prepared,
                            i,
                            draw.view_projection.unwrap_or(view.scene.camera),
                            view.scene.fog,
                        )?;
                    }
                }
                self.renderer.sync_light_table(
                    &mut view.prepared,
                    view.scene.light_table(),
                    view.scene.light_table_generation(),
                )?;
                let actor_poses = crate::auction_scene::result_layout(result.state.characters)?;
                let actor_draws = self.assets.result_actors.draws_result(
                    &actor_poses,
                    &result.actor_light,
                    sample.eye,
                )?;
                if actor_draws.len() != result.actor_draws {
                    return Err("result actor draw count changed during flyby".into());
                }
                for (i, draw) in actor_draws.iter().enumerate() {
                    self.renderer.update_surface(
                        &mut result.actors,
                        i,
                        &draw.borrowed(),
                        view.scene.camera,
                        view.scene.fog,
                    )?;
                }
            }
        }
        if let Some(receiver) = &result.cutscene_pending {
            match receiver.try_recv() {
                Ok(state) => {
                    result.state = state?;
                    result.cutscene_pending = None;
                    if result.state.end_requested.is_none() && !result.state.cut_scene_unhandled {
                        return Err("Result CutSceneEnded did not request Game.End".into());
                    }
                    let sender = view
                        ._fresh_session
                        .as_ref()
                        .ok_or("Result worker missing at completion")?;
                    let (reply, answer) = mpsc::channel();
                    sender
                        .stall_send(
                            FreshRequest::ResultComplete { reply },
                            openmt2001::stall_site!("channel send"),
                        )
                        .map_err(|e| e.to_string())?;
                    result.completed = Some(answer);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("Result event worker disconnected".into());
                }
            }
        }
        if let Some(receiver) = &result.completed {
            match receiver.try_recv() {
                Ok(status) => {
                    let status = status?;
                    // Discard a status poll queued before completion. Its old
                    // result request must never restart the presentation.
                    view.status_pending = None;
                    view.stats_requested = true;
                    view.live_status = Some(status);
                    view.result = None;
                    view.keys = [false; 4];
                    view.taps = [false; 4];
                    view.mouse_buttons = [false; 2];
                    view.drag = [0; 2];
                    return self.draw_result(presenter);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("Result completion worker disconnected".into());
                }
            }
        }
        if let (Some(fireworks), Some(index)) = (&result.fireworks, result.fireworks_draw) {
            let draw = &mut view.scene.draws[index];
            crate::result_presentation::particles_gpu::fill(draw, fireworks.points(), view.camera)?;
            self.renderer.update_surface(
                &mut view.prepared,
                index,
                &draw.borrowed(),
                view.scene.camera,
                None,
            )?;
        }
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
        self.renderer.draw_prepared(
            &self.frame_target.world_color_view,
            &self.frame_target.world_depth_view,
            &view.prepared,
        );
        self.renderer.draw_world_overlay(
            &self.frame_target.world_color_view,
            &self.frame_target.world_depth_view,
            &result.actors,
        );
        self.frame_target.finish_world(&self.renderer);
        // 4b27e0 draws the bars over the world, before the caption, and the
        // HUD stays hidden for the whole sequence.
        let height = result.controller.letterbox_height();
        if result.letterbox.as_ref().is_none_or(|(h, _)| *h != height) {
            let bars = result_cut_scene::letterbox(&result.controller);
            result.letterbox = Some((height, opening::prepare_overlay(&self.renderer, &[bars])?));
        }
        if let Some((_, bars)) = &result.letterbox {
            self.renderer.draw_full_window_overlay(
                &self.frame_target.color_view,
                &self.frame_target.depth_view,
                bars,
            );
        }
        if let Some((card, alpha)) = result.controller.card() {
            if result
                .logo
                .as_ref()
                .is_none_or(|(c, a, _)| *c != card || *a != alpha)
            {
                result.logo = Some((
                    card,
                    alpha,
                    self.assets
                        .opening
                        .prepare_card(&self.renderer, card, alpha)?,
                ));
            }
            if let Some((_, _, scene)) = &result.logo {
                self.renderer.draw_overlay(
                    &self.frame_target.color_view,
                    &self.frame_target.depth_view,
                    scene,
                );
            }
        } else {
            result.logo = None;
        }
        let title_id = (result.controller.title_visible() && result.state.has_title())
            .then_some(result.state.title_revision);
        let credit_row = result.controller.credit_row();
        let text_alpha = result.controller.alpha();
        if (title_id.is_none() && credit_row.is_none()) || text_alpha == 0 {
            result.title = None;
        } else if result.title.as_ref().is_none_or(|(id, row, alpha, _)| {
            *id != title_id || *row != credit_row || *alpha != text_alpha
        }) {
            let scene = if let Some(row) = credit_row {
                self.assets.result_text.prepare_credit(
                    &self.renderer,
                    &result.state,
                    row,
                    text_alpha,
                )?
            } else {
                self.assets
                    .result_text
                    .prepare(&self.renderer, &result.state, text_alpha)?
            };
            result.title = scene.map(|scene| (title_id, credit_row, text_alpha, scene));
        }
        if let Some((_, _, _, title)) = &result.title {
            self.renderer.draw_overlay(
                &self.frame_target.color_view,
                &self.frame_target.depth_view,
                title,
            );
        }
        self.present_frame(presenter)?;
        Ok(true)
    }

    pub fn draw(&mut self, presenter: &Presenter) -> Result<(), String> {
        let _scope = self.assets.inputs.capabilities.enter();
        let saved_city = self.presenting_saved_city();
        let result = {
            let _scope = self.assets.inputs.capabilities.enter();
            self.draw_inner(presenter)
        };
        // A frame that returned before presenting must not leave passes pending.
        self.renderer.flush_batch();
        if saved_city || self.presenting_saved_city() {
            result.map_err(|error| format!("Load Game: present saved city: {error}"))
        } else {
            result
        }
    }

    fn presenting_saved_city(&self) -> bool {
        (self.loading.is_some() && !self.loading_from_setup && !self.loading_connected)
            || self
                .inspection
                .as_ref()
                .is_some_and(|view| view.saved_camera)
    }

    fn draw_inner(&mut self, presenter: &Presenter) -> Result<(), String> {
        let _stage = openmt2001::stall_stage!("Intro draw");
        let now = Instant::now();
        self.city_ui_clock.advance_process_counter(
            now.saturating_duration_since(self.city_ui_updated),
            self.inspection.is_some(),
            &self.assets.process_runtime,
        )?;
        self.city_ui_updated = now;
        // Failed/cancelled loads return to the frontend without a retained city.
        // An accepted start below arms monitoring again in this same draw pass.
        if self.loading.is_none()
            && self
                .inspection
                .as_ref()
                .is_none_or(|view| view._fresh_session.is_none())
        {
            openmt2001::stall::end_session();
        }
        openmt2001::stall::dialog(self.inspection.as_ref().is_some_and(|view| {
            view.game_options.open
                || view.settings_menu.page.is_some()
                || view.save_dialog.visible
                || view.prompts.visible()
                || view.result.is_some()
                || view.auction.scene.is_some()
        }));
        self.assets.scene.world_size = self.world_size;
        if let Some(view) = &mut self.inspection
            && view.scene.world_size != self.world_size
        {
            view.scene.world_size = self.world_size;
            view.reframe_pending = true;
        }
        self.service_attract(Instant::now())?;
        if let Some(view) = &mut self.inspection {
            sync_graphics_options(
                &mut view.scene,
                &self.renderer,
                &mut view.prepared,
                view.settings_menu.graphics,
                self.fog_enabled,
            )?;
            // Options updates are live even while the city camera and clock
            // are stationary. Tree retention makes unchanged frames cheap.
            if let Some(trees) = &mut view.trees {
                for index in trees.set_detail(
                    &mut view.scene,
                    view.camera,
                    view.settings_menu.graphics.detail,
                )? {
                    let draw = &view.scene.draws[index];
                    self.renderer.update_dynamic_surface(
                        &mut view.prepared,
                        index,
                        &draw.borrowed(),
                        draw.view_projection.unwrap_or(view.scene.camera),
                        view.scene.fog,
                    )?;
                }
            }
        }
        let graphics = self
            .menu
            .as_ref()
            .map_or(self.graphics_levels, |menu| menu.settings.graphics);
        sync_graphics_options(
            &mut self.assets.scene,
            &self.renderer,
            &mut self.prepared,
            graphics,
            self.fog_enabled,
        )?;
        // App serviced focus and fed admitted physical samples at redraw entry.
        self.service_camera_turns();
        self.poll_camera_worker()?;
        let camera_start_ready = self.process_start_ready();
        if !camera_start_ready && let Some(menu) = &mut self.menu {
            if menu.load.request.is_some() {
                menu.load.message = Some(
                    self.camera_worker_failure
                        .clone()
                        .unwrap_or_else(|| "Finishing previous city before loading...".into()),
                );
            }
            if menu.single.request.is_some() {
                menu.single.message = Some(
                    self.camera_worker_failure
                        .clone()
                        .unwrap_or_else(|| "Finishing previous city before starting...".into()),
                );
            }
            // Skirmish request/busy remains retained; its ordinary start error
            // is surfaced by finish on a terminal failure, not fake completion.
            if menu.skirmish.request.is_some()
                && let Some(error) = &self.camera_worker_failure
            {
                menu.skirmish.finish(Some(error.clone()));
            }
        }
        self.commit_menu_settings()?;
        // A host worker reuses the same original byte inputs and shared assembler.
        // Native startup enables gameplay; player pause owns reason3 separately.
        // The worker retains its Lua VM and world until inspection is dismissed.
        if !self.refreshing_fresh
            && !self.loading_quicksave
            && self.menu.as_ref().is_some_and(|m| {
                if self.loading_connected {
                    !m.multiplayer.busy
                } else if self.loading_skirmish {
                    !m.skirmish.busy
                } else if self.loading_from_setup {
                    !m.single.visible || !m.single.busy
                } else {
                    !m.load.visible
                }
            })
        {
            self.loading = None;
        }
        if self.loading.is_none()
            && self.inspection.is_some()
            && self.refresh_retry.due(Instant::now())
            && let Err(error) = self.refresh_fresh_city()
        {
            self.refresh_retry.reject(error);
        }
        // Normal level startup4b9fa0->4b9d40 writes this mode6 overview
        // at4b9e5f..91. Represent the same pose in retained city controls;
        // clicking a block then uses the original120/80 dimensions.
        let (mut inspection_camera, mut inspection_controls) = fresh_city_camera();
        if self.refreshing_fresh
            && let Some(view) = &self.inspection
        {
            inspection_controls = view.controls;
            inspection_camera = view.camera;
        }
        self.start_requested_city(inspection_camera)?;
        if self.loading.is_some() || self.inspection.is_some() {
            self.backdrop_audio.stop();
        }
        self.receive_loading(inspection_camera, inspection_controls)?;
        self.service_camera_requests()?;
        // Loading can replace the retained city during this frame.
        if let Some(view) = &mut self.inspection
            && view.scene.world_size != self.world_size
        {
            view.scene.world_size = self.world_size;
            view.reframe_pending = true;
        }
        self.refresh_inspection_projection()?;
        // Prompts leave the camera callback and its independent input gate live.
        if !self.inspection.as_ref().is_some_and(|v| {
            v.auction.scene.is_some()
                || v.result.is_some()
                || v.result_pending.is_some()
                || v.live_status
                    .as_ref()
                    .is_some_and(|s| s.result_request.is_some() || s.result_review.is_some())
        }) {
            self.inspection_update()
                .map_err(|error| format!("Update city camera: {error}"))?;
        }
        // Legacy callbacks above have now advanced the current camera. Audio
        // reads those triples, independently of render interpolation. Native
        // endpoints retain the listener published by their ordered owner.
        if let Some(view) = &mut self.inspection {
            camera_live::audio::service_frame(view, self.focus.sent() == self.focus.completed())?;
        }
        self.poll_world_sessions()?;
        self.poll_adjustment()?;
        self.sync_management_selection()?;
        self.poll_planning()?;
        let refresh = self.poll_session_replies()?;
        // The replies above are the last to move the logic tick this frame.
        let now = Instant::now();
        if let Some(view) = &mut self.inspection {
            view.track_pulse(now);
        }
        self.flush_actor_reframes()?;
        let counter = self
            .assets
            .process_runtime
            .count822d38()
            .map_err(|e| e.to_string())?;
        if self.inspection.is_some()
            && let Some(menu) = &mut self.menu
        {
            menu.observe_ui_tick(counter);
        }
        let service_save = !self.focus_pending() && self.loading.is_none();
        if let Some(view) = &mut self.inspection {
            view.operations.ui_tick = counter;
            view.save_dialog.ui_tick = counter;
            if view.save_visible() {
                // Input services can outnumber central ticks at high frame
                // rates, or skip ticks at low rates. Save consumes this same
                // 50 Hz counter that clocks the frontend Load picker.
                let pointer = view
                    .pointer
                    .filter(|_| service_save)
                    .map(|p| p.map(|v| v as f32 * 0.5));
                view.save_dialog
                    .service_held(&self.assets.save_dialog, pointer);
            }
            view.settings_menu.observe_ui_tick(counter);
        }
        if self.draw_result(presenter)? {
            return Ok(());
        }
        // `draw_result` may have retired the city this very frame (the
        // statistics Ok returns to the level list), after the session replies
        // above asked for a refresh: there is nothing left to refresh then.
        if super::refresh::refresh_still_wanted(refresh, self.inspection.is_some()) {
            self.refresh_fresh_city()?;
        }
        if self.draw_auction(presenter)? {
            return Ok(());
        }
        if self.draw_inspection(presenter)? {
            return Ok(());
        }

        self.draw_frontend(presenter, None)
    }
}

/// 0x4b9480 services fireworks once per main/render iteration, separately
/// from the result controller's central 50 Hz clock.
pub(super) fn result_fireworks_frame(
    fireworks: &mut crate::result_presentation::fireworks::Fireworks,
) -> Result<Vec<crate::result_presentation::fireworks::Cue>, String> {
    fireworks.tick()?;
    Ok(fireworks.take_sounds())
}

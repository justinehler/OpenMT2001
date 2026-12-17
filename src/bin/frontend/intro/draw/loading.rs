//! `Intro::receive_loading`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Intro {
    /// The GPU scene for a snapshot's draws. A refresh of an unchanged city
    /// keeps the GPU draws the retained view already holds and writes only
    /// what differs; anything else is prepared from scratch. The flag says the
    /// retained view's GPU scene was shared and is now stale.
    fn prepare_snapshot(
        &self,
        retain: bool,
        draws: &[openmt2001::render::TexturedDraw<'_>],
        scene: &Scene,
    ) -> Result<(PreparedScene, bool), String> {
        if retain && let Some(previous) = &self.inspection {
            let before: Vec<_> = previous.scene.draws.iter().map(|d| d.borrowed()).collect();
            if let Some(prepared) = self.renderer.prepare_retaining(
                draws,
                scene.camera,
                scene.fog,
                &previous.prepared,
                &before,
                previous.hover_colour.tinted_draws(),
            )? {
                if std::env::var_os("OPENMT2001_VERIFY_RETAIN").is_some() {
                    let fresh = self.renderer.prepare_city(draws, scene.camera, scene.fog)?;
                    let (kept, expected) = (
                        self.renderer.fingerprint(&prepared)?,
                        self.renderer.fingerprint(&fresh)?,
                    );
                    let different: Vec<_> = (0..kept.len())
                        .filter(|&i| kept[i] != expected[i])
                        .collect();
                    if different.is_empty() {
                        eprintln!(
                            "RETAIN verified: {} draws equal a fresh prepare",
                            kept.len()
                        );
                    } else {
                        eprintln!(
                            "RETAIN MISMATCH: {} of {} draws differ, first {:?}: kept {:?} fresh {:?}",
                            different.len(),
                            kept.len(),
                            &different[..different.len().min(8)],
                            kept[different[0]],
                            expected[different[0]]
                        );
                    }
                }
                return Ok((prepared, true));
            }
        }
        Ok((
            self.renderer.prepare_city(draws, scene.camera, scene.fog)?,
            false,
        ))
    }

    pub(super) fn receive_loading(
        &mut self,
        inspection_camera: CameraSample,
        inspection_controls: openmt2001::camera::BlockCamera,
    ) -> Result<(), String> {
        if let Some(rx) = &self.loading {
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(e) => Some(Err(e.to_string().into())),
            };
            if let Some(result) = result {
                self.loading = None;
                let refreshing = self.refreshing_fresh;
                let quicksave_load = std::mem::take(&mut self.loading_quicksave);
                self.refreshing_fresh = false;
                if let Ok(loaded) = &result
                    && matches!(loaded.scene, LoadedScene::Retained(_))
                {
                    let loaded = result.expect("checked Ok");
                    let outcome =
                        self.apply_retained_refresh(loaded, inspection_camera, refreshing);
                    if let Some(menu) = &mut self.menu {
                        match outcome {
                            Ok(()) => {
                                self.refresh_retry.complete();
                                if self.loading_connected {
                                    menu.multiplayer.finish(None);
                                } else if self.loading_skirmish {
                                    menu.skirmish.finish(None);
                                } else if self.loading_from_setup {
                                    menu.single.message = None;
                                } else {
                                    menu.load.message = None;
                                }
                            }
                            Err(e) => {
                                if refreshing {
                                    self.refresh_retry.reject(e.to_string());
                                    eprintln!("Scene refresh deferred: {e}");
                                }
                                if self.loading_connected {
                                    menu.multiplayer.finish(Some(e.to_string()));
                                } else if self.loading_skirmish {
                                    menu.skirmish.finish(Some(e.to_string()));
                                } else if self.loading_from_setup {
                                    menu.single.message = Some(e.to_string());
                                } else {
                                    menu.load.refuse(e);
                                }
                            }
                        }
                        if self.loading_from_setup {
                            menu.single.busy = false;
                        } else {
                            menu.load.busy = false;
                        }
                        menu.invalidate();
                    }
                    return Ok(());
                }
                let shared_previous = std::cell::Cell::new(false);
                let result = result.and_then(|mut loaded| {
                    let camera_initial = if loaded.camera_publisher.is_some() {
                        Some(camera_producer::Initial::from_loaded(&loaded, camera_producer::Controls {
                                camera: inspection_camera, controls: inspection_controls,
                                inertia: openmt2001::camera::BlockCameraInertia::new(inspection_camera.eye, inspection_camera.target),
                                saved: false, building: false, building_angle: 0., selected: None,
                            })?)
                    } else { None };
                    let (inspection_camera, inspection_controls) = camera_initial.as_ref()
                        .map(|i|(i.active.camera,i.active.controls))
                        .or(loaded.saved_viewpoint).unwrap_or((inspection_camera, inspection_controls));
                    let retained_session = loaded.fresh_session.or_else(|| {
                        if refreshing {
                            self.inspection
                                .as_ref()
                                .and_then(|view| view._fresh_session.clone())
                        } else {
                            None
                        }
                    });
                    let graphics_levels = self.inspection.as_ref().map_or(self.graphics_levels,
                        |view| view.settings_menu.graphics);
                    let star_detail = self.inspection.as_ref().map_or(Some(graphics_levels.detail),
                        Inspection::normal_star_detail);
                    let layout_version = loaded.layout_version;
                    let committed_layout = loaded.committed_layout.take();
                    let relight_hour = loaded
                        .snapshot_hour
                        .or_else(|| loaded.environment_time.map(|(hour, _)| hour));
                    let window_texture_revision = loaded.window_texture_revision;
                    let mut scene = match loaded.scene {
                        LoadedScene::Full(scene) => *scene,
                        LoadedScene::Retained(_) => {
                            return Err("retained city update entered full load path".into());
                        }
                    };
                    let world_size_changed = scene.world_size != self.world_size;
                    scene.world_size = self.world_size;
                    scene.apply_water_options(graphics_levels.water_effects, graphics_levels.detail)?;
                    scene.apply_halo_options(graphics_levels.halos, graphics_levels.detail)?;
                    scene.set_signal_distance(graphics_levels.distance)?;
                    scene.set_street_furniture_distance(graphics_levels.distance)?;
                    let mut detail_visibility = loaded.detail_visibility;
                    if refreshing && let Some(previous) = &self.inspection {
                        scene.retain_environment(&previous.scene)?;
                    }
                    let mut environment_changed = if let Some(tick) = loaded.logic_tick {
                        scene.advance_environment(tick, inspection_camera.eye)?
                    } else {
                        Vec::new()
                    };
                    if let Some((hour, counter)) = loaded.environment_time {
                        environment_changed.extend(scene.advance_daylight(hour, counter, inspection_camera)?);
                    }
                    let distance_scale = self.assets.scene.draw_distance_scale();
                    if scene.draw_distance_scale() != distance_scale {
                        scene.set_draw_distance_scale(distance_scale)?;
                        environment_changed.extend(scene.reframe(inspection_camera)?);
                    }
                    if scene.fog_enabled() != self.fog_enabled {
                        scene.set_fog_enabled(self.fog_enabled)?;
                    }
                    environment_changed.extend(loaded.updated_city_draws);
                    let environment_changed = normal_city_scene_updates(
                        &mut scene, inspection_camera, star_detail, environment_changed,
                    )?;
                    let mut trees = loaded.trees;
                    let people = loaded.people;
                    let vehicles = loaded.vehicles;
                    let transport = loaded.transport;
                    if let Some((source, year, hour)) = loaded.status {
                        eprintln!("[session] Loaded {source}: year {year}, hour {hour}");
                    }
                    if let Some(menu) = &self.menu {
                        menu.validate_inspection_names(&scene)?;
                    }
                    let pulse_draw = retained_session.as_ref()
                        .and(self.assets.city_pulse.as_ref()).map(|assets| {
                            let index = scene.draws.len();
                            scene.draws.push(assets.empty_draw(&self.assets.result_firework_texture));
                            index
                        });
                    let smoke_draw = retained_session.as_ref().map(|_| {
                        let index = scene.draws.len();
                        scene.draws.push(crate::chimney_smoke_scene::empty(&self.assets.dust));
                        index
                    });
                    // Apply camera reframes and per-view actor/detail visibility
                    // BEFORE GPU preparation so `prepare_retaining` matches the
                    // final draw contents directly and uploads every changed
                    // draw at most once.
                    if world_size_changed || trees.is_some() || people.is_some() || vehicles.is_some() || transport.is_some() {
                        let changed = scene.reframe(inspection_camera)?;
                        let _ = normal_city_scene_updates(
                            &mut scene, inspection_camera, star_detail, changed,
                        )?;
                    }
                    let gameplay_levels = self.inspection.as_ref().map_or(self.gameplay_levels,
                        |view| view.settings_menu.gameplay);
                    let draw_distance = u32::from(graphics_levels.distance);
                    let _ = detail_visibility.reframe(&mut scene, inspection_camera,
                        draw_distance as u8)?;
                    if let Some(trees) = &mut trees {
                        let _ = trees.reframe(&mut scene, inspection_camera, graphics_levels.detail)?;
                    }
                    if let Some(people) = &people {
                        let _ = people.reframe(&mut scene, inspection_camera, draw_distance)?;
                    }
                    if let Some(vehicles) = &vehicles {
                        let _ = vehicles.reframe(&mut scene, inspection_camera, draw_distance)?;
                        // The loaded road tick's crossing masks (0x44dbe0 glows).
                        let _ = scene.set_signal_lanes(vehicles.signal_lanes())?;
                    }
                    if let Some(transport) = &transport {
                        let _ = transport.reframe(&mut scene, inspection_camera, draw_distance)?;
                    }
                    let _ = environment_changed;
                    let draws = scene.draws.iter().map(|d| d.borrowed()).collect::<Vec<_>>();
                    let profile_prepare = std::env::var_os("OPENMT2001_PROFILE_SNAPSHOTS")
                        .map(|_| Instant::now());
                    let (mut prepared, shared) = self.prepare_snapshot(
                        refreshing,
                        &draws,
                        &scene,
                    )?;
                    shared_previous.set(shared);
                    self.renderer.sync_light_table(
                        &mut prepared,
                        scene.light_table(),
                        scene.light_table_generation(),
                    )?;
                    if let Some(started) = profile_prepare {
                        eprintln!(
                            "Snapshot frontend tick{:?} refreshing{refreshing} reuse_city{} full_prepare{} draws{} detached_prepare host elapsed {:?}; includes waits, excludes subsequent updates and GPU execution",
                            loaded.logic_tick, loaded.reuse_city,
                            !shared, draws.len(), started.elapsed(),
                        );
                    }
                    let capacity = self.assets.selection.marker_surface(
                        Some(crate::selection::Hit {
                            category: 0,
                            building: None,
                        }),
                        Some(crate::selection::Hit {
                            category: 1,
                            building: None,
                        }),
                        &scene,
                        0,
                    )?;
                    let mut draw = capacity.draw();
                    draw.mode = openmt2001::render::SurfaceMode::StaticLit;
                    let markers = self.renderer.prepare(&[draw], scene.camera, scene.fog)?;
                    let mut locator = self.menu.as_ref().map(|menu| {
                        if let Some(inputs) = loaded.runtime_locator.as_ref() {
                            menu.locator_assets().runtime_state(inputs).map(Some)
                        } else {
                            menu.locator_assets().state(&scene)
                        }
                    }).transpose()?.flatten();
                    if locator.is_none() && loaded.city_people.is_some() {
                        locator = self
                            .menu
                            .as_ref()
                            .map(|m| m.locator_assets().people_state())
                            .transpose()?;
                    }
                    if let (Some(locator), Some(report)) = (&mut locator, loaded.city_people) {
                        locator.attach_people(report);
                    }
                    if let Some(locator) = &mut locator {
                        if let Some(players) = loaded.player_info {
                            locator.attach_players(players);
                        }
                        locator.refresh_scene(&scene);
                        locator.attach_polls(loaded.consumer_polls);
                        locator.attach_ownership(loaded.city_ownership);
                        locator.attach_rights(loaded.city_rights);
                        locator.attach_prestige(loaded.city_prestige);
                    }
                    let mut era_audio_player = crate::era_audio::Player::new(
                        self.assets.era_audio.clone());
                    if let Some(process)=&self.process_frontend {era_audio_player.bind_audio(process.borrow().audio.clone())?;}
                    else {era_audio_player.set_levels(self.audio_levels.music,self.audio_levels.effects);}
                    let mut auction_audio_player = crate::auction_audio::Player::new(
                        self.assets.auction_audio.clone());
                    if let Some(process)=&self.process_frontend {auction_audio_player.bind_audio(process.borrow().audio.clone());}
                    else {auction_audio_player.set_level(self.audio_levels.effects);}
                    let mut transport_audio_player = crate::transport_audio::Player::new(
                        self.assets.transport_audio.clone());
                    if let Some(process)=&self.process_frontend {transport_audio_player.bind_audio(process.borrow().audio.clone());}
                    else {transport_audio_player.set_level(self.audio_levels.effects);}
                    if !refreshing && self.process_frontend.as_ref().is_none_or(|process| process.borrow().effects_enabled()) {
                        transport_audio_player.activate_city();
                    }
                    transport_audio_player.set_listener(inspection_camera.eye, inspection_camera.target);
                    let mut gameplay_sound_player = crate::gameplay_sound::Player::new(
                        self.assets.gameplay_sound.clone());
                    if let Some(process)=&self.process_frontend {gameplay_sound_player.bind_audio(process.borrow().audio.clone());}
                    else {gameplay_sound_player.set_level(self.audio_levels.effects);}
                    // Native fresh startup 4b9f3f calls 4806b0 with the
                    // current era, selecting its music through 4ad6f0.
                    // Later decade changes use the same 4806b0 callback.
                    let mut settings_menu = crate::settings_menu::View::default();
                    settings_menu.graphics = graphics_levels;
                    settings_menu.gameplay = gameplay_levels;
                    let camera_inbox = loaded.camera_inbox;
                    let imported_cameras = loaded.imported_cameras;
                    let pending_music_era=loaded.music_era;
                    let mut view = Inspection {
                        navigator_input: loaded.navigator_input,
        citizen: Default::default(),
                        tutorial_start: camera_producer::TutorialStart::new(loaded.tutorial_session),
                        music_admission:self.focus.enabled().then(||self.focus.music_admission()),
                        camera_epoch: loaded.camera_epoch,
                        camera_turns: Default::default(),
                        camera_producer: None,
                        camera_ready: None,
                        camera_endpoint: None,
                        camera_script_inbox: loaded.camera_script_inbox,
                        camera_capture_pending: None,
                        camera_ui: None,
                        ui_graph:None,
                        camera_navigation:None,
                        camera_focus:camera_live::focus::Focus::default(),
                        navigation_click_latched:false,
                        save_profile_root: loaded.save_profile_root,
                        saved_camera: loaded.saved_viewpoint.is_some(),
                        result_pending: None,
                        result: None,
                        auction_requests: loaded.auction_requests,
                        auction_audio_requests: loaded.auction_audio_requests,
                        auction_audio_player,
                        transport_audio_requests: loaded.transport_audio_requests,
                        transport_audio_player,
                        era_audio_requests: loaded.era_audio_requests,
                        era_audio_player,
                        gameplay_sound_requests: loaded.gameplay_sound_requests,
                        gameplay_sound_player,
                        auction: crate::auction_bridge::View::default(),
                        auction_panel: crate::auction_panel::View::default(),
                        planning: None,
                        planning_pending: None,
                        planning_pressed: false,
                        live_status: None,
                        time_panel: crate::time_panel::View::default(),
                        cash_arrow: crate::cash_arrow::View::default(),
                        dust: crate::dust_scene::View::default(),
                        time_pressed: None,
                        game_options: crate::game_options::View::default(),
                        save_dialog: crate::save_dialog::View::default(),
                        secondary_fade: Default::default(),
                        save_pending: None,
                        quicksave_pending: None,
                        connected: self.loading_connected,
                        options_ack: options_ack::Gate::default(),
                        save_delete_pending: None,
                        settings_menu,
                        detail_visibility,
                        pulse_draw,
                        pulse_state: None,
                        smoke_draw,
                        smoke_state: None,
                        effects_revision: 0,
                        status_pending: None,
        pending_input_admission: None,
                        environment_pending: None,
                        environment_tick: loaded.logic_tick.unwrap_or(0),
                        environment_time: loaded.environment_time,
                        last_status_query: Instant::now() - std::time::Duration::from_secs(1),
                        last_snapshot: Instant::now(),
                        construction_active: loaded.construction_active,
                        construction: loaded.construction,
                        snapshot_tick: loaded.logic_tick.unwrap_or(0),
                        snapshot_needed: false,
                        build_submitted_tick: None,
                        hud_cache: Default::default(),
                        card_input: crate::card_panel::Input::default(),
                        card_selection: None,
                        prompts: crate::prompt::SharedState::default(),
                        event_list: crate::event_list::View::default(),
                        stats_panel: crate::stats_panel::View::default(),
                        market_share_panel: crate::market_share_panel::View::default(),
                        stats_requested: false,
                        tutorial_camera_seen: 0,
                        auction_notice: crate::auction_notice::State::default(),
                        notifications: crate::notice_panel::View::default(),
                        prompt_reply: None,
                        block_information: loaded.block_information,
                        utility_report: crate::utility_report::View::default(),
                        property_pending: None,
                        rights_pending: None,
                        chat_panel: crate::chat_panel::Panel::default(),
                        comparison: loaded.comparison.map(crate::comparison::View::new),
                        trees,
                        people,
                        people_pending: None,
                        people_tick: loaded.logic_tick,
                        people_motion_clock: Default::default(),
                        transport_motion_clock: Default::default(),
                        pulse_clock: Default::default(),
                        marker_updates: Default::default(),
                        vehicles,
                        vehicles_pending: None,
                        transport,
                        transport_pending: None,
                        transport_tick: loaded.logic_tick,
                        _fresh_session: retained_session,
                        adjustment: None,
                        retiring_adjustments: Vec::new(),
                        operations: crate::business_view::View::default(),
                        locator,
                        locator_blocked: false,
                        information: None,
                        details_visible: true,
                        details_transition: Default::default(),
                        details_pressed: false,
                        toolbar_input: Default::default(),
                        city_click: Default::default(),
                        toolbar_right_held: false,
                        toolbar_bounds: self.menu.as_ref().ok_or("ordinary toolbar assets missing")?
                            .locator_assets().ordinary_toolbar_bounds(),
                        toolbar_regions: [None;3],
                        detail_icons: if refreshing && self.inspection.is_some() {
                            Default::default()
                        } else { self.assets.navigation.prepare_details(&self.renderer)? },
                        detail_bounds: self.assets.navigation.detail_bounds,
                        navigator: self
                            .assets
                            .navigator
                            .prepare_with_ownership(&self.renderer, &loaded.navigator_owners)?,
                        navigator_owners: loaded.navigator_owners,
                        navigator_bounds: self.assets.navigator.bounds,
                        navigator_hover: Default::default(),
                        navigator_pressed: false,
                        tutorial_go_to_block_pressed: false,
                        tooltip: None,
                        tooltip_state: None,
                        world_tooltip: None,
                        world_tooltip_state: None,
                        pause_banner: Default::default(),
                        icon_tooltip_dwell: crate::tooltip::IconDwell::default(),
                        navigation: if refreshing && self.inspection.is_some() {
                            Default::default()
                        } else { self.assets.navigation.prepare(&self.renderer)? },
                        navigation_bounds: self.assets.navigation.bounds,
                        navigation_pressed: false,
                        double_click: crate::navigation::DoubleClick::default(),
                        strategic: camera_initial.as_ref().map_or(loaded.saved_prior_mode == Some(3), |initial|initial.strategic()),
                        return_camera: None,
                        reframe_pending: false,
                        scene,
                        layout_version,
                        relight_hour,
                        window_texture_revision,
                        landlord_medallion_draws: loaded.landlord_medallion_draws,
                        prepared,
                        markers,
                        camera: inspection_camera,
                        controls: inspection_controls,
                        building_angle: 0.,
                        building_camera: false,
                        inertia: openmt2001::camera::BlockCameraInertia::new(
                            inspection_camera.eye,
                            inspection_camera.target,
                        ),
                        keys: [false; 4],
                        taps: [false; 4],
                        cursor: None,
                        mouse_buttons: [false; 2],
                        drag: [0; 2],
                        pointer: None,
                        world_pointer: None,
                        hovered: None,
                        selected: None,
                        title_state: None,
                        marker_state: None,
                        hover_colour: Default::default(),
                        started: Instant::now(),
                        tick: 0,
                    };
                    let needs_ui = camera_inbox.is_some() || (refreshing && self.inspection.as_ref()
                        .is_some_and(|old| old.camera_endpoint.is_some() && old.camera_ui.is_none()));
                    if needs_ui {
                        view.camera_ui = Some(camera_live::State::new(
                            camera_live::Globals::after_normal_initialization(camera_live::OriginalGraphicsPolicy::NormalD3d,false),
                            camera_live::Cursor::new(0,0)?, None, None));
                    }
                    if camera_inbox.is_some() && imported_cameras.is_none() {
                        return Err("review channel requires imported pair".into());
                    }
                    if refreshing && camera_inbox.is_some() {
                        return Err("scene refresh must retain its actual endpoint".into());
                    }
                    let property_install = if camera_inbox.is_some() {
                        let image = self.assets.inputs.image()?;
                        Some(camera_live::endpoint::PropertyInstall::capture(&self.assets.selection,&image)?)
                    } else {None};
                    let plan = if refreshing {
                        let previous = self.inspection.as_mut().ok_or("refresh has no retained inspection")?;
                        let menu = self.menu.as_ref().ok_or("refresh menu assets missing")?;
                        // Selection is a prospective presentation index, never
                        // the C stable key or raw current-selection authority.
                        view.selected = refresh::remap_selection(
                            previous.selected,
                            &previous.scene.inspection_buildings,
                            &view.scene.inspection_buildings,
                        );
                        let inputs = refresh::Inputs {
                            previous_buildings: &previous.scene.inspection_buildings,
                            next_scene: (&view.scene).into(),
                            locator_extents: menu.locator_assets().refresh_extents(),
                            business_owner: previous.live_status.as_ref().and_then(|s| s.business_owner),
                        };
                        // Borrow distinct production fields so the exact
                        // GPU-independent transaction also serves the tests.
                        let old = refresh::Owners {
                            locator: &mut previous.locator, adjustment: &mut previous.adjustment,
                            graph: &mut previous.ui_graph, ui: &mut previous.camera_ui,
                            navigation: &mut previous.camera_navigation, focus: &mut previous.camera_focus,
                            endpoint: &mut previous.camera_endpoint,
                            navigation_click_latched: &mut previous.navigation_click_latched,
                            tooltip: &mut previous.tooltip,
                            tooltip_state: &mut previous.tooltip_state,
                            icon_tooltip_dwell: &mut previous.icon_tooltip_dwell,
                            city_click: &mut previous.city_click,
                        };
                        let mut next = refresh::Owners {
                            locator: &mut view.locator, adjustment: &mut view.adjustment,
                            graph: &mut view.ui_graph, ui: &mut view.camera_ui,
                            navigation: &mut view.camera_navigation, focus: &mut view.camera_focus,
                            endpoint: &mut view.camera_endpoint,
                            navigation_click_latched: &mut view.navigation_click_latched,
                            tooltip: &mut view.tooltip,
                            tooltip_state: &mut view.tooltip_state,
                            icon_tooltip_dwell: &mut view.icon_tooltip_dwell,
                            city_click: &mut view.city_click,
                        };
                        Some(refresh::prepare(&old, &mut next, inputs,
                            menu.adjustment_assets(), &mut self.refresh_retry)?)
                    } else { None };
                    if let Some(initial) = camera_initial {
                        initial.active.put(&mut view);
                        view.return_camera = initial.normal_return;
                        view.camera_producer = Some(camera_producer::Producer::attach(&mut self.camera_parked,
                            loaded.camera_publisher.expect("prepared unique publisher"), &initial)?);
                    }
                    if !refreshing
                        && let Err(error) = loaded.interim_load_mode.install(
                            &mut view, &self.assets.selection, self.assets.navigation.camera,
                        )
                    {
                        if let Some(producer) = view.camera_producer.take() {
                            let (owner, _) = producer.retire();
                            self.camera_parked = Some(owner);
                        }
                        return Err(error.into());
                    }
                    Ok((
                        view,
                        plan,
                        camera_inbox,
                        property_install,
                        pending_music_era,
                        committed_layout,
                    ))
                });
                if let Some(menu) = &mut self.menu {
                    match result {
                        Ok((
                            mut view,
                            plan,
                            camera_inbox,
                            property_install,
                            pending_music_era,
                            committed_layout,
                        )) => {
                            if let Some(plan) = plan {
                                let previous = self
                                    .inspection
                                    .as_mut()
                                    .expect("prepared retained inspection");
                                refresh::commit(
                                    &mut refresh::Owners::of(previous),
                                    &mut refresh::Owners::of(&mut view),
                                    plan,
                                    &mut self.refresh_retry,
                                );
                                // From here through publication every operation is infallible.
                                // These five overlay states depend only on this Intro's
                                // immutable navigation assets and renderer, not city reports.
                                view.detail_icons = std::mem::take(&mut previous.detail_icons);
                                view.navigation = std::mem::take(&mut previous.navigation);
                                view.navigator_input = previous.navigator_input.take();
                                view.auction_requests = previous.auction_requests.take();
                                view.auction_audio_requests =
                                    previous.auction_audio_requests.take();
                                std::mem::swap(
                                    &mut view.auction_audio_player,
                                    &mut previous.auction_audio_player,
                                );
                                view.transport_audio_requests =
                                    previous.transport_audio_requests.take();
                                std::mem::swap(
                                    &mut view.transport_audio_player,
                                    &mut previous.transport_audio_player,
                                );
                                view.era_audio_requests = previous.era_audio_requests.take();
                                std::mem::swap(
                                    &mut view.era_audio_player,
                                    &mut previous.era_audio_player,
                                );
                                view.gameplay_sound_requests =
                                    previous.gameplay_sound_requests.take();
                                std::mem::swap(
                                    &mut view.gameplay_sound_player,
                                    &mut previous.gameplay_sound_player,
                                );
                                view.result = previous.result.take();
                                view.auction = std::mem::take(&mut previous.auction);
                                view.auction_panel = std::mem::take(&mut previous.auction_panel);
                                view.notifications = std::mem::take(&mut previous.notifications);
                                view.retiring_adjustments =
                                    std::mem::take(&mut previous.retiring_adjustments);
                                view.planning = previous.planning.take();
                                view.planning_pending = previous.planning_pending.take();
                                view.planning_pressed = previous.planning_pressed;
                                view.live_status = previous.live_status.take();
                                view.chat_panel = std::mem::take(&mut previous.chat_panel);
                                view.time_panel = std::mem::take(&mut previous.time_panel);
                                view.cash_arrow = std::mem::take(&mut previous.cash_arrow);
                                view.dust = std::mem::take(&mut previous.dust);
                                view.time_pressed = previous.time_pressed.take();
                                view.game_options = std::mem::take(&mut previous.game_options);
                                // A scene snapshot carries render state, not the selected
                                // profile identity. Keep the worker's writable save scope.
                                view.save_profile_root = previous.save_profile_root.take();
                                view.save_dialog = std::mem::take(&mut previous.save_dialog);
                                view.save_pending = previous.save_pending.take();
                                view.quicksave_pending = previous.quicksave_pending.take();
                                view.connected = previous.connected;
                                view.options_ack = std::mem::take(&mut previous.options_ack);
                                view.save_delete_pending = previous.save_delete_pending.take();
                                view.settings_menu = std::mem::take(&mut previous.settings_menu);
                                view.pulse_state = previous.pulse_state.take();
                                view.smoke_state = previous.smoke_state.take();
                                // Smooth Animations: the live city continues through a
                                // full snapshot rebuild. Its clocks move over, and the
                                // new actor layers pick up from the ones on screen;
                                // `reframe_pending` below rebuilds their draws.
                                view.pulse_clock = std::mem::take(&mut previous.pulse_clock);
                                view.people_motion_clock =
                                    std::mem::take(&mut previous.people_motion_clock);
                                view.transport_motion_clock =
                                    std::mem::take(&mut previous.transport_motion_clock);
                                let now = Instant::now();
                                if let Some(next) = view.people.as_mut() {
                                    crate::smooth_motion::carry_motion(
                                        next,
                                        previous.people.as_ref(),
                                        &mut view.people_motion_clock,
                                        now,
                                    );
                                }
                                if let Some(next) = view.transport.as_mut() {
                                    crate::smooth_motion::carry_motion(
                                        next,
                                        previous.transport.as_ref(),
                                        &mut view.transport_motion_clock,
                                        now,
                                    );
                                }
                                view.effects_revision = previous.effects_revision.wrapping_add(1);
                                view.status_pending = previous.status_pending.take();
                                view.last_status_query = previous.last_status_query;
                                view.snapshot_tick = view.logic_tick();
                                view.hud_cache = std::mem::take(&mut previous.hud_cache);
                                view.hud_cache.invalidate_city_effects();
                                let snap_tick = view.environment_tick;
                                view.snapshot_needed = previous.snapshot_needed;
                                view.build_submitted_tick =
                                    previous.build_submitted_tick.filter(|&submitted| {
                                        (snap_tick.wrapping_sub(submitted) as i32) <= 0
                                    });
                                if view.build_submitted_tick.is_some() {
                                    view.construction_active = true;
                                }
                                view.retain_operations_report(previous);
                                view.card_input = std::mem::take(&mut previous.card_input);
                                view.card_selection = previous.card_selection;
                                view.prompts = std::mem::take(&mut previous.prompts);
                                view.event_list = std::mem::take(&mut previous.event_list);
                                view.stats_panel = std::mem::take(&mut previous.stats_panel);
                                view.market_share_panel =
                                    std::mem::take(&mut previous.market_share_panel);
                                view.stats_requested = previous.stats_requested;
                                view.auction_notice = std::mem::take(&mut previous.auction_notice);
                                view.prompt_reply = previous.prompt_reply.take();
                                view.cursor = previous.cursor;
                                view.pointer = previous.pointer;
                                view.world_pointer = previous.world_pointer;
                                view.mouse_buttons = previous.mouse_buttons;
                                view.camera_capture_pending =
                                    previous.camera_capture_pending.take();
                                view.keys = previous.keys;
                                view.taps = previous.taps;
                                view.drag = previous.drag;
                                view.started = previous.started;
                                view.tick = previous.tick;
                                view.navigation_pressed = previous.navigation_pressed;
                                view.navigator_pressed = previous.navigator_pressed;
                                view.navigator_hover =
                                    std::mem::take(&mut previous.navigator_hover);
                                view.details_pressed = previous.details_pressed;
                                view.strategic = previous.strategic;
                                view.return_camera = previous.return_camera.map(|mut state| {
                                    state.selected = refresh::remap_selection(
                                        state.selected,
                                        &previous.scene.inspection_buildings,
                                        &view.scene.inspection_buildings,
                                    );
                                    state
                                });
                                let lost_building =
                                    previous.selected.is_some_and(|hit| hit.building.is_some())
                                        && view.selected.is_some_and(|hit| hit.building.is_none());
                                camera_producer::commit_refresh(previous, &mut view);
                                if lost_building && let Some(hit) = view.selected {
                                    // The snapshot may precede the demolition status update.
                                    // Use the same parent-block camera transaction in that order too.
                                    if !view.camera_turns.iter().any(|pending| matches!(pending.event,
                                        camera_producer::Event::Block { selected, .. } if selected == hit)) {
                                        view.focus_category(hit.category, &self.assets.selection);
                                    }
                                }
                                view.details_visible = previous.details_visible;
                                view.details_transition = previous.details_transition;
                                view.toolbar_input = std::mem::take(&mut previous.toolbar_input);
                                // Read the current event-thread sample; never
                                // derive it from a snapshot's stale camera flags.
                                view.toolbar_right_held = previous.toolbar_right_held;

                                if let Some(locator) = &mut view.locator
                                    && !locator.has_strategic()
                                {
                                    locator.select_poll_category(view.selected.and_then(|hit| {
                                        self.assets
                                            .selection
                                            .blocks
                                            .get(hit.category)
                                            .map(|block| block.id)
                                    }));
                                    locator.pointer(
                                        menu.locator_assets(),
                                        if view.strategic && view.adjustment.is_none() {
                                            view.pointer
                                        } else {
                                            None
                                        },
                                    );
                                }
                                if let (Some(comparison), Some(old)) =
                                    (&mut view.comparison, &previous.comparison)
                                {
                                    comparison.retain_ui_from(old);
                                }
                                view.utility_report = std::mem::take(&mut previous.utility_report);
                                view.sync_property_report_selection(&self.assets.selection.blocks);
                                view.utility_report.refresh_property_offer();
                                view.property_pending = previous.property_pending.take();
                                view.rights_pending = previous.rights_pending.take();
                                view.reframe_pending = true;
                            }
                            if !refreshing {
                                eprintln!(
                                    "{}: {} buildings; simulation paused",
                                    if self.loading_from_setup {
                                        "Scenario preview"
                                    } else {
                                        "Saved city inspection"
                                    },
                                    view.scene.building_count
                                );
                            }
                            if let Some(inbox) = camera_inbox {
                                let owner = self
                                    .camera_parked
                                    .take()
                                    .expect("one process camera Owner parked before native attach");
                                view.camera_endpoint =
                                    Some(camera_live::endpoint::Endpoint::with_property_install(
                                        owner,
                                        inbox,
                                        property_install
                                            .expect("prepared actual property install resources"),
                                    ));
                            }
                            self.refresh_retry.complete();
                            if !refreshing
                                && let Some(producer) = view.camera_producer.as_mut()
                                && let Some(sender) = &view._fresh_session
                            {
                                let (reply, result) = mpsc::channel();
                                if let Err(error) = sender.stall_send(
                                    FreshRequest::UiCameraReady { reply },
                                    openmt2001::stall_site!("channel send"),
                                ) {
                                    producer.invalidate(error.to_string());
                                }
                                view.camera_ready = Some(result);
                            }
                            if !refreshing {
                                if let Some(process) = &self.process_frontend {
                                    process.borrow_mut().stop_menu()?;
                                }
                                if view._fresh_session.is_some()
                                    && let Some(era) = pending_music_era
                                {
                                    view.era_audio_player.start_city_music(era)?;
                                }
                            }
                            let focus_sender = (!refreshing && self.focus.enabled())
                                .then(|| view._fresh_session.clone())
                                .flatten();
                            let committed_version = view.layout_version;
                            self.inspection = Some(view);
                            if let Some(committed) = committed_layout {
                                committed
                                    .store(committed_version, std::sync::atomic::Ordering::Release);
                            }
                            if let Some(sender) = focus_sender {
                                self.focus.attach(sender)?;
                                if let Some(process) = &self.process_frontend {
                                    process.borrow_mut().note_sent(self.focus.sent());
                                }
                            }
                            if quicksave_load {
                                self.quicksave_banner.show_loaded(Instant::now());
                            } else if self.loading_connected {
                                menu.multiplayer.finish(None);
                            } else if self.loading_skirmish {
                                menu.skirmish.finish(None);
                            } else if self.loading_from_setup {
                                menu.single.message = None;
                            } else {
                                menu.load.message = None;
                            }
                        }
                        Err(e) => {
                            if refreshing && shared_previous.get() {
                                // The failed snapshot wrote into the retained
                                // view's GPU buffers: make them match its scene.
                                if let Some(previous) = &mut self.inspection {
                                    let draws: Vec<_> =
                                        previous.scene.draws.iter().map(|d| d.borrowed()).collect();
                                    match self.renderer.prepare_city(
                                        &draws,
                                        previous.scene.camera,
                                        previous.scene.fog,
                                    ) {
                                        Ok(rebuilt) => previous.prepared = rebuilt,
                                        Err(error) => {
                                            eprintln!("Retained scene rebuild failed: {error}")
                                        }
                                    }
                                }
                            }
                            if refreshing {
                                // Keep the SAME inspection/endpoint running. A
                                // bounded retry sends the real Inspect request;
                                // no Intro::draw error reaches AppExit here.
                                self.refresh_retry.reject(e.to_string());
                                eprintln!("Scene refresh deferred: {e}");
                            }
                            if quicksave_load {
                                eprintln!("Quick-load failed: {e}");
                                self.quicksave_banner
                                    .show_load_failed(&e.to_string(), Instant::now());
                            } else if self.loading_connected {
                                menu.multiplayer.finish(Some(e.to_string()));
                            } else if self.loading_skirmish {
                                menu.skirmish.finish(Some(e.to_string()));
                            } else if self.loading_from_setup {
                                menu.single.message = Some(e.to_string())
                            } else {
                                menu.load.refuse(e)
                            }
                        }
                    }
                    if self.loading_from_setup {
                        menu.single.busy = false;
                    } else {
                        menu.load.busy = false;
                    }
                    menu.invalidate();
                }
            }
        }
        Ok(())
    }

    /// Apply a Phase B retained city refresh directly onto the draw thread's
    /// existing `Inspection`, keeping `previous.scene` and `previous.prepared`
    /// without cloning or re-preparing all city draws.
    ///
    /// All fallible validation, layer attachment checks, and `refresh::prepare`
    /// complete on detached values BEFORE mutating `self.inspection`.
    fn apply_retained_refresh(
        &mut self,
        mut loaded: LoadedInspection,
        inspection_camera: CameraSample,
        refreshing: bool,
    ) -> Result<(), crate::load::Failure> {
        if !refreshing {
            return Err("retained city update requires an active refresh".into());
        }
        if loaded.camera_inbox.is_some() {
            return Err("scene refresh must retain its actual endpoint".into());
        }
        if loaded.camera_publisher.is_some() {
            return Err("warm snapshot cannot allocate another producer".into());
        }
        let update = match loaded.scene {
            LoadedScene::Retained(update) => *update,
            LoadedScene::Full(_) => {
                return Err("full scene entered retained refresh path".into());
            }
        };
        let (
            remapped_selected,
            remapped_return_camera,
            next_locator,
            next_camera_ui,
            next_navigator,
            plan,
        ) = {
            let previous = self
                .inspection
                .as_mut()
                .ok_or("refresh has no retained inspection")?;
            if previous.layout_version != loaded.layout_version {
                return Err("retained scene layout version mismatch".into());
            }
            let extra_draws = usize::from(previous.pulse_draw.is_some())
                + usize::from(previous.smoke_draw.is_some());
            if previous.scene.draws.len() != update.draw_count + extra_draws {
                return Err("retained scene draw count mismatch".into());
            }
            if update.scaffold_range.end > previous.scene.draws.len() {
                return Err("retained scaffold range leaves scene".into());
            }
            if let Some(draws) = &update.scaffold_draws
                && draws.len() != update.scaffold_range.len()
            {
                return Err("retained scaffold draw count changed".into());
            }
            if let Some(prev_construction) = &previous.construction
                && prev_construction.range() != update.scaffold_range
            {
                return Err("retained scaffold range changed".into());
            }
            match (&mut loaded.people, &previous.people) {
                (Some(next), Some(prev)) => next.replace_attachment(prev)?,
                (None, None) => {}
                _ => return Err("resident layer presence changed on retained refresh".into()),
            }
            match (&mut loaded.vehicles, &previous.vehicles) {
                (Some(next), Some(prev)) => next.replace_attachment(prev)?,
                (None, None) => {}
                _ => return Err("vehicle layer presence changed on retained refresh".into()),
            }
            match (&mut loaded.transport, &previous.transport) {
                (Some(next), Some(prev)) => next.replace_attachment(prev)?,
                (None, None) => {}
                _ => return Err("transport layer presence changed on retained refresh".into()),
            }
            let menu = self.menu.as_ref().ok_or("refresh menu assets missing")?;
            menu.validate_inspection_building_names(&update.inspection_buildings)?;
            let next_navigator = if loaded.navigator_owners != previous.navigator_owners {
                Some(
                    self.assets
                        .navigator
                        .prepare_with_ownership(&self.renderer, &loaded.navigator_owners)?,
                )
            } else {
                None
            };
            let mut next_locator = if let Some(inputs) = loaded.runtime_locator.as_ref() {
                menu.locator_assets().runtime_state(inputs).map(Some)?
            } else {
                menu.locator_assets().state_from_records(
                    update.saved_business_catalog.as_ref(),
                    &previous.scene.saved_players,
                    update.saved_commodity_rows.as_ref(),
                )?
            };
            if next_locator.is_none() && loaded.city_people.is_some() {
                next_locator = Some(menu.locator_assets().people_state()?);
            }
            if let (Some(locator), Some(report)) = (&mut next_locator, loaded.city_people) {
                locator.attach_people(report);
            }
            if let Some(locator) = &mut next_locator {
                if let Some(players) = loaded.player_info {
                    locator.attach_players(players);
                }
                locator.refresh_scene_buildings(&update.inspection_buildings);
                locator.attach_polls(loaded.consumer_polls);
                locator.attach_ownership(loaded.city_ownership);
                locator.attach_rights(loaded.city_rights);
                locator.attach_prestige(loaded.city_prestige);
            }
            let mut next_camera_ui =
                if previous.camera_endpoint.is_some() && previous.camera_ui.is_none() {
                    Some(camera_live::State::new(
                        camera_live::Globals::after_normal_initialization(
                            camera_live::OriginalGraphicsPolicy::NormalD3d,
                            false,
                        ),
                        camera_live::Cursor::new(0, 0)?,
                        None,
                        None,
                    ))
                } else {
                    None
                };
            let remapped_selected = refresh::remap_selection(
                previous.selected,
                &previous.scene.inspection_buildings,
                &update.inspection_buildings,
            );
            let remapped_return_camera = previous.return_camera.map(|mut state| {
                state.selected = refresh::remap_selection(
                    state.selected,
                    &previous.scene.inspection_buildings,
                    &update.inspection_buildings,
                );
                state
            });
            let inputs = refresh::Inputs {
                previous_buildings: &previous.scene.inspection_buildings,
                next_scene: crate::business_adjustment::RefreshScene {
                    buildings: &update.inspection_buildings,
                    catalog: update.saved_business_catalog.as_ref(),
                    commodities: update.saved_commodity_rows.as_ref(),
                },
                locator_extents: menu.locator_assets().refresh_extents(),
                business_owner: previous.live_status.as_ref().and_then(|s| s.business_owner),
            };
            let mut next_adjustment = None;
            let mut next_graph = None;
            let mut next_navigation = None;
            let mut next_focus = camera_live::focus::Focus::default();
            let mut next_endpoint = None;
            let mut next_nav_click = false;
            let mut next_tooltip = None;
            let mut next_tooltip_state = None;
            let mut next_icon_dwell = crate::tooltip::IconDwell::default();
            let mut next_city_click = city_click::Input::default();
            let old = refresh::Owners {
                locator: &mut previous.locator,
                adjustment: &mut previous.adjustment,
                graph: &mut previous.ui_graph,
                ui: &mut previous.camera_ui,
                navigation: &mut previous.camera_navigation,
                focus: &mut previous.camera_focus,
                endpoint: &mut previous.camera_endpoint,
                navigation_click_latched: &mut previous.navigation_click_latched,
                tooltip: &mut previous.tooltip,
                tooltip_state: &mut previous.tooltip_state,
                icon_tooltip_dwell: &mut previous.icon_tooltip_dwell,
                city_click: &mut previous.city_click,
            };
            let mut next = refresh::Owners {
                locator: &mut next_locator,
                adjustment: &mut next_adjustment,
                graph: &mut next_graph,
                ui: &mut next_camera_ui,
                navigation: &mut next_navigation,
                focus: &mut next_focus,
                endpoint: &mut next_endpoint,
                navigation_click_latched: &mut next_nav_click,
                tooltip: &mut next_tooltip,
                tooltip_state: &mut next_tooltip_state,
                icon_tooltip_dwell: &mut next_icon_dwell,
                city_click: &mut next_city_click,
            };
            let plan = refresh::prepare(
                &old,
                &mut next,
                inputs,
                menu.adjustment_assets(),
                &mut self.refresh_retry,
            )?;
            (
                remapped_selected,
                remapped_return_camera,
                next_locator,
                next_camera_ui,
                next_navigator,
                plan,
            )
        };
        // All detached preparation succeeded. Apply incremental scene + GPU
        // updates directly into the retained Inspection.
        let previous = self
            .inspection
            .as_mut()
            .expect("validated retained inspection");
        // Smooth Animations: the replacement actor layers continue from the ones
        // on screen, with their clocks told about the new snapshots, before the
        // delta below draws them (otherwise the refresh would show the exact
        // snapshot for one frame and then blend back to the previous poses).
        let now = Instant::now();
        if let Some(next) = loaded.people.as_mut() {
            crate::smooth_motion::carry_motion(
                next,
                previous.people.as_ref(),
                &mut previous.people_motion_clock,
                now,
            );
        }
        if let Some(next) = loaded.transport.as_mut() {
            crate::smooth_motion::carry_motion(
                next,
                previous.transport.as_ref(),
                &mut previous.transport_motion_clock,
                now,
            );
        }
        let profile_prepare =
            std::env::var_os("OPENMT2001_PROFILE_SNAPSHOTS").map(|_| Instant::now());
        let graphics_levels = previous.settings_menu.graphics;
        let star_detail = previous.normal_star_detail();
        let draw_distance = u32::from(graphics_levels.distance);
        let distance_scale = self.assets.scene.draw_distance_scale();
        let updated_draws = apply_retained_scene_delta(
            &self.renderer,
            &mut previous.scene,
            &mut previous.prepared,
            RetainedApplyContext {
                camera: inspection_camera,
                world_size: self.world_size,
                graphics_levels,
                star_detail,
                distance_scale,
                fog_enabled: self.fog_enabled,
                logic_tick: loaded.logic_tick,
                environment_time: loaded.environment_time,
                construction_active: previous.construction_active,
                relight_hour: &mut previous.relight_hour,
                window_texture_revision: &mut previous.window_texture_revision,
                detail_visibility: &mut previous.detail_visibility,
                trees: previous.trees.as_mut(),
                previous_construction: previous.construction.as_ref(),
                next_construction: loaded.construction.as_ref(),
                people: loaded.people.as_ref(),
                vehicles: loaded.vehicles.as_ref(),
                transport: loaded.transport.as_ref(),
                draw_distance,
            },
            update,
        )?;
        if let Some(started) = profile_prepare {
            eprintln!(
                "Snapshot frontend tick{:?} refreshing{refreshing} reuse_city{} full_preparefalse draws{} updated_draws{updated_draws} detached_prepare host elapsed {:?}; includes waits, excludes subsequent updates and GPU execution",
                loaded.logic_tick,
                loaded.reuse_city,
                previous.scene.draws.len(),
                started.elapsed(),
            );
        }
        refresh::commit_in_place(
            &mut refresh::Owners::of(previous),
            next_locator,
            next_camera_ui,
            plan,
            &mut self.refresh_retry,
        );
        let old_selected = previous.selected;
        previous.selected = remapped_selected;
        previous.return_camera = remapped_return_camera;
        let lost_building = old_selected.is_some_and(|hit| hit.building.is_some())
            && previous.selected.is_some_and(|hit| hit.building.is_none());
        if lost_building
            && let Some(hit) = previous.selected
            && !previous.camera_turns.iter().any(|pending| {
                matches!(
                    pending.event,
                    camera_producer::Event::Block { selected, .. } if selected == hit
                )
            })
        {
            previous.focus_category(hit.category, &self.assets.selection);
        }
        previous.people = loaded.people;
        previous.people_pending = None;
        previous.people_tick = loaded.logic_tick;
        previous.vehicles = loaded.vehicles;
        previous.vehicles_pending = None;
        previous.transport = loaded.transport;
        previous.transport_pending = None;
        previous.transport_tick = loaded.logic_tick;
        previous.environment_pending = None;
        let snap_tick = loaded.logic_tick.unwrap_or(0);
        let construction_is_newer = match (&previous.construction, &loaded.construction) {
            (Some(prev), Some(next)) => (prev.tick().wrapping_sub(next.tick()) as i32) > 0,
            _ => false,
        };
        previous.build_submitted_tick = previous
            .build_submitted_tick
            .filter(|&submitted| (snap_tick.wrapping_sub(submitted) as i32) <= 0);
        previous.construction_active =
            loaded.construction_active || previous.build_submitted_tick.is_some();
        if !construction_is_newer {
            previous.construction = loaded.construction;
        }
        previous.environment_tick = snap_tick;
        previous.environment_time = loaded.environment_time;
        previous.last_snapshot = Instant::now();
        previous.snapshot_tick = previous.logic_tick();
        previous.hud_cache.invalidate_city_effects();
        previous.block_information = loaded.block_information;
        let mut next_comparison = loaded.comparison.map(crate::comparison::View::new);
        if let (Some(comparison), Some(old)) = (&mut next_comparison, &previous.comparison) {
            comparison.retain_ui_from(old);
        }
        previous.comparison = next_comparison;
        if let Some(navigator) = next_navigator {
            previous.navigator = navigator;
        }
        previous.navigator_owners = loaded.navigator_owners;
        if let Some(menu) = &self.menu
            && let Some(locator) = &mut previous.locator
            && !locator.has_strategic()
        {
            locator.select_poll_category(previous.selected.and_then(|hit| {
                self.assets
                    .selection
                    .blocks
                    .get(hit.category)
                    .map(|block| block.id)
            }));
            locator.pointer(
                menu.locator_assets(),
                if previous.strategic && previous.adjustment.is_none() {
                    previous.pointer
                } else {
                    None
                },
            );
        }
        previous.sync_property_report_selection(&self.assets.selection.blocks);
        previous.utility_report.refresh_property_offer();
        previous.reframe_pending = true;
        Ok(())
    }
}

pub(in crate::intro) struct RetainedApplyContext<'a> {
    pub(in crate::intro) camera: CameraSample,
    pub(in crate::intro) world_size: [f32; 2],
    pub(in crate::intro) graphics_levels: crate::settings_menu::GraphicsLevels,
    pub(in crate::intro) star_detail: Option<u8>,
    pub(in crate::intro) distance_scale: f32,
    pub(in crate::intro) fog_enabled: bool,
    pub(in crate::intro) logic_tick: Option<u32>,
    pub(in crate::intro) environment_time: Option<(u32, u32)>,
    pub(in crate::intro) construction_active: bool,
    pub(in crate::intro) relight_hour: &'a mut Option<u32>,
    pub(in crate::intro) window_texture_revision: &'a mut Option<u64>,
    pub(in crate::intro) detail_visibility: &'a mut DetailVisibility,
    pub(in crate::intro) trees: Option<&'a mut crate::tree_scene::Layer>,
    pub(in crate::intro) previous_construction: Option<&'a construction_scaffold::Layer>,
    pub(in crate::intro) next_construction: Option<&'a construction_scaffold::Layer>,
    pub(in crate::intro) people: Option<&'a crate::people_scene::Layer>,
    pub(in crate::intro) vehicles: Option<&'a crate::vehicle_scene::Layer>,
    pub(in crate::intro) transport: Option<&'a crate::transport_scene::Layer>,
    pub(in crate::intro) draw_distance: u32,
}

/// Apply a `RetainedCityUpdate` to a retained `(Scene, PreparedScene)` pair in
/// place without calling `Renderer::prepare`. Returns the number of draws
/// uploaded to the GPU.
pub(in crate::intro) fn apply_retained_scene_delta(
    renderer: &Renderer,
    scene: &mut Scene,
    prepared: &mut PreparedScene,
    ctx: RetainedApplyContext<'_>,
    update: RetainedCityUpdate,
) -> Result<usize, String> {
    scene.saved_business_catalog = update.saved_business_catalog;
    scene.saved_commodity_rows = update.saved_commodity_rows;
    scene.inspection_buildings = update.inspection_buildings;
    let world_size_changed = scene.world_size != ctx.world_size;
    scene.world_size = ctx.world_size;
    let mut geometry_changed = Vec::new();
    geometry_changed.extend(scene.apply_water_options(
        ctx.graphics_levels.water_effects,
        ctx.graphics_levels.detail,
    )?);
    geometry_changed
        .extend(scene.apply_halo_options(ctx.graphics_levels.halos, ctx.graphics_levels.detail)?);
    geometry_changed.extend(scene.set_signal_distance(ctx.graphics_levels.distance)?);
    geometry_changed.extend(scene.set_street_furniture_distance(ctx.graphics_levels.distance)?);
    if let Some((revision, pixels)) = update.window_texture
        && *ctx.window_texture_revision != Some(revision)
    {
        renderer.publish_window_texture(pixels.clone())?;
        geometry_changed.extend(scene.set_window_pixels(pixels)?);
        *ctx.window_texture_revision = Some(revision);
    }
    let construction_is_newer = match (ctx.previous_construction, ctx.next_construction) {
        (Some(prev), Some(next)) => (prev.tick().wrapping_sub(next.tick()) as i32) > 0,
        _ => false,
    };
    if !construction_is_newer {
        if let (Some(prev_c), Some(next_c)) = (ctx.previous_construction, ctx.next_construction)
            && prev_c.buildings() != next_c.buildings()
        {
            let patched = scene
                .patch_runtime_poses(prev_c.buildings(), next_c.buildings())?
                .ok_or("retained scene pose patch unexpectedly rejected")?;
            geometry_changed.extend(patched);
        }
        if let Some(draws) = update.scaffold_draws {
            for (index, draw) in update.scaffold_range.clone().zip(draws) {
                scene.vertex_count -= scene.draws[index].vertices.len();
                scene.vertex_count += draw.vertices.len();
                scene.draws[index] = draw;
                geometry_changed.push(index);
            }
        } else if ctx.construction_active
            && let Some(prev_c) = ctx.previous_construction
        {
            geometry_changed.extend(prev_c.clear_draws(scene)?);
        }
    }
    if *ctx.relight_hour != Some(update.hour) {
        geometry_changed.extend(scene.relight_for_hour(update.hour, ctx.camera)?);
        *ctx.relight_hour = Some(update.hour);
    }
    if let Some(tick) = ctx.logic_tick {
        geometry_changed.extend(scene.advance_environment(tick, ctx.camera.eye)?);
    }
    let mut colour_changed = Vec::new();
    if let Some((hour, counter)) = ctx.environment_time {
        let daylight = scene.advance_daylight_split(hour, counter, ctx.camera)?;
        geometry_changed.extend(daylight.geometry);
        colour_changed = daylight.colours;
    }
    let distance_scale_changed = scene.draw_distance_scale() != ctx.distance_scale;
    if distance_scale_changed {
        scene.set_draw_distance_scale(ctx.distance_scale)?;
    }
    if scene.fog_enabled() != ctx.fog_enabled {
        scene.set_fog_enabled(ctx.fog_enabled)?;
    }
    if world_size_changed
        || distance_scale_changed
        || ctx.trees.is_some()
        || ctx.people.is_some()
        || ctx.vehicles.is_some()
        || ctx.transport.is_some()
    {
        geometry_changed.extend(scene.reframe(ctx.camera)?);
    }
    geometry_changed.extend(ctx.detail_visibility.reframe(
        scene,
        ctx.camera,
        ctx.draw_distance as u8,
    )?);
    if let Some(trees) = ctx.trees {
        geometry_changed.extend(trees.reframe(scene, ctx.camera, ctx.graphics_levels.detail)?);
    }
    if let Some(people) = ctx.people {
        geometry_changed.extend(people.reframe(scene, ctx.camera, ctx.draw_distance)?);
    }
    if let Some(vehicles) = ctx.vehicles {
        geometry_changed.extend(vehicles.reframe(scene, ctx.camera, ctx.draw_distance)?);
        geometry_changed.extend(scene.set_signal_lanes(vehicles.signal_lanes())?);
    }
    if let Some(transport) = ctx.transport {
        geometry_changed.extend(transport.reframe(scene, ctx.camera, ctx.draw_distance)?);
    }
    let geometry_changed =
        normal_city_scene_updates(scene, ctx.camera, ctx.star_detail, geometry_changed)?;
    let mut uploaded = 0usize;
    if !colour_changed.is_empty() {
        let recoloured: Vec<_> = colour_changed
            .into_iter()
            .filter(|index| geometry_changed.binary_search(index).is_err())
            .map(|index| (index, scene.draws[index].borrowed()))
            .collect();
        uploaded += recoloured.len();
        if !recoloured.is_empty() {
            renderer.update_colours_batch(prepared, &recoloured)?;
        }
    }
    if !geometry_changed.is_empty() {
        uploaded += geometry_changed.len();
        let updates: Vec<_> = geometry_changed
            .iter()
            .map(|&index| (index, scene.draws[index].borrowed()))
            .collect();
        renderer.update_dynamic_vertices_batch(prepared, &updates)?;
    }
    let cameras: Vec<_> = scene
        .draws
        .iter()
        .map(|draw| draw.view_projection.unwrap_or(scene.camera))
        .collect();
    renderer.update_cameras(prepared, &cameras, scene.fog)?;
    Ok(uploaded)
}

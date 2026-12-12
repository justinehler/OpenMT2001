//! `Intro::service_camera_requests`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Intro {
    /// The simulation worker blocks, mostly without a timeout, until the UI
    /// answers its script camera, sound and auction scene requests. A hidden
    /// window may get no redraw (Wayland withholds them), and a connected
    /// auction keeps every player paused until each city has built its room,
    /// so the event loop answers these on its own turns as well as `draw`.
    pub(crate) fn service_worker_requests(&mut self) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            let _scope = self.assets.inputs.capabilities.enter();
            camera_producer::script::service(view, &self.assets)?;
            view.service_controller(
                &self.assets,
                self.menu.as_ref(),
                self.camera_physical.left_shift(),
            )?;
            camera_live::audio::service_with_music_poll(
                view,
                self.focus.sent() == self.focus.completed(),
            )?;
            answer_auction_scene_requests(view, &self.renderer, &self.assets)?;
        }
        Ok(())
    }
    pub(super) fn service_camera_requests(&mut self) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            camera_producer::script::service(view, &self.assets)?;
            view.service_controller(
                &self.assets,
                self.menu.as_ref(),
                self.camera_physical.left_shift(),
            )?;
            if let Some(receiver) = &view.camera_ready {
                match receiver.try_recv() {
                    Ok(Ok(())) => {
                        view.camera_ready = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    other => {
                        let error = match other {
                            Ok(Err(e)) => e,
                            _ => "Camera attachment boundary closed".into(),
                        };
                        if let Some(producer) = &mut view.camera_producer {
                            producer.invalidate(error.clone());
                        }
                        view.save_dialog.message = Some(error);
                        view.camera_ready = None;
                    }
                }
            }
            match view.options_ack.poll() {
                Ok(Some(_)) => view.game_options.set_save_disabled(
                    !view.options_ack.ready()
                        || view
                            .camera_producer
                            .as_ref()
                            .is_some_and(|p| p.error().is_some())
                        || view.live_status.as_ref().is_none_or(|s| {
                            s.tutorial_session || s.network_enabled || s.failure.is_some()
                        }),
                ),
                Ok(None) => {}
                Err(error) => {
                    view.game_options.set_save_disabled(true);
                    eprintln!("[Options] {error}");
                }
            }
            camera_live::ui_cursor_pass(view, &self.assets, self.menu.as_ref())?;
            if let Some(mut endpoint) = view.camera_endpoint.take() {
                let result = (|| {
                    let joins = camera_live::UiJoins {
                        primary_clear: None,
                        navigation: None,
                        tutorial: None,
                    };
                    let mut context = camera_live::UiContext::new(
                        view,
                        &mut self.camera_physical,
                        &mut self.assets,
                        &joins,
                        camera_live::SoundBoundary::RequireOriginalListener,
                    )?;
                    // A direct ack wakes the worker, which produces the next
                    // ordered request. Do not force a full software-rendered
                    // frame between every such request. Bound transport work
                    // to8ms, waiting at most1ms between completed operations.
                    // These times never enter numeric sampling or Host timers.
                    let started = Instant::now();
                    let budget = std::time::Duration::from_millis(8);
                    let mut completed = 0usize;
                    loop {
                        let remaining = budget.saturating_sub(started.elapsed());
                        if completed > 0 && remaining.is_zero() {
                            break;
                        }
                        let service = if completed == 0 {
                            endpoint.service(&mut context)?
                        } else {
                            endpoint.wait_service(
                                &mut context,
                                remaining.min(std::time::Duration::from_millis(1)),
                            )?
                        };
                        if service == crate::live_host::camera_bridge::Service::Idle {
                            break;
                        }
                        completed += 1;
                    }
                    if openmt2001::bridge_cost::enabled() {
                        openmt2001::bridge_cost::pump_pass(started.elapsed(), completed);
                    }
                    if completed > 1
                        && std::env::var_os("OPENMT2001_CAMERA_OWNER_NATIVE_REVIEW").is_some()
                    {
                        static REPORTED: std::sync::atomic::AtomicBool =
                            std::sync::atomic::AtomicBool::new(false);
                        if !REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                            eprintln!(
                                "[camera] serviced{completed} ordered requests within one bounded UI pass"
                            );
                        }
                    }
                    Ok::<_, String>(())
                })();
                view.camera_endpoint = Some(endpoint);
                result?;
            }
            Self::poll_camera_save(view);
            answer_auction_scene_requests(view, &self.renderer, &self.assets)?;
            view.auction.service_actors(&self.renderer)?;
            for cue in view.auction.take_cues() {
                view.gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::AuctionActor(cue))?;
            }
        }
        Ok(())
    }
}

fn answer_auction_scene_requests(
    view: &mut Inspection,
    renderer: &openmt2001::render::Renderer,
    assets: &Assets,
) -> Result<(), String> {
    while let Some(request) = view
        .auction_requests
        .as_ref()
        .and_then(|r| r.try_recv().ok())
    {
        let result = (|| {
            view.auction.service_actors(renderer)?;
            for cue in view.auction.take_cues() {
                view.gameplay_sound_player
                    .apply(crate::gameplay_sound::Operation::AuctionActor(cue))?;
            }
            let inputs = &assets.inputs;
            present_auction_operation(view, request.operation, |auction, operation, mode| {
                auction.present(
                    operation,
                    renderer,
                    (&inputs.executable, &inputs.directory, &inputs.archive),
                    mode,
                )
            })
        })();
        view.keys = [false; 4];
        view.taps = [false; 4];
        view.drag = [0; 2];
        let _ = request
            .reply
            .stall_send(result, openmt2001::stall_site!("channel send"));
    }
    Ok(())
}

fn present_auction_operation(
    view: &mut Inspection,
    operation: crate::auction_bridge::Operation,
    present: impl FnOnce(
        &mut crate::auction_bridge::View,
        crate::auction_bridge::Operation,
        u32,
    ) -> Result<u32, String>,
) -> Result<u32, String> {
    use crate::auction_bridge::Operation;
    let prepare = matches!(&operation, Operation::Prepare { .. });
    let activate = matches!(&operation, Operation::Activate);
    let restore = matches!(&operation, Operation::Restore);
    let mut result = present(
        &mut view.auction,
        operation,
        if view.strategic { 3 } else { 0 },
    )?;
    if prepare || restore {
        // 0x465490 (room open) and 0x464cca (room close) both switch away from
        // the secondary group (mode 1 on open; restored city mode on close).
        // Options also holds the simulation on the worker (0x49e860), and the
        // worker takes that hold when it reads the click's request, after the
        // frame that prepares or restores this room. Hiding the menu here
        // without a matching close left a paused game with no menu to resume
        // it (#1502, #1520). The close queues behind the open, so the hold
        // ends either way.
        let secondary_open =
            view.game_options.open || view.settings_menu.page.is_some() || view.save_dialog.visible;
        if secondary_open && let Err(error) = view.close_options() {
            eprintln!("[Options] {error}");
        }
        view.game_options.close();
        view.settings_menu.cancel_input();
        view.settings_menu.page = None;
        view.settings_menu.prepared = None;
        view.save_dialog.close();
        view.options_ack.cancel();
    }
    if let Some(producer) = &mut view.camera_producer {
        if activate {
            result = producer.activate_auction(&mut view.camera)?;
        } else if restore {
            producer.restore_auction(&mut view.camera)?;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod auction_menu_handoff_tests {
    use super::*;

    /// #1502: the Options click reaches the worker as a queued request, and
    /// the worker takes its hold after the frame that prepares the room. The
    /// room hides the menu on the UI side; the hold must end with it.
    #[test]
    fn options_clicked_as_the_room_opens_leaves_no_hold_behind() {
        for network in [false, true] {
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
            let (requests, queued) = mpsc::channel();
            view._fresh_session = Some(requests);
            // The real click: press and release on the Options button.
            view.time_mouse(Some(crate::time_panel::Button::Options), true);
            view.time_mouse(Some(crate::time_panel::Button::Options), false);
            assert!(view.game_options.open);
            // The room's Prepare reaches the UI before the worker has read it.
            let (_, events) = mpsc::channel();
            present_auction_operation(
                &mut view,
                crate::auction_bridge::Operation::Prepare {
                    characters: vec![0],
                    actor_events: events,
                },
                |_, _, mode| Ok(mode),
            )
            .unwrap();
            assert!(!view.options_visible());
            // The worker now reads what the UI queued, in order.
            let mut host = crate::live_host::Host::new([0.; 3]);
            host.policy.scheduler.network_enabled = network;
            host.set_running(true);
            let mut pause = openmt2001::pause::State::default();
            let mut timers = openmt2001::timers::startup_tasks([0; 20]);
            let mut seen = 0;
            while let Ok(request) = queued.try_recv() {
                if let FreshRequest::Options { open, reply } = request {
                    seen += 1;
                    let _ = reply.send(host.options(&mut pause, &mut timers, open));
                }
            }
            assert!(seen >= 2, "network={network}: open then close, got {seen}");
            assert!(
                !pause.has_reason(),
                "network={network}: the game is paused with no menu"
            );
            assert!(host.running, "network={network}");
        }
    }

    /// #1520: the same race at room close. Clicking Options in the frame the
    /// room restores the city UI queues an open request that the worker reads
    /// after Restore. Closing the menu on Restore must queue the matching close
    /// so no pause hold or hidden menu is left behind.
    #[test]
    fn options_clicked_as_the_room_closes_leaves_no_hold_behind() {
        for network in [false, true] {
            for secondary in 0..3 {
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
                let (requests, queued) = mpsc::channel();
                view._fresh_session = Some(requests);
                let (_, events) = mpsc::channel();
                for operation in [
                    crate::auction_bridge::Operation::Prepare {
                        characters: vec![0],
                        actor_events: events,
                    },
                    crate::auction_bridge::Operation::Activate,
                ] {
                    present_auction_operation(&mut view, operation, |_, _, mode| Ok(mode)).unwrap();
                }
                // The real click: press and release on the Options button while
                // the room is active, optionally drilling into Settings or Save.
                view.time_mouse(Some(crate::time_panel::Button::Options), true);
                view.time_mouse(Some(crate::time_panel::Button::Options), false);
                if secondary == 1 {
                    view.settings_menu.open_in_game();
                }
                if secondary == 2 {
                    view.save_dialog.visible = true;
                }
                assert!(view.game_options.open);
                // The room's Restore reaches the UI before the worker reads it.
                present_auction_operation(
                    &mut view,
                    crate::auction_bridge::Operation::Restore,
                    |_, _, mode| Ok(mode),
                )
                .unwrap();
                assert!(
                    !view.options_visible() && !view.settings_visible() && !view.save_visible(),
                    "network={network} secondary={secondary}: secondary panel stayed open"
                );
                assert!(!view.options_ack.ready());
                // The worker now reads what the UI queued, in order.
                let mut host = crate::live_host::Host::new([0.; 3]);
                host.policy.scheduler.network_enabled = network;
                host.set_running(true);
                let mut pause = openmt2001::pause::State::default();
                let mut timers = openmt2001::timers::startup_tasks([0; 20]);
                let mut seen = 0;
                while let Ok(request) = queued.try_recv() {
                    if let FreshRequest::Options { open, reply } = request {
                        seen += 1;
                        let _ = reply.send(host.options(&mut pause, &mut timers, open));
                    }
                }
                assert!(
                    seen >= 2,
                    "network={network} secondary={secondary}: open then close, got {seen}"
                );
                assert!(
                    !pause.has_reason(),
                    "network={network} secondary={secondary}: the game is paused with no menu"
                );
                assert!(host.running, "network={network} secondary={secondary}");
            }
        }
    }
    #[test]
    fn prepare_hides_each_secondary_page_and_returns_its_city_mode() {
        for strategic in [false, true] {
            for secondary in 0..3 {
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
                view.strategic = strategic;
                view.game_options.open(true);
                if secondary == 1 {
                    view.settings_menu.open_in_game();
                }
                if secondary == 2 {
                    view.save_dialog.visible = true;
                }
                let (_, events) = mpsc::channel();
                let result = present_auction_operation(
                    &mut view,
                    crate::auction_bridge::Operation::Prepare {
                        characters: vec![0],
                        actor_events: events,
                    },
                    |_, operation, mode| {
                        assert!(matches!(
                            operation,
                            crate::auction_bridge::Operation::Prepare { .. }
                        ));
                        Ok(mode)
                    },
                )
                .unwrap();
                assert_eq!(result, if strategic { 3 } else { 0 });
                assert_eq!(view.strategic, strategic);
                assert!(
                    !view.options_visible() && !view.settings_visible() && !view.save_visible()
                );
                assert!(!view.options_ack.ready());
            }
        }
    }

    /// The window's own pass: an auction room opens while the player is in
    /// Strategic View, then every ordinary UI pass publishes the camera.
    #[test]
    fn auction_room_over_strategic_view_keeps_the_camera_publishable() {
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
        let initial = camera_producer::Initial::prepare(
            None,
            Some(0),
            camera_producer::Controls::read(&view),
        )
        .unwrap();
        let (publisher, reader) = crate::save_menu::camera_source::routing_test_fixture();
        let mut parked = Some(camera_producer::new_process_owner().unwrap());
        let mut producer =
            camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap();
        let entered = producer
            .navigate(
                initial.active,
                None,
                crate::navigation::strategic_camera(0.),
            )
            .unwrap();
        entered.active.put(&mut view);
        view.strategic = entered.strategic;
        view.camera_producer = Some(producer);
        view.commit_camera();
        assert!(view.strategic && view.camera_producer.as_ref().unwrap().error().is_none());
        let strategic_cut = reader.read_serial(0).unwrap();

        let (_, events) = mpsc::channel();
        for operation in [
            crate::auction_bridge::Operation::Prepare {
                characters: vec![0],
                actor_events: events,
            },
            crate::auction_bridge::Operation::Activate,
        ] {
            present_auction_operation(&mut view, operation, |_, _, mode| Ok(mode)).unwrap();
        }
        assert_eq!(view.camera_producer.as_ref().unwrap().kind(), 16);
        // The Finance icon, a bid click or any key: the live input path.
        view.commit_camera();
        view.commit_camera();
        let producer = view.camera_producer.as_ref().unwrap();
        assert!(producer.error().is_none(), "{:?}", producer.error());
        assert_eq!(reader.read_serial(0).unwrap().interface_mode(), 3);

        present_auction_operation(
            &mut view,
            crate::auction_bridge::Operation::Restore,
            |_, _, mode| Ok(mode),
        )
        .unwrap();
        view.commit_camera();
        assert!(view.strategic);
        let producer = view.camera_producer.take().unwrap();
        assert_eq!(producer.kind(), 4);
        assert_eq!(
            reader.read_serial(0).unwrap().capture(),
            strategic_cut.capture()
        );
        producer.retire().1.unwrap();
    }

    /// Intro::inspection_update ends every frame with `commit_camera` (intro.rs),
    /// whatever the player does. Opening the room over Strategic View and then
    /// leaving the machine alone must keep committing, frame after frame, until
    /// the room closes.
    #[test]
    fn auction_room_over_strategic_view_survives_every_frame_without_input() {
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
        let initial = camera_producer::Initial::prepare(
            None,
            Some(0),
            camera_producer::Controls::read(&view),
        )
        .unwrap();
        let (publisher, reader) = crate::save_menu::camera_source::routing_test_fixture();
        let mut parked = Some(camera_producer::new_process_owner().unwrap());
        let mut producer =
            camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap();
        let entered = producer
            .navigate(
                initial.active,
                None,
                crate::navigation::strategic_camera(0.),
            )
            .unwrap();
        entered.active.put(&mut view);
        view.strategic = entered.strategic;
        view.camera_producer = Some(producer);
        view.commit_camera();

        let (_, events) = mpsc::channel();
        for operation in [
            crate::auction_bridge::Operation::Prepare {
                characters: vec![0],
                actor_events: events,
            },
            crate::auction_bridge::Operation::Activate,
        ] {
            present_auction_operation(&mut view, operation, |_, _, mode| Ok(mode)).unwrap();
        }
        // No key, no click: only the per-frame commit.
        for frame in 0..200 {
            view.commit_camera();
            let producer = view.camera_producer.as_ref().unwrap();
            assert!(
                producer.error().is_none(),
                "frame {frame}: {:?}",
                producer.error()
            );
        }
        assert_eq!(reader.read_serial(0).unwrap().interface_mode(), 3);
        present_auction_operation(
            &mut view,
            crate::auction_bridge::Operation::Restore,
            |_, _, mode| Ok(mode),
        )
        .unwrap();
        for _ in 0..10 {
            view.commit_camera();
        }
        assert!(view.camera_producer.as_ref().unwrap().error().is_none());
        view.camera_producer.take().unwrap().retire().1.unwrap();
    }
}

//! `Intro::poll_world_sessions`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

/// Resident, road and transport layers replaced by a worker reply. Their draws
/// are rebuilt once per frame, after every other update that rebuilds them
/// (the logic-tick refresh clears these): the frame draws only the final state.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::intro) struct ActorReframes {
    pub(in crate::intro) people: bool,
    pub(in crate::intro) vehicles: bool,
    pub(in crate::intro) transport: bool,
}

impl ActorReframes {
    pub(in crate::intro) const ALL: Self = Self {
        people: true,
        vehicles: true,
        transport: true,
    };

    /// Rebuild only the actor layers whose flags are set, returning every
    /// touched scene draw index.
    pub(in crate::intro) fn apply(
        self,
        scene: &mut openmt2001::render_scene::Scene,
        camera: CameraSample,
        distance: u32,
        people: Option<&crate::people_scene::Layer>,
        vehicles: Option<&crate::vehicle_scene::Layer>,
        transport: Option<&crate::transport_scene::Layer>,
    ) -> Result<Vec<usize>, String> {
        let mut changed = Vec::new();
        if self.people
            && let Some(people) = people
        {
            changed.extend(people.reframe(scene, camera, distance)?);
        }
        if self.vehicles
            && let Some(vehicles) = vehicles
        {
            changed.extend(vehicles.reframe(scene, camera, distance)?);
        }
        if self.transport
            && let Some(transport) = transport
        {
            changed.extend(transport.reframe(scene, camera, distance)?);
        }
        Ok(changed)
    }
}

impl Intro {
    /// Rebuild and upload the actor draws of layers that arrived this frame
    /// and have not been rebuilt since (see `ActorReframes`).
    pub(super) fn flush_actor_reframes(&mut self) -> Result<(), String> {
        let pending = std::mem::take(&mut self.actor_reframes);
        let Some(view) = &mut self.inspection else {
            return Ok(());
        };
        let distance = u32::from(view.settings_menu.graphics.distance);
        let changed = pending.apply(
            &mut view.scene,
            view.camera,
            distance,
            view.people.as_ref(),
            view.vehicles.as_ref(),
            view.transport.as_ref(),
        )?;
        for i in changed {
            self.renderer.update_dynamic_surface(
                &mut view.prepared,
                i,
                &view.scene.draws[i].borrowed(),
                view.scene.camera,
                view.scene.fog,
            )?;
        }
        Ok(())
    }

    pub(super) fn poll_world_sessions(&mut self) -> Result<(), String> {
        let now = Instant::now();
        let smooth = self.smooth_animations;
        if let Some(view) = &mut self.inspection {
            view.motion_clock.set_enabled(smooth);
            view.pulse_clock.set_enabled(smooth);
            view.poll_citizen()?;
            view.marker_updates.frame(
                view.strategic && self.loading.is_none(),
                view.locator.as_mut(),
                view._fresh_session.as_ref(),
            )?;
            if let Some(receiver) = &view.people_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        view.people_pending = None;
                        let mut people = result?;
                        if let Some(previous) = &view.people {
                            people.replace_attachment(previous)?;
                            if view.motion_clock.enabled() {
                                people.retain_motion(previous);
                                view.motion_clock.observe(people.tick(), now);
                            }
                            view.people = Some(people);
                            self.actor_reframes.people = true;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        view.people_pending = None;
                        return Err("Resident simulation session disconnected".into());
                    }
                }
            }
            // Resident poses and animation frames advance on 25 Hz logic ticks.
            // Query once per observed tick (matching original cadence) instead
            // of throttling to 10 Hz or polling redundantly between ticks.
            let current_tick = view.logic_tick();
            if self.loading.is_none()
                && view.people_pending.is_none()
                && view.people_tick != Some(current_tick)
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|s| s.running && !s.script_paused && s.failure.is_none())
                && let Some(sender) = &view._fresh_session
            {
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::Residents { reply },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.people_pending = Some(answer);
                view.people_tick = Some(current_tick);
            }
            if let Some(receiver) = &view.vehicles_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        view.vehicles_pending = None;
                        let mut vehicles = result?;
                        if let Some(previous) = &view.vehicles {
                            vehicles.replace_attachment(previous)?;
                            view.vehicles = Some(vehicles);
                            self.actor_reframes.vehicles = true;
                        }
                        if let Some(vehicles) = &view.vehicles {
                            for i in view.scene.set_signal_lanes(vehicles.signal_lanes())? {
                                self.renderer.update_dynamic_vertices(
                                    &mut view.prepared,
                                    i,
                                    &view.scene.draws[i].borrowed(),
                                )?;
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        view.vehicles_pending = None;
                        return Err("Road simulation session disconnected".into());
                    }
                }
            }
            // Road poses are interpolated per rendered frame (44d340 from
            // 4b3870), so ask again as soon as the previous reply arrived.
            if self.loading.is_none()
                && view.vehicles_pending.is_none()
                && view
                    .live_status
                    .as_ref()
                    .is_some_and(|s| s.running && !s.script_paused && s.failure.is_none())
                && let Some(sender) = &view._fresh_session
            {
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::Vehicles { reply },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.vehicles_pending = Some(answer);
            }
            if let Some(receiver) = &view.transport_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        view.transport_pending = None;
                        let mut transport = result?;
                        if let Some(previous) = &view.transport {
                            transport.replace_attachment(previous)?;
                            if view.motion_clock.enabled() {
                                transport.retain_motion(previous);
                                view.motion_clock.observe(transport.tick(), now);
                            }
                            view.transport = Some(transport);
                            self.actor_reframes.transport = true;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        view.transport_pending = None;
                        return Err("Transport simulation session disconnected".into());
                    }
                }
            }
            // The original draws aircraft, trains and boats in every city
            // render pass (44f0b0). Their poses only change on 25 Hz logic
            // ticks and are not interpolated, so query once per observed tick
            // instead of rebuilding every 60/120 Hz frame.
            if self.loading.is_none()
                && view.transport_pending.is_none()
                && view.transport_tick != Some(current_tick)
                && view.live_status.as_ref().is_some_and(|status| {
                    status.running && !status.script_paused && status.failure.is_none()
                })
                && let Some(sender) = &view._fresh_session
            {
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::Transport { reply },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.transport_pending = Some(answer);
                view.transport_tick = Some(current_tick);
            }
            // Smooth Animations (visual only): the pulse clock follows the logic
            // tick, the motion clock follows arriving actor snapshots, and the
            // layers blend their previous and current poses by its fraction.
            let running = view
                .live_status
                .as_ref()
                .is_some_and(|s| s.running && !s.script_paused && s.failure.is_none());
            view.pulse_clock.track(current_tick, running, now);
            match view.motion_clock.frame(running, now) {
                Some(frame) => {
                    if let Some(people) = &mut view.people
                        && people.set_blend(frame.alpha)
                    {
                        self.actor_reframes.people = true;
                    }
                    if let Some(transport) = &mut view.transport
                        && transport.set_blend(frame.alpha)
                    {
                        self.actor_reframes.transport = true;
                    }
                }
                None => {
                    // Turned off: show the exact snapshots again.
                    if let Some(people) = &mut view.people
                        && people.clear_motion()
                    {
                        self.actor_reframes.people = true;
                    }
                    if let Some(transport) = &mut view.transport
                        && transport.clear_motion()
                    {
                        self.actor_reframes.transport = true;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Query current descriptors once per rendered strategic frame, independently
/// of C's report timer, the selected page, or the 3D resident mesh refresh.
#[derive(Default)]
pub(in crate::intro) struct MarkerUpdates {
    pending: Option<mpsc::Receiver<Result<Vec<openmt2001::people_markers::Marker>, String>>>,
}
impl MarkerUpdates {
    fn frame(
        &mut self,
        admitted: bool,
        locator: Option<&mut crate::locator::Locator>,
        sender: Option<&mpsc::Sender<FreshRequest>>,
    ) -> Result<(), String> {
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(markers) => {
                    self.pending = None;
                    if let Some(locator) = locator {
                        locator.apply_people_markers(markers?);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    return Err("Resident marker session disconnected".into());
                }
            }
        }
        if admitted
            && self.pending.is_none()
            && let Some(sender) = sender
        {
            let (reply, answer) = mpsc::channel();
            sender
                .send(FreshRequest::ResidentMarkers { reply })
                .map_err(|e| e.to_string())?;
            self.pending = Some(answer);
        }
        Ok(())
    }
}

#[cfg(test)]
mod marker_update_tests {
    use super::*;

    #[test]
    fn strategic_frames_update_markers_on_every_page_without_scene_replacement() {
        let mut updates = MarkerUpdates::default();
        let (sender, requests) = mpsc::channel();
        let mut locator = crate::locator::refresh_ui_tests::fresh();

        // A closed report and the non-People pages still paint residents.
        for frame in 0..4 {
            updates
                .frame(true, Some(&mut locator), Some(&sender))
                .unwrap();
            let FreshRequest::ResidentMarkers { reply } = requests.try_recv().unwrap() else {
                panic!("expected marker query");
            };
            updates
                .frame(true, Some(&mut locator), Some(&sender))
                .unwrap();
            assert!(
                requests.try_recv().is_err(),
                "only one query may be in flight"
            );
            let marker = openmt2001::people_markers::Marker {
                position: [frame as f32, 2., 7.],
                visible: frame != 2,
                colors: [0xffabcdef; 4],
            };
            reply.send(Ok(vec![marker.clone()])).unwrap();
            locator.dirty = false;
            updates
                .frame(false, Some(&mut locator), Some(&sender))
                .unwrap();
            assert_eq!(locator.resident_markers(), vec![marker]);
            assert!(locator.dirty);
        }
        updates
            .frame(false, Some(&mut locator), Some(&sender))
            .unwrap();
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn actor_coalesce_matches_immediate_rebuilds_across_multiple_ticks() {
        #[derive(Clone, Debug, PartialEq)]
        struct FrameState {
            people_draw: (u32, u32),
            vehicles_draw: (u32, u32),
            transport_draw: (u32, u32),
        }
        let rebuild = |state: &mut FrameState,
                       marks: ActorReframes,
                       layers: (u32, u32, u32),
                       tick: u32,
                       count: &mut usize| {
            if marks.people {
                state.people_draw = (layers.0, tick);
                *count += 1;
            }
            if marks.vehicles {
                state.vehicles_draw = (layers.1, tick);
                *count += 1;
            }
            if marks.transport {
                state.transport_draw = (layers.2, tick);
                *count += 1;
            }
        };

        let mut immediate = FrameState {
            people_draw: (0, 0),
            vehicles_draw: (0, 0),
            transport_draw: (0, 0),
        };
        let mut coalesced = immediate.clone();
        let mut immediate_rebuilds = 0;
        let mut coalesced_rebuilds = 0;
        let mut tick_seen = 0u32;
        let mut layers = (0u32, 0u32, 0u32);

        // (arrivals, new_logic_tick): covers arrival+tick in one frame,
        // arrival without a logic tick, multi-tick jump between draws, and
        // partial arrivals after a logic-tick clear.
        let schedule = [
            ((Some(1), Some(1), Some(1)), Some(1)),
            ((None, Some(2), None), None),
            ((Some(4), Some(4), Some(4)), Some(4)),
            ((Some(5), None, Some(5)), None),
            ((None, None, None), Some(7)),
            ((Some(8), Some(8), None), Some(10)),
        ];
        let mut pending = ActorReframes::default();
        for (arrivals, logic_tick) in schedule {
            let mut arrived = ActorReframes::default();
            if let Some(v) = arrivals.0 {
                layers.0 = v;
                arrived.people = true;
            }
            if let Some(v) = arrivals.1 {
                layers.1 = v;
                arrived.vehicles = true;
            }
            if let Some(v) = arrivals.2 {
                layers.2 = v;
                arrived.transport = true;
            }
            // Immediate path: rebuilds on arrival, then again on logic tick.
            rebuild(
                &mut immediate,
                arrived,
                layers,
                tick_seen,
                &mut immediate_rebuilds,
            );
            // Coalesced path: marks arrivals, defers until logic tick or flush.
            pending.people |= arrived.people;
            pending.vehicles |= arrived.vehicles;
            pending.transport |= arrived.transport;

            if let Some(next_tick) = logic_tick
                && next_tick != tick_seen
            {
                tick_seen = next_tick;
                rebuild(
                    &mut immediate,
                    ActorReframes::ALL,
                    layers,
                    tick_seen,
                    &mut immediate_rebuilds,
                );
                rebuild(
                    &mut coalesced,
                    ActorReframes::ALL,
                    layers,
                    tick_seen,
                    &mut coalesced_rebuilds,
                );
                pending = ActorReframes::default();
            }
            let flush = std::mem::take(&mut pending);
            rebuild(
                &mut coalesced,
                flush,
                layers,
                tick_seen,
                &mut coalesced_rebuilds,
            );

            assert_eq!(coalesced, immediate);
            assert_eq!(pending, ActorReframes::default());
        }
        assert!(
            coalesced_rebuilds < immediate_rebuilds,
            "expected fewer rebuilds ({coalesced_rebuilds} vs {immediate_rebuilds})"
        );
    }
}

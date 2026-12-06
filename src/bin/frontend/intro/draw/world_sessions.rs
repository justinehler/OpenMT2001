//! `Intro::poll_world_sessions`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Intro {
    pub(super) fn poll_world_sessions(&mut self) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            let _t = openmt2001::frame_trace::scope("world/citizen_markers");
            view.poll_citizen()?;
            view.marker_updates.frame(
                view.strategic && self.loading.is_none(),
                view.locator.as_mut(),
                view._fresh_session.as_ref(),
            )?;
            drop(_t);
            let draw_distance = u32::from(view.settings_menu.graphics.distance);
            if let Some(receiver) = &view.people_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        let _t = openmt2001::frame_trace::scope("world/people_reply");
                        view.people_pending = None;
                        let mut people = result?;
                        if let Some(previous) = &view.people {
                            people.replace_attachment(previous)?;
                            for i in people.reframe(&mut view.scene, view.camera, draw_distance)? {
                                self.renderer.update_dynamic_surface(
                                    &mut view.prepared,
                                    i,
                                    &view.scene.draws[i].borrowed(),
                                    view.scene.camera,
                                    view.scene.fog,
                                )?;
                            }
                            view.people = Some(people);
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        view.people_pending = None;
                        return Err("Resident simulation session disconnected".into());
                    }
                }
            }
            if self.loading.is_none()
                && view.people_pending.is_none()
                && view.last_people_query.elapsed().as_millis() >= 100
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
                view.last_people_query = Instant::now();
            }
            if let Some(receiver) = &view.vehicles_pending {
                match receiver.try_recv() {
                    Ok(result) => {
                        let _t = openmt2001::frame_trace::scope("world/vehicles_reply");
                        view.vehicles_pending = None;
                        let mut vehicles = result?;
                        if let Some(previous) = &view.vehicles {
                            vehicles.replace_attachment(previous)?;
                            for i in
                                vehicles.reframe(&mut view.scene, view.camera, draw_distance)?
                            {
                                self.renderer.update_dynamic_surface(
                                    &mut view.prepared,
                                    i,
                                    &view.scene.draws[i].borrowed(),
                                    view.scene.camera,
                                    view.scene.fog,
                                )?;
                            }
                            view.vehicles = Some(vehicles);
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
                        let _t = openmt2001::frame_trace::scope("world/transport_reply");
                        view.transport_pending = None;
                        let mut transport = result?;
                        if let Some(previous) = &view.transport {
                            transport.replace_attachment(previous)?;
                            for i in
                                transport.reframe(&mut view.scene, view.camera, draw_distance)?
                            {
                                self.renderer.update_dynamic_surface(
                                    &mut view.prepared,
                                    i,
                                    &view.scene.draws[i].borrowed(),
                                    view.scene.camera,
                                    view.scene.fog,
                                )?;
                            }
                            view.transport = Some(transport);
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
            // render pass (44f0b0). Their poses only change on logic ticks and
            // are not interpolated, so asking each frame shows a new tick as
            // soon as it happens; asking never advances transport state.
            if self.loading.is_none()
                && view.transport_pending.is_none()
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
}

//! Project physical navigator input; service the host's existing pointer passes.
use super::*;
use openmt2001::stall::SenderExt;

pub(super) fn button(armed: &mut bool, down: bool, over: bool) -> bool {
    if down {
        if over {
            *armed = true;
        }
        over
    } else {
        std::mem::take(armed) || over
    }
}
impl Intro {
    fn publish_navigator_pointer(&mut self) -> Result<(), String> {
        // A retained render snapshot does not end the original pointer hold.
        let active = !self.focus_pending()
            && (self.loading.is_none() || self.refreshing_fresh)
            && !self.engine_page.visible();
        let Some(view) = &mut self.inspection else {
            return Ok(());
        };
        if !active || !view.over_navigator() {
            view.navigator_pressed = false; //43c8e0 leave message3
        }
        let category = view
            .pointer
            .and_then(|point| {
                self.assets
                    .navigator
                    .pick_inspection(&self.assets.selection.blocks, point)
            })
            .map(|(category, _)| self.assets.selection.blocks[category].id as u32);
        if let Some(input) = &view.navigator_input {
            input.publish(crate::live_host::navigator_input::Pointer {
                armed: view.navigator_pressed
                    && !view.toolbar_right_held
                    && view.ui_graph.is_none(),
                category,
                modal_secondary: view.options_visible()
                    || view.settings_visible()
                    || view.save_visible()
                    || view.auction.scene.is_some()
                    || view.result.is_some()
                    || view.result_pending.is_some(),
            })?;
        }
        Ok(())
    }
    pub(super) fn navigator_pointer_pass(&mut self) -> Result<(), String> {
        self.publish_navigator_pointer()?;
        self.service_camera_turns();
        Ok(())
    }
}
impl Inspection {
    pub(super) fn cancel_navigator_input(&mut self) -> Result<(), String> {
        self.navigator_pressed = false;
        if let Some(input) = &self.navigator_input {
            input.clear()?;
        }
        Ok(())
    }

    pub(super) fn service_navigator_input(
        &mut self,
        selection: &crate::selection::Assets,
    ) -> Result<(), String> {
        while self.service_one_navigator_input(selection)? {}
        Ok(())
    }
    fn service_one_navigator_input(
        &mut self,
        selection: &crate::selection::Assets,
    ) -> Result<bool, String> {
        let request = match self.navigator_input.as_ref().map(|input| input.try_recv()) {
            Some(Ok(request)) => request,
            None | Some(Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected)) => {
                return Ok(false);
            }
        };
        self.prompts = request.prompts;
        if let Some(status) = &mut self.live_status {
            status.tutorial_interaction = request.interaction;
        }
        let result = self.apply_navigator_input(
            request.category,
            request.controls,
            request.enabled,
            selection,
        );
        let _ = request.reply.stall_send(
            result.clone(),
            openmt2001::stall_site!("navigator UI reply"),
        );
        result.map(|()| true)
    }
    fn apply_navigator_input(
        &mut self,
        category_id: u32,
        controls: crate::live_host::TutorialControls,
        enabled: Vec<u32>,
        selection: &crate::selection::Assets,
    ) -> Result<(), String> {
        // Event103 has returned. Publish its new gates BEFORE another pass.
        if let Some(status) = &mut self.live_status {
            status.tutorial_controls = controls;
            status.tutorial_enabled_controls = enabled;
        }
        let category = selection
            .blocks
            .iter()
            .position(|b| b.id as u32 == category_id)
            .ok_or("Navigator category no longer presented")?;
        let mut state = camera_producer::View::read(self);
        self.camera_producer
            .as_mut()
            .ok_or("Navigator camera owner retired")?
            .event(
                &mut state,
                camera_producer::Event::Block {
                    category: category_id,
                    selected: crate::selection::Hit {
                        category,
                        building: None,
                    },
                    origin: camera_producer::BlockOrigin::Navigator,
                },
                camera_producer::Resolved::Local,
                selection,
            )?;
        state.put(self);
        // 43d1b4 clears the building pick; 41f290 selects main-panel mode1.
        self.operations = Default::default();
        // 43d130 changes the selected family through 41f290, preserving the
        // independent expanded/collapsed state of the information panel.
        self.hovered = None;
        self.title_state = None;
        self.reframe_pending = true;
        self.keys = [false; 4];
        self.taps = [false; 4];
        self.drag = [0; 2];
        if let Some(status) = &mut self.live_status {
            status.player_panels[0] = true;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigator_release_and_leave_do_not_activate() {
        let mut armed = false;
        assert!(button(&mut armed, true, true));
        assert!(armed);
        assert!(button(&mut armed, false, false));
        assert!(!armed);
        assert!(!button(&mut armed, true, false));
        assert!(!armed);
    }

    #[test]
    fn navigator_live_handoff_preserves_information_expansion_and_resets_building() {
        for expanded in [true, false] {
            for strategic in [true, false] {
                let selection = crate::selection::Assets::descriptor_test_assets(
                    vec![openmt2001::board::Block {
                        id: 7,
                        name: "Alpha Street".into(),
                        text_id: 17,
                        kind: 0,
                        center: [25., 35.],
                        size: [40.; 2],
                        pavement_color: 0,
                        flags: 0,
                        street_sides: 0,
                    }],
                    [0; 116],
                );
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
                let (publisher, _reader) = crate::save_menu::camera_source::routing_test_fixture();
                let mut parked = Some(camera_producer::new_process_owner().unwrap());
                view.camera_producer = Some(
                    camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap(),
                );
                view.details_visible = expanded;
                view.strategic = strategic;
                view.selected = Some(crate::selection::Hit {
                    category: 0,
                    building: Some(3),
                });
                view.operations.building = Some(3);
                let mut status = crate::live_host::Status::routing_test_fixture();
                status.tutorial_session = true;
                status.player_panels[0] = false;
                view.live_status = Some(status);
                let (worker, ui) = crate::live_host::navigator_input::channel();
                ui.publish(crate::live_host::navigator_input::Pointer {
                    armed: true,
                    category: Some(7),
                    modal_secondary: false,
                })
                .unwrap();
                view.navigator_input = Some(ui);
                let worker = std::thread::spawn(move || {
                    let mut host = crate::live_host::Host::new([0.; 3]);
                    host.navigator_input = Some(worker);
                    // The first physical sample arms; the next interface pass
                    // sends the SAME request consumed by the live window.
                    host.service_navigator_pointer_passes(|_| Ok(())).unwrap();
                    host.service_navigator_pointer_passes(|_| Ok(())).unwrap();
                });
                let deadline = Instant::now() + std::time::Duration::from_secs(5);
                while !view.service_one_navigator_input(&selection).unwrap() {
                    assert!(Instant::now() < deadline, "navigator request missing");
                    std::thread::yield_now();
                }
                worker.join().unwrap();
                assert_eq!(view.details_visible, expanded);
                assert!(view.main_panel_visible());
                assert_eq!(
                    view.selected,
                    Some(crate::selection::Hit {
                        category: 0,
                        building: None
                    })
                );
                assert!(view.operations.building.is_none());
                assert!(!view.strategic);
                assert_eq!(view.camera_producer.as_ref().unwrap().kind(), 12);
                assert_eq!(view.controls.center, selection.center(0));
                let (_, result) = view.camera_producer.take().unwrap().retire();
                result.unwrap();
            }
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
#[path = "navigator_input_original_tests.rs"]
mod original_tests;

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
            && !self.engine_settings_ui.visible();
        let Some(view) = &mut self.inspection else {
            return Ok(());
        };
        view.publish_navigator_pointer(
            self.assets.navigator.bounds,
            &self.assets.selection.blocks,
            active,
        )
    }
    pub(super) fn navigator_pointer_pass(&mut self) -> Result<(), String> {
        self.publish_navigator_pointer()?;
        self.service_camera_turns();
        Ok(())
    }
}
impl Inspection {
    fn publish_navigator_pointer(
        &mut self,
        bounds: [f32; 4],
        blocks: &[openmt2001::board::Block],
        active: bool,
    ) -> Result<(), String> {
        if !active || !self.over_navigator() {
            self.navigator_pressed = false; //43c8e0 leave message3
        }
        if let Some(input) = &self.navigator_input {
            if !active || self.toolbar_right_held || self.ui_graph.is_some() {
                return input.clear();
            }
            input.publish(self.navigator_sample(bounds, blocks, self.navigator_pressed))?;
        }
        Ok(())
    }
    fn navigator_sample(
        &self,
        bounds: [f32; 4],
        blocks: &[openmt2001::board::Block],
        armed: bool,
    ) -> crate::live_host::navigator_input::Pointer {
        let category = self
            .pointer
            .and_then(|point| {
                crate::navigator::pick_inspection(
                    bounds,
                    blocks,
                    point,
                    self.live_status
                        .as_ref()
                        .map_or(Default::default(), |s| s.tutorial_interaction),
                )
            })
            .map(|(category, _)| blocks[category].id as u32);
        crate::live_host::navigator_input::Pointer {
            armed: armed
                && self.over_navigator()
                && !self.toolbar_right_held
                && self.ui_graph.is_none(),
            category,
            modal_secondary: !self.city_layers().hud_visible()
                || self.options_visible()
                || self.settings_visible()
                || self.save_visible()
                || self.auction.scene.is_some()
                || self.result.is_some()
                || self.result_pending.is_some(),
        }
    }
    pub(super) fn release_navigator_pointer(
        &self,
        bounds: [f32; 4],
        blocks: &[openmt2001::board::Block],
    ) -> Result<(), String> {
        if let Some(input) = &self.navigator_input {
            input.release(self.navigator_sample(bounds, blocks, self.interface_input_enabled()))?;
        }
        Ok(())
    }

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
    pub(super) fn apply_navigator_input(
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
        // The worker admitted this hover before event 103. That callback may
        // change the gate; the original still activates the admitted category.
        let category = selection
            .blocks
            .iter()
            .position(|b| b.id as u32 == category_id)
            .ok_or("Navigator category no longer presented")?;
        // 43d130 hands the minimap pick to the selection hand-off (0x4c3a20):
        // the block replaces a selected resident, whose follow and panel end
        // here exactly as they do for a click in the city (the other camera
        // routes retire it in queue_camera_event_with_picks).
        self.close_citizen()?;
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
    fn opening_statistics_rejects_an_unserviced_minimap_click() {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let bounds = [0., 0., 120., 100.];
                let blocks = [openmt2001::board::Block {
                    id: 7,
                    name: "Trial Property".into(),
                    text_id: 0,
                    kind: 0,
                    center: [0.; 2],
                    size: [80.; 2],
                    pavement_color: 0,
                    flags: 0,
                    street_sides: 0,
                }];
                let mut view = camera_live::host_primary_containing_tests::inspection_products(
                    openmt2001::render_scene::Scene::routing_test_fixture(),
                    bounds,
                    [0.; 4],
                    [0.; 4],
                    crate::auction_audio::Assets::routing_test_fixture(),
                    crate::transport_audio::Assets::routing_test_fixture(),
                    crate::era_audio::Assets::routing_test_fixture(),
                    crate::gameplay_sound::Assets::default(),
                );
                let (worker, ui) = crate::live_host::navigator_input::channel();
                view.navigator_input = Some(ui);
                view.pointer = Some([120, 100]);
                view.navigator_pressed = true;
                view.publish_navigator_pointer(bounds, &blocks, true)
                    .unwrap();
                view.release_navigator_pointer(bounds, &blocks).unwrap();
                view.navigator_pressed = false;
                view.stats_requested = true;
                view.publish_navigator_pointer(bounds, &blocks, true)
                    .unwrap();
                assert!(worker.routing_test_pointer().modal_secondary);
                view.stats_requested = false;
                view.publish_navigator_pointer(bounds, &blocks, true)
                    .unwrap();
                let mut host = crate::live_host::Host::new([0.; 3]);
                host.navigator_input = Some(worker);
                host.service_navigator_pointer_passes(|_| panic!("hidden navigator activated"))
                    .unwrap();
            })
            .unwrap()
            .join()
            .unwrap();
    }
    #[test]
    fn live_navigator_publication_uses_the_same_property_gate_as_caption_hover() {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let bounds = [0., 0., 120., 100.];
                let blocks = [(-100., 7), (100., 9)].map(|(x, id)| openmt2001::board::Block {
                    id,
                    name: format!("Trial Property {id}"),
                    text_id: 0,
                    kind: 0,
                    center: [x, 0.],
                    size: [80.; 2],
                    pavement_color: 0,
                    flags: 0,
                    street_sides: 0,
                });
                let mut view = Box::new(
                    camera_live::host_primary_containing_tests::inspection_products(
                        openmt2001::render_scene::Scene::routing_test_fixture(),
                        bounds,
                        [0.; 4],
                        [0.; 4],
                        crate::auction_audio::Assets::routing_test_fixture(),
                        crate::transport_audio::Assets::routing_test_fixture(),
                        crate::era_audio::Assets::routing_test_fixture(),
                        crate::gameplay_sound::Assets::default(),
                    ),
                );
                let (worker, input) = crate::live_host::navigator_input::channel();
                view.navigator_input = Some(input);
                let mut status = crate::live_host::Status::routing_test_fixture();
                status.tutorial_session = true;
                status.tutorial_enabled_controls = vec![103];
                view.live_status = Some(status);
                for allowed in [Some(7), Some(9), None] {
                    view.live_status
                        .as_mut()
                        .unwrap()
                        .tutorial_interaction
                        .enable_block_picking(allowed);
                    for (point, id) in [([100, 100], 7), ([140, 100], 9)] {
                        view.pointer = Some(point);
                        view.navigator_pressed = true;
                        view.publish_navigator_pointer(bounds, &blocks, true)
                            .unwrap();
                        let pointer = worker.routing_test_pointer();
                        assert!(pointer.armed);
                        assert_eq!(pointer.category, (allowed == Some(id)).then_some(id));
                        let mut hover = crate::navigator::CaptionHover::default();
                        let caption = hover.update(
                            bounds,
                            &blocks,
                            Some(point),
                            crate::navigator::CaptionAdmission::from_status(
                                view.live_status.as_ref(),
                                false,
                            ),
                        );
                        assert_eq!(
                            caption.map(|(index, _)| blocks[index].id as u32),
                            pointer.category
                        );
                    }
                }
                view.publish_navigator_pointer(bounds, &blocks, false)
                    .unwrap();
                assert!(!worker.routing_test_pointer().armed);
            })
            .unwrap()
            .join()
            .unwrap();
    }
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

#[cfg(test)]
#[path = "navigator_tutorial_tests.rs"]
mod tutorial_tests;

//! Finite ordinary-city controller: live UI queries at the registered 10 Hz row.
use super::{Assets, Inspection, camera_live};
use crate::{selection, tooltip::world::Target};

#[derive(Clone, Copy)]
struct Input {
    sequence: bool,
    enabled: bool,
    mode: u32,
    activity: bool,
    scene: u32,
    strategic: bool,
    selected: Option<selection::Hit>,
    selected_descriptor: Option<openmt2001::hover_colour::DescriptorId>,
    right_held: bool,
    footprint: bool,
    /// The build planner is open: 0x4c2ba0 skips the world pick (the caption
    /// stays) but still runs its footer, which selects the default cursor.
    planner: bool,
}
#[derive(Default)]
struct Pick {
    target: Option<Target>,
    caption: Option<Target>,
    retain_caption: bool,
}
fn descriptor(target: Target) -> openmt2001::hover_colour::DescriptorId {
    match target {
        Target::City(hit) => selection::hover_colour::property(hit.category),
        Target::Descriptor { kind, id } => openmt2001::hover_colour::DescriptorId { kind, id },
    }
}
fn update(
    focus: &mut camera_live::focus::Focus,
    state: &mut selection::hover_colour::State,
    input: Input,
    pick: impl FnOnce() -> Result<Pick, String>,
    caption: impl FnOnce(Option<Target>) -> Result<Option<Vec<u8>>, String>,
) -> Result<bool, String> {
    if !state
        .clock
        .begin_controller(input.sequence, input.enabled, input.mode as i32)?
    {
        return Ok(false);
    }
    state.target = None;
    // 4c2bdc: colour/transient retirement precedes this return, while the
    // primary caption, previous descriptor reference and cursor survive it.
    if input.activity {
        return Ok(true);
    }
    if input.scene == 1 {
        // Footprint-grid production remains with the existing build-form
        // consumer, and an open planner (the build manager) skips the pick the
        // same way: no caption change, no target, but the footer still runs and
        // selects the default cursor.
        let picked = if input.footprint || input.planner {
            Pick {
                retain_caption: true,
                ..Default::default()
            }
        } else {
            pick()?
        };
        state.target = picked.target;
        if !picked.retain_caption {
            focus.update_world(0, input.strategic, || Ok(picked.caption), caption)?;
        }
    }
    state.clock.finish_controller(
        state.target.map(descriptor),
        input.selected_descriptor.or_else(|| {
            input
                .selected
                .map(|hit| selection::hover_colour::property(hit.category))
        }),
    )?;
    if !input.right_held {
        state.cursor = camera_live::pick_status_host_index(
            state.target.map(camera_live::WorldPick::from_target),
            input.footprint,
            false,
        );
    }
    Ok(true)
}

/// Answer the waiting worker. A failed query is reported once and dropped:
/// the worker is told the tick completed, so neither thread stops the city.
fn answer(reply: &std::sync::mpsc::Sender<Result<(), String>>, result: Result<(), String>) {
    if let Err(error) = result {
        crate::live_host::controller::report_presentation_failure(&error);
    }
    let _ = reply.send(Ok(()));
}

impl Inspection {
    /// The strategic panel's locator rectangle covers the pointer. One
    /// definition for the draw path and the controller.
    pub(super) fn refresh_locator_blocked(&mut self, menu: Option<&crate::menu::Menu>) {
        self.locator_blocked = self.strategic
            && (self.ui_graph.is_none() || self.graph_input(camera_live::ui_graph::PanelId::C))
            && self.locator.as_ref().is_some_and(|locator| {
                menu.is_some_and(|menu| {
                    self.pointer
                        .is_some_and(|point| menu.locator_assets().contains(locator, point))
                })
            });
    }
    /// The strategic world cache and bracket clock only run over the plain
    /// strategic city (no planner, adjustment, auction or hidden HUD).
    pub(super) fn strategic_world_visible(&self) -> bool {
        self.strategic
            && self.city_layers().hud_visible()
            && !self.auction_visible()
            && self.adjustment.is_none()
            && !self.planner_open()
    }
    /// The single value both writers of C's world pointer publish, so the
    /// controller row and the frame agree in every strategic sub-state.
    pub(super) fn strategic_world_pointer(
        &self,
        blocks: &[openmt2001::board::Block],
        menu: Option<&crate::menu::Menu>,
        occupied: bool,
        hovered: Option<selection::Hit>,
    ) -> Option<openmt2001::strategic_inputs::activity::WorldPointer> {
        let (locator, menu) = self.locator.as_ref().zip(menu)?;
        self.ui_graph
            .is_none()
            .then(|| openmt2001::strategic_inputs::activity::WorldPointer {
                strategic: self.strategic_world_visible(),
                occupied,
                inside_report: menu.locator_assets().report_contains(locator, self.pointer),
                property: hovered.and_then(|hit| blocks.get(hit.category).map(|b| b.id)),
                list_category: locator.report_cache_category(menu.locator_assets(), self.pointer),
                clear_list_cache: locator.poll_info_visible(),
            })
    }
    /// The cursor image for the attached controller. Only the city under the
    /// pointer shows the last pick's image: elsewhere (panel backgrounds, the
    /// time panel, an open planner's view) it is the plain arrow.
    pub(super) fn controller_cursor(&self, over_city: bool, paused: bool) -> usize {
        if paused || !over_city {
            0
        } else {
            self.hover_colour.cursor
        }
    }
    /// Hovered resident for the corner markers. With the registered controller
    /// attached the pick lives in the controller's stored target, not in the
    /// frame's own (skipped) pick.
    pub(super) fn resident_hover_target(&self, frame_pick: Option<Target>) -> Option<Target> {
        let picked = if self.navigator_input.is_some() {
            self.hover_colour.target
        } else {
            frame_pick
        };
        picked.filter(|target| matches!(target, Target::Descriptor { kind: 1 | 2, .. }))
    }
    pub(super) fn service_controller(
        &mut self,
        assets: &Assets,
        menu: Option<&crate::menu::Menu>,
        left_shift: bool,
    ) -> Result<(), String> {
        while let Some(Ok(request)) = self.navigator_input.as_ref().map(|ui| ui.try_controller()) {
            // A failed query only drops this optional presentation (the original
            // controller cannot fail): say so once and answer the worker with
            // success, so neither side stops the city.
            let result = self.apply_controller(assets, menu, left_shift, &request);
            answer(&request.reply, result);
        }
        Ok(())
    }
    fn apply_controller(
        &mut self,
        assets: &Assets,
        menu: Option<&crate::menu::Menu>,
        left_shift: bool,
        request: &crate::live_host::controller::Request,
    ) -> Result<(), String> {
        use crate::live_host::process_runtime::Byte;
        let process = &assets.process_runtime;
        let sequence = process
            .byte(Byte::Suppressed8b0700)
            .map_err(|e| e.to_string())?
            != 0;
        // The sequence gate must not read the later controller byte.
        if sequence {
            return Ok(());
        }
        let enabled = process
            .byte(Byte::Controller920888)
            .map_err(|e| e.to_string())?
            != 0;
        if !enabled
            || request.mode == 4
            || !self.city_layers().hud_visible()
            || self.chat_panel.open
        {
            return Ok(());
        }
        let picking = selection::PickPolicy::from_projection(
            process.picking_projection().map_err(|e| e.to_string())?,
        );
        self.refresh_locator_blocked(menu);
        let input = Input {
            sequence,
            enabled,
            mode: if self.strategic { 3 } else { request.mode },
            activity: self.controller_ui_lock(&assets.time_panel, menu),
            scene: request.scene,
            strategic: self.strategic,
            selected: self.selected,
            selected_descriptor: self.citizen.active.as_ref().map(|active| {
                let query = &active.snapshot.query;
                openmt2001::hover_colour::DescriptorId {
                    kind: query.kind,
                    id: query.id,
                }
            }),
            right_held: self.mouse_buttons[1],
            footprint: self.planning.as_ref().is_some_and(|form| form.step == 2),
            planner: self.planner_open(),
        };
        let person_pool = picking.person_pool(left_shift, self.strategic);
        let pointer = self.world_caption_pointer(&assets.time_panel, menu);
        let camera = self.camera;
        let scene = &self.scene;
        let people = self.people.as_ref();
        let detail = u32::from(self.settings_menu.graphics.distance);
        let players = self
            .locator
            .as_ref()
            .map(|l| l.financial_records())
            .unwrap_or(&scene.saved_players);
        self.hover_colour.clock = request.colour.clone();
        let ran = update(
            &mut self.camera_focus,
            &mut self.hover_colour,
            input,
            || {
                let target = if let Some(point) = pointer {
                    if person_pool {
                        selection::person_pick(people, camera, scene, detail, point, left_shift)?
                    } else {
                        assets
                            .selection
                            .try_pick_with_policy(
                                camera,
                                scene,
                                point,
                                input.selected,
                                picking,
                                input.strategic,
                            )?
                            .map(Into::into)
                    }
                } else {
                    None
                };
                let hit = match target {
                    Some(Target::City(hit)) => Some(hit),
                    _ => None,
                };
                let caption = if input.strategic {
                    target.filter(|_| hit.is_some_and(|hit| hit.building.is_some()))
                } else {
                    target
                };
                Ok(Pick {
                    target,
                    caption,
                    retain_caption: picking.retains_caption(input.strategic, hit),
                })
            },
            |target| {
                if let Some(Target::Descriptor { kind: 1 | 2, id }) = target {
                    people.map_or(Ok(None), |people| {
                        people.caption(id, &assets.ui_text.fonts().language)
                    })
                } else {
                    crate::tooltip::world::caption(
                        target,
                        &assets.selection.blocks,
                        &scene.inspection_buildings,
                        players,
                        assets
                            .inputs
                            .game_data
                            .get(openmt2001::game_data::interface::DESCRIPTOR_CAPTIONS)
                            .ok(),
                        &assets.ui_text.fonts().language,
                    )
                }
            },
        )?;
        if ran {
            self.hovered = match self.hover_colour.target {
                Some(Target::City(hit)) => Some(hit),
                _ => None,
            };
            let visible = self.strategic_world_visible();
            let pointer = self.strategic_world_pointer(
                &assets.selection.blocks,
                menu,
                input.activity,
                self.hovered,
            );
            if let (Some(locator), Some(pointer)) = (&mut self.locator, pointer) {
                locator.world_frame(visible, pointer)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input() -> Input {
        Input {
            sequence: false,
            enabled: true,
            mode: 0,
            activity: false,
            scene: 1,
            strategic: false,
            selected: None,
            selected_descriptor: None,
            right_held: false,
            footprint: false,
            planner: false,
        }
    }
    fn target(category: usize, building: Option<usize>) -> Target {
        Target::City(selection::Hit { category, building })
    }
    fn sample(target: Option<Target>) -> Result<Pick, String> {
        Ok(Pick {
            target,
            caption: target,
            ..Default::default()
        })
    }
    fn text(target: Option<Target>) -> Result<Option<Vec<u8>>, String> {
        Ok(target.map(|_| b"Invented Quartz Workshop".to_vec()))
    }
    #[test]
    fn controller_restores_then_retires_transient_before_ui_return() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let first = Some(target(7, Some(13)));
        update(&mut focus, &mut state, input(), || sample(first), text).unwrap();
        let output = state.clock.output().unwrap();
        assert!(output.is_some());
        let cursor = state.cursor;
        focus
            .show_child(camera_live::focus::ChildKey::MainToggle, 731, true)
            .unwrap();
        assert!(
            update(
                &mut focus,
                &mut state,
                Input {
                    activity: true,
                    ..input()
                },
                || panic!("UI occupancy queried the world"),
                |_| panic!("UI occupancy formatted a caption")
            )
            .unwrap()
        );
        assert_eq!(state.clock.output().unwrap(), None);
        assert_eq!(state.target, None);
        assert_eq!(focus.world_target(), first);
        assert_eq!(focus.caption(), Some(731));
        assert_eq!(state.cursor, cursor);
        update(
            &mut focus,
            &mut state,
            input(),
            || sample(Some(target(11, None))),
            text,
        )
        .unwrap();
        assert_ne!(state.clock.output().unwrap(), output);
    }
    #[test]
    fn controller_suppression_preserves_colour_caption_and_cursor() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let first = Some(target(7, None));
        update(&mut focus, &mut state, input(), || sample(first), text).unwrap();
        let output = state.clock.output().unwrap();
        let cursor = state.cursor;
        for gates in [
            Input {
                sequence: true,
                ..input()
            },
            Input {
                enabled: false,
                ..input()
            },
            Input { mode: 4, ..input() },
        ] {
            assert!(
                !update(
                    &mut focus,
                    &mut state,
                    gates,
                    || panic!("suppressed query"),
                    |_| panic!("suppressed caption")
                )
                .unwrap()
            );
            assert_eq!(state.clock.output().unwrap(), output);
            assert_eq!(state.target, first);
            assert_eq!(focus.world_target(), first);
            assert_eq!(state.cursor, cursor);
        }
    }
    #[test]
    fn controller_changes_targets_and_clears_on_real_miss_but_preserves_query_failure() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        for picked in [
            target(7, None),
            target(7, Some(13)),
            Target::Descriptor { kind: 2, id: 91 },
        ] {
            update(
                &mut focus,
                &mut state,
                input(),
                || sample(Some(picked)),
                text,
            )
            .unwrap();
            assert_eq!(focus.world_target(), Some(picked));
            assert_eq!(state.target, Some(picked));
            assert_eq!(
                state.cursor,
                camera_live::pick_status_host_index(
                    Some(camera_live::WorldPick::from_target(picked)),
                    false,
                    false
                )
            );
        }
        let retained = focus.world_target();
        let clock = state.clock.clone();
        assert_eq!(
            update(
                &mut focus,
                &mut state,
                input(),
                || {
                    assert_eq!(
                        clock.output().unwrap(),
                        None,
                        "restore must precede the fallible query"
                    );
                    Err("invented query failure".into())
                },
                |_| panic!("failed query formatted a caption")
            ),
            Err("invented query failure".into())
        );
        assert_eq!(focus.world_target(), retained);
        assert_eq!(state.target, None);
        update(&mut focus, &mut state, input(), || sample(None), text).unwrap();
        assert_eq!(focus.world_target(), None);
        assert_eq!(state.cursor, 0);
    }
    #[test]
    fn strategic_caption_is_immediate_and_fixed_hit_keeps_existing_primary() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let strategic = Input {
            strategic: true,
            mode: 3,
            ..input()
        };
        let first = Some(target(7, Some(13)));
        update(&mut focus, &mut state, strategic, || sample(first), text).unwrap();
        assert_eq!(
            focus.world_caption(),
            Some(b"Invented Quartz Workshop".as_slice())
        );
        let fixed = Some(target(11, None));
        update(
            &mut focus,
            &mut state,
            strategic,
            || {
                Ok(Pick {
                    target: fixed,
                    retain_caption: true,
                    ..Default::default()
                })
            },
            |_| panic!("fixed strategic hit must not show primary"),
        )
        .unwrap();
        assert_eq!(state.target, fixed);
        assert_eq!(focus.world_target(), first);
        update(&mut focus, &mut state, strategic, || sample(None), text).unwrap();
        assert_eq!(focus.world_target(), None);
    }
    #[test]
    fn missing_business_caption_keeps_descriptor_colour_and_cursor() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let first = Some(target(7, None));
        update(&mut focus, &mut state, input(), || sample(first), text).unwrap();
        let unlinked = Some(target(7, Some(13)));
        update(
            &mut focus,
            &mut state,
            input(),
            || sample(unlinked),
            |_| Ok(None),
        )
        .unwrap();
        assert_eq!(focus.world_target(), None);
        assert_eq!(state.target, unlinked);
        assert!(state.clock.output().unwrap().is_some());
        assert_eq!(
            state.cursor,
            camera_live::pick_status_host_index(
                unlinked.map(camera_live::WorldPick::from_target),
                false,
                false
            )
        );
    }
    #[test]
    fn committed_descriptor_does_not_pulse_and_right_hold_skips_only_cursor_footer() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let selected = selection::Hit {
            category: 7,
            building: None,
        };
        update(
            &mut focus,
            &mut state,
            Input {
                selected: Some(selected),
                ..input()
            },
            || sample(Some(selected.into())),
            text,
        )
        .unwrap();
        assert_eq!(state.clock.output().unwrap(), None);
        assert_eq!(focus.world_target(), Some(selected.into()));
        let cursor = state.cursor;
        let person = Some(Target::Descriptor { kind: 2, id: 91 });
        update(
            &mut focus,
            &mut state,
            Input {
                right_held: true,
                ..input()
            },
            || sample(person),
            text,
        )
        .unwrap();
        assert_eq!(focus.world_target(), person);
        assert_eq!(state.cursor, cursor);
        assert!(state.clock.output().unwrap().is_some());
    }
    #[test]
    fn selected_resident_keeps_caption_and_cursor_without_hover_pulse() {
        for kind in [1, 2] {
            let mut focus = camera_live::focus::Focus::default();
            let mut state = selection::hover_colour::State::default();
            let picked = Target::Descriptor { kind, id: 91 };
            let selected_descriptor = Some(descriptor(picked));
            update(
                &mut focus,
                &mut state,
                Input {
                    selected_descriptor,
                    ..input()
                },
                || sample(Some(picked)),
                text,
            )
            .unwrap();
            assert_eq!(state.target, Some(picked));
            assert_eq!(focus.world_target(), Some(picked));
            assert_eq!(
                state.clock.output().unwrap(),
                None,
                "the committed resident must not pulse"
            );
            assert_eq!(
                state.cursor,
                camera_live::pick_status_host_index(
                    Some(camera_live::WorldPick::from_target(picked)),
                    false,
                    false
                )
            );
            let other = Target::Descriptor { kind, id: 92 };
            update(
                &mut focus,
                &mut state,
                Input {
                    selected_descriptor,
                    ..input()
                },
                || sample(Some(other)),
                text,
            )
            .unwrap();
            assert!(
                state.clock.output().unwrap().is_some(),
                "another resident still pulses"
            );
        }
    }
    #[test]
    fn noncity_scene_runs_footer_without_query_or_caption_and_right_hold_retains_cursor() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let first = Some(target(7, None));
        update(&mut focus, &mut state, input(), || sample(first), text).unwrap();
        let cursor = state.cursor;
        update(
            &mut focus,
            &mut state,
            Input {
                scene: 2,
                right_held: true,
                ..input()
            },
            || panic!("noncity scan"),
            |_| panic!("noncity caption"),
        )
        .unwrap();
        assert_eq!(focus.world_target(), first);
        assert_eq!(state.target, None);
        assert_eq!(state.clock.output().unwrap(), None);
        assert_eq!(state.cursor, cursor);
        update(
            &mut focus,
            &mut state,
            Input {
                scene: 2,
                ..input()
            },
            || panic!("noncity scan"),
            |_| panic!("noncity caption"),
        )
        .unwrap();
        assert_eq!(state.cursor, 0);
    }

    fn city_view() -> Inspection {
        let mut scene = openmt2001::render_scene::Scene::routing_test_fixture();
        scene.world_size = [1280., 960.];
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
        view.pointer = Some([640, 480]);
        view.world_pointer = view.pointer;
        view
    }
    /// The planner is not the UI lock: with it open and the pointer over the
    /// city the controller keeps its caption, drops the stale pick and runs the
    /// footer, whose default cursor replaces the last property's image.
    #[test]
    fn open_planner_is_not_a_ui_lock_and_its_footer_resets_the_cursor() {
        let mut view = city_view();
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let first = Some(target(7, Some(13)));
        update(&mut focus, &mut state, input(), || sample(first), text).unwrap();
        assert_ne!(state.cursor, 0, "a picked building has its own cursor");
        let (_keep, pending) = std::sync::mpsc::channel();
        view.planning_pending = Some(pending);
        assert!(view.planner_open());
        // The caption pointer is gone (no world pick), but the city is not locked.
        assert_eq!(view.scene_pointer(), None);
        let lock = view.scene_pointer_with(false).is_none();
        assert!(!lock, "pointer over the city is not over a control");
        update(
            &mut focus,
            &mut state,
            Input {
                activity: lock,
                planner: view.planner_open(),
                ..input()
            },
            || panic!("planner open queried the world"),
            |_| panic!("planner open formatted a caption"),
        )
        .unwrap();
        assert_eq!(state.cursor, 0, "default arrow over the city");
        assert_eq!(state.target, None);
        assert_eq!(state.clock.output().unwrap(), None);
        assert_eq!(focus.world_target(), first, "caption untouched");
        // Over a planner control (the lock) the previous cursor survives.
        let cursor = {
            update(&mut focus, &mut state, input(), || sample(first), text).unwrap();
            state.cursor
        };
        update(
            &mut focus,
            &mut state,
            Input {
                activity: true,
                planner: true,
                ..input()
            },
            || panic!("locked"),
            |_| panic!("locked"),
        )
        .unwrap();
        assert_eq!(state.cursor, cursor);
    }
    /// The Wine-observed rule: property -> panel background is the plain arrow.
    #[test]
    fn cursor_off_the_city_is_the_plain_arrow_not_the_last_pick() {
        let mut view = city_view();
        let mut focus = camera_live::focus::Focus::default();
        update(
            &mut focus,
            &mut view.hover_colour,
            input(),
            || sample(Some(target(7, Some(13)))),
            text,
        )
        .unwrap();
        let picked = view.hover_colour.cursor;
        assert_ne!(picked, 0);
        assert_eq!(view.controller_cursor(true, false), picked);
        assert_eq!(view.controller_cursor(false, false), 0);
        assert_eq!(view.controller_cursor(true, true), 0);
        // The planner's view is not "the city under the pointer" either.
        view.planning_pending = Some(std::sync::mpsc::channel().1);
        view.pointer = Some([640, 480]);
        view.world_pointer = view.pointer;
        assert_eq!(view.scene_pointer(), None);
        assert_eq!(
            view.controller_cursor(view.scene_pointer().is_some(), false),
            0
        );
    }
    /// With the controller attached the hover corner markers of a Shift-hovered
    /// resident come from its stored pick; the frame no longer picks.
    #[test]
    fn attached_controller_pick_feeds_resident_hover_markers() {
        let mut view = city_view();
        let resident = Some(Target::Descriptor { kind: 1, id: 5 });
        let vehicle = Some(Target::Descriptor { kind: 9, id: 5 });
        // Unattached: the frame's own pick.
        assert_eq!(view.resident_hover_target(resident), resident);
        assert_eq!(view.resident_hover_target(vehicle), None);
        let (_worker, ui) = crate::live_host::navigator_input::channel();
        view.navigator_input = Some(ui);
        view.hover_colour.target = resident;
        assert_eq!(view.resident_hover_target(None), resident);
        view.hover_colour.target = Some(Target::City(selection::Hit {
            category: 2,
            building: None,
        }));
        assert_eq!(view.resident_hover_target(None), None);
        view.hover_colour.target = None;
        assert_eq!(view.resident_hover_target(resident), None);
    }
    /// One definition of "the strategic world is live": a planner, adjustment or
    /// auction makes the controller row and the frame both publish
    /// strategic = false, so a property miss keeps the cached category.
    #[test]
    fn strategic_world_pointer_agrees_in_every_substate() {
        use openmt2001::strategic_inputs::activity::{World, WorldPointer};
        let mut view = city_view();
        view.strategic = true;
        assert!(view.strategic_world_visible());
        let publish = |view: &Inspection| {
            let mut world = World {
                category: Some(3),
                pointer: WorldPointer {
                    strategic: view.strategic_world_visible(),
                    ..Default::default()
                },
                ..Default::default()
            };
            world.controller(true);
            world.category
        };
        assert_eq!(
            publish(&view),
            None,
            "plain strategic city clears on a miss"
        );
        view.planning_pending = Some(std::sync::mpsc::channel().1);
        assert!(view.planner_open());
        // An open planner is a planner state, not a plain city: keep the cache.
        assert!(!view.strategic_world_visible());
        assert_eq!(publish(&view), Some(3));
    }
    #[test]
    fn failed_query_answers_the_worker_with_success() {
        let (reply, answer_rx) = std::sync::mpsc::channel();
        answer(&reply, Err("invented geometry failure".into()));
        assert_eq!(answer_rx.try_recv(), Ok(Ok(())));
        answer(&reply, Ok(()));
        assert_eq!(answer_rx.try_recv(), Ok(Ok(())));
    }

    /// A right press dismisses a panel/toolbar caption (E03, 43c8e0) and the
    /// registered controller must not bring it back while the button is held:
    /// over the panel it is locked out, and over the city the same world pick
    /// leaves the (already hidden) child slot alone.
    #[test]
    fn controller_ticks_do_not_revive_a_caption_dismissed_by_right_press() {
        let mut focus = camera_live::focus::Focus::default();
        let mut state = selection::hover_colour::State::default();
        let property = Some(target(7, None));
        update(&mut focus, &mut state, input(), || sample(property), text).unwrap();
        // A toolbar caption takes the slot, ripens, then the right press clears it.
        focus
            .show_child(camera_live::focus::ChildKey::Toolbar(3), 731, true)
            .unwrap();
        assert_eq!(focus.caption(), Some(731));
        focus.clear_child();
        assert_eq!(focus.caption(), None);
        let held = Input {
            right_held: true,
            ..input()
        };
        let cursor = state.cursor;
        for tick in 0..60 {
            // Pointer on the panel: the UI lock returns before any caption work.
            let locked = Input {
                activity: true,
                ..held
            };
            update(
                &mut focus,
                &mut state,
                locked,
                || panic!("locked"),
                |_| panic!("locked"),
            )
            .unwrap();
            // Pointer back on the same property: same target, no re-show.
            update(&mut focus, &mut state, held, || sample(property), text).unwrap();
            focus.advance();
            assert_eq!(focus.caption(), None, "tick {tick}");
            assert_eq!(
                state.cursor, cursor,
                "the right-hold cursor stays the camera's"
            );
        }
    }
}

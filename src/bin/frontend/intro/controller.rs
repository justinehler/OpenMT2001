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
        let picked = pick()?;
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

impl Inspection {
    pub(super) fn service_controller(
        &mut self,
        assets: &Assets,
        menu: Option<&crate::menu::Menu>,
        left_shift: bool,
    ) -> Result<(), String> {
        while let Some(Ok(request)) = self.navigator_input.as_ref().map(|ui| ui.try_controller()) {
            let result = self.apply_controller(assets, menu, left_shift, &request);
            // Always answer a reached query failure before surfacing it to the UI.
            let _ = request.reply.send(result.clone());
            result?;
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
        self.locator_blocked = self.strategic
            && self.locator.as_ref().is_some_and(|locator| {
                menu.is_some_and(|menu| {
                    self.pointer
                        .is_some_and(|point| menu.locator_assets().contains(locator, point))
                })
            });
        let input = Input {
            sequence,
            enabled,
            mode: if self.strategic { 3 } else { request.mode },
            activity: self.world_caption_panel_occupied(&assets.time_panel, menu),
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
                // Footprint-grid production remains with the existing build-form
                // consumer; this branch must not substitute an ordinary caption.
                if input.footprint {
                    return Ok(Pick {
                        retain_caption: true,
                        ..Default::default()
                    });
                }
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
            let visible = self.strategic
                && self.city_layers().hud_visible()
                && !self.auction_visible()
                && self.adjustment.is_none()
                && self.planning.is_none();
            if let (Some(locator), Some(menu)) = (&mut self.locator, menu) {
                let inside_report = menu.locator_assets().report_contains(locator, self.pointer);
                let list_category =
                    locator.report_cache_category(menu.locator_assets(), self.pointer);
                locator.world_frame(
                    visible,
                    openmt2001::strategic_inputs::activity::WorldPointer {
                        strategic: self.strategic,
                        occupied: input.activity,
                        inside_report,
                        property: self.hovered.and_then(|hit| {
                            assets.selection.blocks.get(hit.category).map(|b| b.id)
                        }),
                        list_category,
                        clear_list_cache: locator.poll_info_visible(),
                    },
                )?;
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
}

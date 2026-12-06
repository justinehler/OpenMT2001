//! World mouse dispatch reached by Intro's window input route after UI capture.
use super::super::*;

pub(super) fn mouse(
    view: &mut Inspection,
    selection: &crate::selection::Assets,
    physical: &camera_live::PhysicalInput,
    menu: Option<&crate::menu::Menu>,
    button: winit::event::MouseButton,
    pressed: bool,
) {
    if button != winit::event::MouseButton::Left {
        return;
    }
    view.mouse_buttons[0] = pressed;
    if pressed
        && !view.mouse_buttons[1]
        // Tutorial restrictions take precedence over the
        // Shift person pool, and disabled picking admits none.
        && view
            .pick_policy()
            .hover_mode()
            .person_pool(view.strategic, physical.left_shift())
        && let Some(point) = view.scene_pointer()
    {
        let picked = crate::selection::person_pick(
            view.people.as_ref(),
            view.camera,
            &view.scene,
            u32::from(view.settings_menu.graphics.distance),
            point,
            true,
        );
        match picked {
            Ok(Some(crate::tooltip::world::Target::Descriptor {
                kind: kind @ (1 | 2),
                id,
            })) => {
                if let Err(error) = view.pick_citizen(id, kind, physical.left_ctrl()) {
                    view.save_dialog.fail(error);
                }
            }
            Err(error) => view.save_dialog.fail(error),
            _ => (),
        }
        view.double_click.clear();
        return;
    }
    if pressed
        && !view.mouse_buttons[1]
        && !view
            .pick_policy()
            .hover_mode()
            .person_pool(view.strategic, physical.left_shift())
        && !view
            .live_status
            .as_ref()
            .is_some_and(|status| status.tutorial_controls.picking_disabled)
        && view.scene_pointer().is_some()
    {
        let mut picked = view.scene_pointer().and_then(|point| {
            selection.pick_with_policy(
                view.camera,
                &view.scene,
                point,
                view.selected,
                view.pick_policy(),
                view.strategic,
            )
        });
        // 0x4ba91a admits a selection/action only for a picked descriptor.
        // Hover and captions are refreshed independently by the presentation pass.
        if picked.is_none() {
            if let Some(point) = view.cursor {
                view.double_click.press(view.started.elapsed(), point);
            }
            return;
        }
        if view.camera_producer.is_none()
            && !view.strategic
            && picked.and_then(|hit| hit.building).is_some_and(|index| {
                let building = &view.scene.inspection_buildings[index];
                building.business().is_none() && building.initialized_apartment.is_none()
            })
        {
            // 0x4c3a20 leaves the committed target and its panels intact.
            return;
        }
        if view.camera_producer.is_none()
            && let Err(error) = view.close_citizen()
        {
            view.save_dialog.fail(error);
            return;
        }
        let tutorial_pick = picked.and_then(|hit| {
            let category_id = selection.blocks[hit.category].id as u32;
            let slot = hit.building.map(|index| {
                let building = &view.scene.inspection_buildings[index];
                building
                    .runtime_slot
                    .or(building.saved_slot)
                    .unwrap_or(index)
            });
            let selected_category = view
                .selected
                .map(|selected| selection.blocks[selected.category].id as u32);
            let status = view.live_status.as_ref()?;
            let pick = status.tutorial_interaction.scene_pick(
                category_id,
                slot,
                view.strategic,
                selected_category,
            )?;
            if !matches!(pick, crate::tutorial_two_interaction::Pick::Building { .. }) {
                picked = Some(crate::selection::Hit {
                    building: None,
                    ..hit
                });
            }
            Some(pick)
        });
        if view
            .live_status
            .as_ref()
            .is_some_and(|status| status.tutorial_interaction.has_pick_gate())
            && tutorial_pick.is_none()
        {
            view.double_click.clear();
            return;
        }
        // 0x4ba580 gates the picked-object action (0x4c3b80 family) behind the
        // player pause but not the selection hand-off: a double click selects
        // while paused and opens nothing further.
        let action_admitted = view.interface_input_enabled();
        let double = view
            .cursor
            .is_some_and(|point| view.double_click.press(view.started.elapsed(), point))
            && action_admitted;
        let selected = if view.strategic {
            picked.map(|hit| crate::selection::Hit {
                category: hit.category,
                building: None,
            })
        } else {
            picked
        };
        let changed = view.selected != selected;
        if !view.strategic
            && view.camera_producer.is_some()
            && let Some(hit) = selected
        {
            for action in [false, true] {
                if (!action && !changed) || (action && !double) {
                    continue;
                }
                let picks = tutorial_pick
                    .map(|pick| if action { pick.action() } else { pick })
                    .into_iter()
                    .collect();
                let open_adjustment = action
                    && !view.live_status.as_ref().is_some_and(|s| {
                        s.auction_locked_categories
                            .contains(&selection.blocks[hit.category].id)
                    });
                let expected = if hit.building.is_some() {
                    camera_producer::identity_for_hit(&view.scene, selection, hit).map(Some)
                } else {
                    Ok(None)
                };
                let event = if hit.building.is_some() {
                    camera_producer::Event::Actor {
                        selected: hit,
                        auto_rotate: view.settings_menu.gameplay.auto_rotate,
                        origin: if action {
                            camera_producer::ActorOrigin::Action
                        } else {
                            camera_producer::ActorOrigin::Scene
                        },
                    }
                } else {
                    camera_producer::Event::Block {
                        category: selection.blocks[hit.category].id as u32,
                        selected: hit,
                        origin: if action {
                            camera_producer::BlockOrigin::Action
                        } else {
                            camera_producer::BlockOrigin::Selection
                        },
                    }
                };
                if let Err(error) = expected.and_then(|expected| {
                    view.queue_camera_event_with_picks(
                        event,
                        expected,
                        None,
                        open_adjustment,
                        picks,
                    )
                }) {
                    view.save_dialog.fail(error);
                    break;
                }
            }
            return;
        }
        if changed {
            view.hide_adjustment();
        }
        view.selected = selected;
        if view.strategic {
            if changed
                && !double
                && let Some(pick) = tutorial_pick
            {
                view.send_tutorial_pick(pick);
            }
            if double && let Some(hit) = view.selected {
                if view.camera_producer.is_some() {
                    let event = camera_producer::Event::Block {
                        category: selection.blocks[hit.category].id as u32,
                        selected: hit,
                        origin: camera_producer::BlockOrigin::StrategicDoubleClick,
                    };
                    let picks =
                        tutorial_pick.map_or_else(Vec::new, |pick| pick.inputs(changed, true));
                    if let Err(error) =
                        view.queue_camera_event_with_picks(event, None, None, false, picks)
                    {
                        view.save_dialog.fail(error);
                    }
                    return;
                }
                if let Some(pick) = tutorial_pick {
                    for pick in pick.inputs(changed, true) {
                        view.send_tutorial_pick(pick);
                    }
                }
                view.building_camera = false;
                view.controls = crate::navigation::block_entry(selection.center(hit.category));
                view.inertia = openmt2001::camera::BlockCameraInertia::new(
                    view.camera.eye,
                    view.camera.target,
                );
                view.strategic = false;
                view.return_camera = None;
                view.title_state = None;
                view.reframe_pending = true;
                eprintln!(
                    "Strategic double-click: category {} -> mode12, height120/radius80",
                    selection.blocks[hit.category].id
                );
            }
        } else if let Some(index) = view.selected {
            if let Some(pick) = tutorial_pick {
                for pick in pick.inputs(changed, double) {
                    view.send_tutorial_pick(pick);
                }
            }
            if double
                && !view.live_status.as_ref().is_some_and(|status| {
                    status
                        .auction_locked_categories
                        .contains(&selection.blocks[index.category].id)
                })
                && let (Some(building), Some(menu)) = (index.building, menu)
            {
                match menu.adjustment_assets().open_for_owner(
                    &view.scene,
                    building,
                    view.live_status.as_ref().and_then(|s| s.business_owner),
                ) {
                    Ok(panel) => view.adjustment = panel,
                    Err(error) => {
                        eprintln!("Business Adjustment unavailable: {error}")
                    }
                }
                view.keys = [false; 4];
                view.taps = [false; 4];
                view.mouse_buttons = [false; 2];
                view.drag = [0; 2];
            }
            let close_up = index.building.and_then(|i| {
                let building = &view.scene.inspection_buildings[i];
                crate::navigation::building_entry_with_options(
                    selection.blocks[index.category].center,
                    [building.translation[0], building.translation[2]],
                    building.camera_entrance,
                    building.kind == 2,
                    view.controls.angle,
                    view.building_angle,
                    selection.center(index.category),
                    view.settings_menu.gameplay.auto_rotate,
                )
            });
            if let Some((controls, angle)) = close_up {
                view.controls = controls;
                view.building_angle = angle;
                view.building_camera = true;
                eprintln!(
                    "Building selection -> mode13 camera; Auto Rotate {}",
                    view.settings_menu.gameplay.auto_rotate
                );
            } else {
                if index.building.is_some() {
                    eprintln!(
                        "Building close-up unresolved: no original entrance; retaining parent block camera"
                    );
                }
                view.building_camera = false;
                view.controls.center = selection.center(index.category);
                view.controls.height = openmt2001::gameplay_values::camera::BLOCK_CAMERA_HEIGHT;
                view.controls.radius = openmt2001::gameplay_values::camera::BLOCK_CAMERA_RADIUS;
            }
        }
    }
}

#[cfg(test)]
#[path = "scene_mouse_tests.rs"]
mod tests;

//! Script-only rendezvous for the ordinary presentation producer.
use super::{Event, Resolved, View};
use crate::intro::{Assets, Inspection};
use std::time::{Duration, Instant};

pub(in crate::intro) fn service(view: &mut Inspection, assets: &Assets) -> Result<(), String> {
    if let Some(mut inbox) = view.camera_script_inbox.take() {
        // Only local presentation operations run here. No FreshRequest
        // or SessionServices callback can reenter the waiting Lua VM.
        let result = (|| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(8) {
                let service = inbox.try_script(|request| {
                    use openmt2001::camera::script_api::Request;
                    if let Request::ActorPosition { actor, component } = request {
                        return view.auction.script_actor_position(actor, component);
                    }
                    let changes_view = matches!(
                        request,
                        Request::Mode { .. } | Request::Building(_) | Request::View(_)
                    );
                    let mut state = View::read(view);
                    let result = if let Request::Building(live) = request {
                        let category = assets
                            .selection
                            .blocks
                            .iter()
                            .position(|b| b.id as u32 == live.category_id)
                            .ok_or("Script camera category identity missing")?;
                        let building = view
                            .scene
                            .inspection_buildings
                            .iter()
                            .position(|b| {
                                b.runtime_slot.or(b.saved_slot) == Some(live.building_slot as usize)
                                    && b.category as u32 == live.category_id
                            })
                            .ok_or("Script camera live building is not presented")?;
                        view.camera_producer
                            .as_mut()
                            .ok_or("script camera producer absent")?
                            .event(
                                &mut state,
                                Event::Actor {
                                    selected: crate::selection::Hit {
                                        category,
                                        building: Some(building),
                                    },
                                    auto_rotate: view.settings_menu.gameplay.auto_rotate,
                                    origin: super::ActorOrigin::Tutorial,
                                },
                                Resolved::Actor(live),
                                &assets.selection,
                            )
                            .map(|_| None)
                    } else {
                        apply(
                            view.camera_producer
                                .as_mut()
                                .ok_or("script camera producer absent")?,
                            &mut state,
                            request,
                            &assets.selection,
                            assets.navigation.camera,
                        )
                    };
                    state.put(view);
                    if result.is_ok() && changes_view {
                        view.tutorial_start.script_applied();
                        view.keys = [false; 4];
                        view.taps = [false; 4];
                        view.drag = [0; 2];
                        view.mouse_buttons = [false; 2];
                        view.hovered = None;
                        view.title_state = None;
                        if let Some(locator) = &mut view.locator {
                            locator.dirty = true;
                        }
                    }
                    view.reframe_pending = true;

                    result
                })?;
                if service == crate::live_host::camera_bridge::Service::Idle {
                    break;
                }
            }
            Ok::<_, String>(())
        })();
        view.camera_script_inbox = Some(inbox);
        result?;
    }
    Ok(())
}

// The ordinary UI and the native endpoint feed the same original raw callbacks.
// Input gates affect controls only: 4e02d0 still eases passive/script poses.
pub(in crate::intro) fn input(
    input: super::super::CameraCallbackInput,
    enabled: bool,
    sensitivity: i32,
    invert_vertical: bool,
    low_height: bool,
) -> super::super::camera_live::owner::Input {
    use openmt2001::camera::primary::{FlightInput, Mode12Input, Mode13Input};
    super::super::camera_live::owner::Input {
        flight: FlightInput::default(),
        mode12: Mode12Input {
            build_visible: false,
            enable_translation: enabled,
            enable_keyboard: enabled,
            enable_rotation: enabled,
            enable_zoom: enabled,
            buttons: input.buttons,
            delta: input.drag,
            keys: input.keys,
            sensitivity,
            legacy_yaw: false,
            invert_vertical,
            low_height,
        },
        mode13: Mode13Input {
            district_keys: [false; 4],
            enable_translation: enabled,
            enable_keyboard: enabled,
            enable_zoom: enabled,
            buttons: input.buttons,
            delta: input.drag,
            keys: input.keys,
            sensitivity,
            legacy_yaw: false,
            invert_vertical,
            low_height,
        },
    }
}

pub(super) fn apply(
    producer: &mut super::Producer,
    view: &mut View,
    request: openmt2001::camera::script_api::Request,
    selection: &crate::selection::Assets,
    strategic: super::CameraSample,
) -> Result<Option<f64>, String> {
    use openmt2001::camera::script_api::Request;
    let event = match request {
        Request::Mode {
            mode: mode @ (3 | 6),
            ..
        } => Some(Event::ScriptKind(mode)),
        Request::Mode { mode: 12, target } => Some(Event::script_block(target, selection)?),
        Request::Mode { mode: 13, .. } | Request::Building(_) => {
            return Err("script selection camera mode requires an admitted target producer".into());
        }
        Request::Mode { mode: 11, target } => Some(Event::ScriptDistrict {
            center: selection.camera_district_center(target)?,
            district: target,
        }),
        Request::Mode { mode: 15, target } => Some(Event::ScriptOrbit {
            center: selection
                .camera_block_initialization(target, 0, 0)?
                .actor_translation,
        }),
        Request::Mode { .. } => return Ok(None),
        Request::View(mode) => Some(Event::ChooseView { mode, strategic }),
        _ => None,
    };
    if let Some(event) = event {
        producer.event(view, event, Resolved::Local, selection)?;
        Ok(None)
    } else {
        producer.script(request)
    }
}

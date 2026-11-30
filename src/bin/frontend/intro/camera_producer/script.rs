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
                    let mut state = View::read(view);
                    let result = apply(
                        view.camera_producer
                            .as_mut()
                            .ok_or("script camera producer absent")?,
                        &mut state,
                        request,
                        &assets.selection,
                        assets.navigation.camera,
                    );
                    state.put(view);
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
        Request::Mode { mode: 12 | 13, .. } => {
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

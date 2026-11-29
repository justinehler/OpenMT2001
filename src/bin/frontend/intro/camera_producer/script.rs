//! Script-only rendezvous for the ordinary presentation producer.
use super::{Event, Resolved, View};
use crate::intro::{Assets, Inspection};
use std::time::{Duration, Instant};

pub(in crate::intro) fn service(view: &mut Inspection, assets: &Assets) -> Result<(), String> {
    if let Some(mut inbox) = view.camera_script_inbox.take() {
        // Only local presentation operations run here. No FreshRequest
        // or SessionServices callback can reenter the waiting Lua VM.
        let result =
            (|| {
                let started = Instant::now();
                while started.elapsed() < Duration::from_millis(8) {
                    let service =
                        inbox.try_script(|request| {
                            use openmt2001::camera::script_api::Request;
                            if let Request::ActorPosition { actor, component } = request {
                                return view.auction.script_actor_position(actor, component);
                            }
                            let event =
                        match request {
                            Request::Mode {
                                mode: mode @ (3 | 6),
                                ..
                            } => Some(Event::ScriptKind(mode)),
                            Request::Mode { mode: 11 | 12 | 13 | 15, .. } => return Err(
                                "script selection camera mode requires an admitted target producer"
                                    .into(),
                            ),
                            Request::Mode { .. } => return Ok(None),
                            Request::View(mode) => Some(Event::ChooseView {
                                mode,
                                strategic: assets.navigation.camera,
                            }),
                            _ => None,
                        };
                            if let Some(event) = event {
                                let mut state = View::read(view);
                                view.camera_producer
                                    .as_mut()
                                    .ok_or("script camera producer absent")?
                                    .event(&mut state, event, Resolved::Local, &assets.selection)?;
                                state.put(view);
                                view.reframe_pending = true;
                                Ok(None)
                            } else {
                                view.camera_producer
                                    .as_mut()
                                    .ok_or("script camera producer absent")?
                                    .script(request)
                            }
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

//! UI-owned effects of 4ba1d0, consumed in Host publication order.
use super::{
    super::{Assets, Inspection},
    main_panel::ProcessTextAccess,
    navigation::{self, Group},
    owner::Owner,
    ui_graph,
};
use crate::live_host::camera_bridge::EndPresentation;

pub(super) fn present(
    view: &mut Inspection,
    assets: &mut Assets,
    owner: &mut Owner,
    step: EndPresentation,
) -> Result<(), String> {
    present_inner(view, assets, Some(owner), step)
}

/// Normal public gameplay publishes its ordered effects with Status; it does
/// not install the separate private camera-review endpoint.
pub(in crate::intro) fn legacy(
    view: &mut Inspection,
    assets: &mut Assets,
    step: EndPresentation,
    first: bool,
) -> Result<bool, String> {
    let frontend = step == EndPresentation::Frontend;
    if first {
        present_inner(view, assets, None, step)?;
    }
    if frontend {
        if view
            .music_admission
            .as_ref()
            .is_some_and(|gate| !gate.permits_attachment())
        {
            return Ok(false);
        }
        view.era_audio_player.frontend_music_ready()
    } else {
        Ok(true)
    }
}
fn present_inner(
    view: &mut Inspection,
    assets: &mut Assets,
    mut owner: Option<&mut Owner>,
    step: EndPresentation,
) -> Result<(), String> {
    match step {
        EndPresentation::StopFireworks => {
            view.gameplay_sound_player
                .apply(crate::gameplay_sound::Operation::StopResultFireworks)?;
            if let Some(result) = &mut view.result {
                result.fireworks = None;
                if let Some(index) = result.fireworks_draw.take() {
                    view.scene.draws[index].vertices.clear();
                }
            }
        }
        EndPresentation::HideScenes => {
            // 43c690 traverses the real normal group head->next. Reload links
            // after each callback rather than substituting a visibility vector.
            if view.ui_graph.is_some() {
                let owner = owner
                    .as_deref_mut()
                    .ok_or("Installed native graph requires its camera owner for End")?;
                let mut access = ProcessTextAccess {
                    view,
                    resources: &mut assets.ui_text,
                };
                let mut current = access
                    .view
                    .ui_graph
                    .as_ref()
                    .ok_or("End lost UI graph")?
                    .group(Group::Primary)
                    .links
                    .head;
                while let Some(id) = current {
                    if access
                        .view
                        .ui_graph
                        .as_ref()
                        .ok_or("End lost UI graph")?
                        .panel(id)?
                        .requested
                        != 0
                    {
                        ui_graph::set_visibility(&mut access, id, false, owner)?;
                    }
                    //43c719 also clears movement on an already-hidden
                    //independent panel, without calling its hide callback.
                    let panel = access
                        .view
                        .ui_graph
                        .as_mut()
                        .ok_or("End lost UI graph")?
                        .panel_mut(id)?;
                    if panel.independent != 0 {
                        panel.moving = 0;
                    }
                    current = access
                        .view
                        .ui_graph
                        .as_ref()
                        .ok_or("End lost UI graph")?
                        .group(Group::Primary)
                        .links
                        .next(id)?;
                }
            }
            view.prompts = crate::prompt::State::default();
        }
        EndPresentation::ResetTransport => {
            view.transport_audio_player
                .apply(crate::transport_audio::Operation::Reset);
            //4ad5f0/4af140 is the later broad backend reset;454e30 above
            //must release its own voices before this can stop other effects.
            view.gameplay_sound_player
                .apply(crate::gameplay_sound::Operation::Reset)?;
            view.era_audio_player
                .apply(crate::era_audio::Operation::Stop)?;
        }
        EndPresentation::Mode0 | EndPresentation::Mode4 => {
            // Use the same concrete group reset/input and panel consumers as
            // startup/restoration; setting only a final mode misses callbacks.
            if view.camera_navigation.is_some() {
                let owner = owner
                    .as_deref_mut()
                    .ok_or("Installed native modes require their camera owner for End")?;
                navigation::install_mode_command(
                    view,
                    &mut assets.ui_text,
                    owner,
                    if step == EndPresentation::Mode0 { 0 } else { 4 },
                )?;
            }
            // Public process graph/input consumers remain uninstalled (#982).
            // Keep that gap explicit rather than inventing group registrations.
        }
        EndPresentation::Frontend => {
            view.era_audio_player.start_frontend_music()?;
            let camera = if let Some(owner) = owner {
                let current = owner.current();
                owner.set_kind(15);
                openmt2001::flyby::CameraSample {
                    eye: current.eye.map(f32::from_bits),
                    target: current.target.map(f32::from_bits),
                    up: current.up.map(f32::from_bits),
                    vertical_fov: view.camera.vertical_fov,
                }
            } else {
                view.camera
            };
            assets.end_menu_camera = Some(camera);
            if let Some(result) = &mut view.result {
                result.music = None;
            }
        }
    }
    Ok(())
}

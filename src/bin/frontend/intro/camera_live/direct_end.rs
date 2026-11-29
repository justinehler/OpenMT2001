//! UI-owned effects of 4ba1d0, acknowledged in order by the live Host.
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
                navigation::install_mode_command(
                    view,
                    &mut assets.ui_text,
                    owner,
                    if step == EndPresentation::Mode0 { 0 } else { 4 },
                )?;
            }
            // The legacy presenter has no installed native group owner. Its
            // remaining interface dispatch is retired by the Host; do not
            // invent group registrations just to replay native callbacks.
        }
        EndPresentation::Frontend => {
            view.era_audio_player.start_frontend_music()?;
            let current = owner.current();
            owner.set_kind(15);
            assets.end_menu_camera = Some(openmt2001::flyby::CameraSample {
                eye: current.eye.map(f32::from_bits),
                target: current.target.map(f32::from_bits),
                up: current.up.map(f32::from_bits),
                vertical_fov: view.camera.vertical_fov,
            });
            if let Some(result) = &mut view.result {
                result.music = None;
            }
        }
    }
    Ok(())
}

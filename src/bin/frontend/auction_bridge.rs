//! Renderer side of the original auction scene boundary. The request protocol
//! lives in `openmt2001::render_requests::auction`.
use std::sync::mpsc;

pub use openmt2001::render_requests::auction::{ActorEvent, Operation, Request, request};

#[derive(Default)]
pub struct View {
    pub scene: Option<(openmt2001::render::PreparedScene, bool)>,
    actors: Option<ActorView>,
    cues: Vec<crate::auction_scene::ActorCue>,
    /// Original93b008; normal mode2 startup initializes0.
    transition: u32,
    saved_transition: Option<u32>,
    pub spotlights: Option<openmt2001::render::PreparedScene>,
    spotlight_key: Vec<openmt2001::auction_spotlights::Spotlight>,
    world_size: Option<[f32; 2]>,
    camera: Option<openmt2001::flyby::CameraSample>,
    podium_x: Option<u32>,
}
struct ActorView {
    assets: crate::auction_scene::Assets,
    state: crate::auction_scene::Actors,
    events: mpsc::Receiver<ActorEvent>,
}
impl View {
    pub fn update_participants(
        &mut self,
        renderer: &openmt2001::render::Renderer,
        participants: &[openmt2001::auction_labels::Participant],
    ) -> Result<(), String> {
        if let Some(actors) = &mut self.actors
            && crate::auction_scene::update_seated(&mut actors.state.poses, participants)?
        {
            let scene = &mut self.scene.as_mut().ok_or("Auction actor scene missing")?.0;
            actors.assets.refresh(
                renderer,
                &actors.state.poses,
                scene,
                self.world_size.unwrap_or([1280., 960.]),
                self.camera
                    .unwrap_or_else(crate::auction_scene::initial_camera),
                self.podium_x,
            )?;
        }
        Ok(())
    }

    /// 4d9fa0 indexes the current auction descriptor array directly. This is
    /// the scene row index, not participant or character-number translation.
    pub fn script_actor_position(
        &self,
        actor: i32,
        component: usize,
    ) -> Result<Option<f64>, String> {
        let Some(actors) = &self.actors else {
            return Ok(None);
        };
        let actor = usize::try_from(actor).map_err(|_| "negative auction actor index")?;
        let state = &actors.state;
        let pose = state
            .poses
            .get(actor)
            .ok_or("auction actor descriptor index outside scene")?;
        Ok(Some(f64::from(
            *pose
                .position
                .get(component)
                .ok_or("invalid actor coordinate")?,
        )))
    }
    /// Reframe the room at the same aspect as the city and participant labels.
    pub fn reframe(
        &mut self,
        renderer: &openmt2001::render::Renderer,
        size: [f32; 2],
        camera: openmt2001::flyby::CameraSample,
    ) -> Result<(), String> {
        if self.world_size == Some(size)
            && self.camera.is_some_and(|old| {
                old.eye == camera.eye
                    && old.target == camera.target
                    && old.up == camera.up
                    && old.vertical_fov == camera.vertical_fov
            })
        {
            return Ok(());
        }
        if let Some(actors) = &self.actors {
            let scene = &mut self.scene.as_mut().ok_or("Auction actor scene missing")?.0;
            actors.assets.refresh(
                renderer,
                &actors.state.poses,
                scene,
                size,
                camera,
                self.podium_x,
            )?;
        }
        self.world_size = Some(size);
        self.camera = Some(camera);
        // Rebuild the spotlight camera too, even if the light list is unchanged.
        self.spotlight_key.clear();
        self.spotlights = None;
        Ok(())
    }
    pub fn update_markers(
        &mut self,
        renderer: &openmt2001::render::Renderer,
        podium_x: Option<u32>,
    ) -> Result<(), String> {
        if self.podium_x == podium_x {
            return Ok(());
        }
        if let Some(actors) = &self.actors {
            let scene = &mut self.scene.as_mut().ok_or("Auction marker scene missing")?.0;
            actors.assets.refresh(
                renderer,
                &actors.state.poses,
                scene,
                self.world_size.unwrap_or([1280., 960.]),
                self.camera
                    .unwrap_or_else(crate::auction_scene::initial_camera),
                podium_x,
            )?;
        }
        self.podium_x = podium_x;
        Ok(())
    }

    pub fn update_spotlights(
        &mut self,
        renderer: &openmt2001::render::Renderer,
        lights: &[openmt2001::auction_spotlights::Spotlight],
    ) -> Result<(), String> {
        if self.spotlight_key == lights {
            return Ok(());
        }
        let Some(actors) = &self.actors else {
            return Ok(());
        };
        if lights.is_empty() {
            self.spotlights = None;
        } else {
            let draw = crate::auction_scene::spotlight_draw(&actors.state.poses, lights)?;
            let camera = crate::auction_scene::Assets::camera_matrix_for_pose(
                self.camera
                    .unwrap_or_else(crate::auction_scene::initial_camera),
                self.world_size.unwrap_or([1280., 960.]),
            )?;
            if let Some(scene) = &mut self.spotlights {
                renderer.update_dynamic_surface(scene, 0, &draw.borrowed(), camera, None)?;
            } else {
                self.spotlights = Some(renderer.prepare(&[draw.borrowed()], camera, None)?);
            }
        }
        self.spotlight_key = lights.to_vec();
        Ok(())
    }
    /// Drain the worker's producer stream in order. A draw refresh follows all
    /// frame advances in this UI pass, while cues retain their callback order.
    pub fn service_actors(
        &mut self,
        renderer: &openmt2001::render::Renderer,
    ) -> Result<(), String> {
        let Some(actors) = &mut self.actors else {
            return Ok(());
        };
        let events = actors.events.try_iter().collect::<Vec<_>>();
        let mut changed = false;
        for event in events {
            match event {
                ActorEvent::Effect { participant, kind } => {
                    actors.state.effect(participant, kind)?
                }
                ActorEvent::WithdrawNotice(participant) => {
                    self.cues.push(actors.state.withdraw(participant)?);
                }
                ActorEvent::BidVoiceGate(suppressed) => {
                    actors.state.set_bid_voice_suppressed(suppressed)
                }
                ActorEvent::Advance => {
                    self.cues.extend(actors.state.advance());
                    changed = true;
                }
            }
        }
        if changed {
            let scene = &mut self.scene.as_mut().ok_or("Auction actor scene missing")?.0;
            actors.assets.refresh(
                renderer,
                &actors.state.poses,
                scene,
                self.world_size.unwrap_or([1280., 960.]),
                self.camera
                    .unwrap_or_else(crate::auction_scene::initial_camera),
                self.podium_x,
            )?;
        }
        Ok(())
    }

    pub fn take_cues(&mut self) -> Vec<crate::auction_scene::ActorCue> {
        std::mem::take(&mut self.cues)
    }

    pub fn present(
        &mut self,
        operation: Operation,
        renderer: &openmt2001::render::Renderer,
        source: (&[u8], &[u8], &[u8]),
        interface_mode: u32,
    ) -> Result<u32, String> {
        match operation {
            Operation::Prepare {
                characters,
                actor_events,
            } => {
                if self.scene.is_some() {
                    return Err("Auction renderer already owns an active scene".into());
                }
                let (exe, directory, archive) = source;
                let image = openmt2001::pe::PeImage::parse(exe)?;
                let index =
                    openmt2001::archive::ArchiveIndex::parse(directory, archive.len() as u64)
                        .map_err(|e| e.to_string())?;
                let assets = crate::auction_scene::Assets::load(&image, &index, archive)?;
                let state =
                    crate::auction_scene::Actors::from_original(&image, &assets, &characters)?;
                self.scene = Some((assets.prepare(renderer, &characters)?, false));
                self.world_size = None;
                self.podium_x = None;
                self.actors = Some(ActorView {
                    assets,
                    state,
                    events: actor_events,
                });
                self.cues.clear();
                Ok(interface_mode)
            }
            Operation::Activate => {
                let scene = self
                    .scene
                    .as_mut()
                    .ok_or("Auction scene was not prepared")?;
                if self.saved_transition.is_some() {
                    return Err("Auction camera is already active".into());
                }
                scene.1 = true;
                let previous = std::mem::replace(&mut self.transition, 1);
                self.saved_transition = Some(previous);
                Ok(previous)
            }
            Operation::Restore => {
                let previous = self
                    .saved_transition
                    .take()
                    .ok_or("Auction restore has no retained camera state")?;
                self.scene
                    .take()
                    .ok_or("Auction restore has no retained scene")?;
                self.actors = None;
                self.podium_x = None;
                self.spotlights = None;
                self.spotlight_key.clear();
                self.cues.clear();
                self.transition = previous;
                Ok(0)
            }
        }
    }
}

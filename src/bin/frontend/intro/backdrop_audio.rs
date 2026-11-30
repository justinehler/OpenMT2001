//! The opening starts a city sound owner before intro music (4b18f8,
//! 4ba139, 4ad5c0). It has no playable Inspection, but 4afbf0 still services
//! road, block and coast beds. Camera-sequence crowd/construction stay absent.
use super::*;
use crate::transport_audio::{Operation, Player, block_audio::Snapshot};

#[derive(Default)]
pub(super) struct Backdrop {
    player: Option<Player>,
    previous_tick: u32,
    presentation_tick: u32,
}
impl Backdrop {
    pub(super) fn service(
        &mut self,
        assets: &Assets,
        process: Option<&process_frontend::Owner>,
        camera: CameraSample,
        tick: u32,
        effects: u8,
    ) {
        if process.is_some_and(|process| !process.borrow().city_audio_enabled()) {
            self.stop();
            return;
        }
        let player = self.player.get_or_insert_with(|| {
            let mut player = Player::new(assets.transport_audio.clone());
            if let Some(process) = process {
                player.bind_audio(process.borrow().audio.clone());
            } else {
                player.set_level(effects);
            }
            player
        });
        let mut centers = [None; 52];
        for block in &assets.selection.blocks {
            centers[block.id] = Some(block.center);
        }
        // Camera presentation restarts its local clock when it enters the
        // menu. Audio's elapsed-tick clock must not wrap at that boundary.
        let audio_tick = self
            .previous_tick
            .wrapping_add(tick.saturating_sub(self.presentation_tick));
        self.presentation_tick = tick;
        service(
            player,
            camera,
            Snapshot {
                centers,
                camera: camera.eye,
                hour: assets.scene.daylight_time().map_or(12, |time| time.0),
                tick: audio_tick,
                previous_tick: self.previous_tick,
                initial_random_state: assets.backdrop_random_state,
            },
        );
        self.previous_tick = audio_tick;
    }
    pub(super) fn stop(&mut self) {
        if let Some(mut player) = self.player.take() {
            // Retire before a playable city's players attach to the shared
            // effect owner. Playback handles cannot outlive the backdrop.
            player.apply(Operation::Reset);
        }
        self.previous_tick = 0;
        self.presentation_tick = 0;
    }
}
impl Drop for Backdrop {
    fn drop(&mut self) {
        self.stop();
    }
}

fn service(player: &mut Player, camera: CameraSample, mut blocks: Snapshot) {
    player.set_listener(camera.eye, camera.target);
    // 4af860 creates a level-20 road bed even with no road vehicles.
    // Distance 101 marks all three nearest-vehicle slots unavailable.
    player.apply(Operation::RoadProximity {
        reciprocal_sum: 0.,
        nearest: [[101f32.to_bits(), 0, 0]; 3],
    });
    blocks.camera = camera.eye;
    player.apply(Operation::Blocks(Box::new(blocks)));
    player.apply(Operation::Coast {
        camera_z: camera.eye[2],
    });
    player.service_frame(camera.eye);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn window(output: &mut rodio::mixer::MixerSource, expected: f32) {
        let samples: Vec<_> = output.by_ref().take(8192).collect();
        assert!(
            samples[4096..]
                .iter()
                .all(|sample| (*sample - expected).abs() < 1e-6)
        );
    }
    #[test]
    fn backdrop_services_an_eligible_factory_without_creating_sequence_suppressed_beds() {
        let (mut player, audio, mut output) = crate::transport_audio::test_owner();
        let camera = CameraSample {
            eye: [0., 40., 0.],
            target: [0., 0., 1.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        let mut centers = [Some([10000., 10000.]); 52];
        centers[2] = Some([0., 0.]);
        service(
            &mut player,
            camera,
            Snapshot {
                centers,
                camera: camera.eye,
                hour: 12,
                tick: 1,
                previous_tick: 0,
                initial_random_state: 1,
            },
        );
        assert!(
            player.block_sinks[2]
                .as_ref()
                .is_some_and(|sink| !sink.empty())
        );
        window(
            &mut output,
            0.5 * (audio.source_gain(20) + audio.source_gain(99)),
        );
        assert!(player.resident_crowd.is_none());
        assert!(player.construction.iter().all(Option::is_none));
    }
    #[test]
    fn backdrop_without_inspection_plays_road_and_coast_then_retires_before_city_attachment() {
        let (player, audio, mut output) = crate::transport_audio::test_owner();
        audio.set_effects(83);
        let mut backdrop = Backdrop {
            player: Some(player),
            previous_tick: 0,
            presentation_tick: 0,
        };
        let mut camera = CameraSample {
            eye: [0., 1000., 0.],
            target: [0., 0., 0.],
            up: [0., 1., 0.],
            vertical_fov: 60.,
        };
        let blocks = Snapshot {
            centers: [Some([10000., 10000.]); 52],
            camera: camera.eye,
            hour: 12,
            tick: 0,
            previous_tick: 0,
            initial_random_state: 0,
        };
        let player = backdrop.player.as_mut().unwrap();
        service(player, camera, blocks);
        window(&mut output, 0.5 * audio.source_gain(20));
        camera.eye[2] = -300.;
        service(player, camera, blocks);
        window(
            &mut output,
            0.5 * (audio.source_gain(20) + audio.source_gain(80)),
        );
        assert!(player.resident_crowd.is_none());
        assert!(player.construction.iter().all(Option::is_none));
        backdrop.stop();
        window(&mut output, 0.);
        assert!(backdrop.player.is_none());
    }
}

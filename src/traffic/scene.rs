//! Retained non-road transport state shared by hourly and frame dispatch.
use super::{
    HourlyEffects, HourlyInputs, RouteGeometry, RouteSound,
    models::{self, Models},
};

pub struct Scene {
    pub hourly: HourlyEffects,
    pub aircraft: [[u8; 304]; 8],
    pub trains: [[u8; 60]; 10],
    pub train_motion: Option<crate::game_data::transport::TrainMotion>,
    pub environment: Environment,
    /// The per-process one-shot flag at0539d4c: while set, the next frame
    /// creates the four marina boats in effect rows 0..3 and clears it. Only
    /// the frontend backdrop city ever sees it set; games start with it clear.
    pub first_frame: bool,
}
#[derive(Default)]
pub struct Environment {
    pub crane_position: [f32; 3],
    pub ship_position: [f32; 3],
    pub frame: u32,
    pub sequence_tick: u32,
    pub sequence_active: u8,
    pub frozen: u8,
    pub rope: Rope,
}
/// The crane rope's live geometry. Original 44e8c0 rescales the rope mesh's
/// vertices in place every drawn frame, so the scaled positions and the stored
/// length at0539d48 carry over from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Rope {
    /// Rope length the vertices are currently scaled to. The original word
    /// starts at -1, so the first frame flips the upward unit-length rope mesh
    /// to hang down from its locator.
    pub length: f32,
    /// Mesh-space positions (stored Z) of the rope's vertices; empty until the
    /// first crane frame copies them from the registered mesh.
    pub positions: Vec<[f32; 3]>,
}
impl Rope {
    /// Original44e8c0 rope update: scale every vertex's Y by the new length
    /// over the stored one (one f32 ratio, each product stored to f32), then
    /// store the new length.
    pub fn rescale(&mut self, length: f64) {
        let ratio = (length / f64::from(self.length)) as f32;
        for position in &mut self.positions {
            position[1] = (f64::from(ratio) * f64::from(position[1])) as f32;
        }
        self.length = length as f32;
    }
    /// The 116-byte bounds definition of the rope's current positions, as
    /// 4eb0d0's rebuild leaves it for the next frame's bind.
    pub fn definition(&self) -> Result<[u8; 116], String> {
        let samples: Vec<u8> = self
            .positions
            .iter()
            .flatten()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        crate::mesh::model_definition(&samples)
    }
}
/// Original 44e8c0's rope length: the distance between the hook and rope
/// locator translations, in x87 precision before the f32 store.
pub fn rope_length(hook: [f32; 3], rope: [f32; 3]) -> f64 {
    let [x, y, z] = std::array::from_fn(|i| f64::from(rope[i]) - f64::from(hook[i]));
    ((x * x + y * y) + z * z).sqrt()
}
#[derive(Clone, Copy, Debug)]
pub enum EnvironmentCall {
    Ship(u32),
    Cue(u32),
    Refresh,
}
#[derive(Clone, Copy, Debug)]
pub enum LogicEvent {
    Environment {
        call: EnvironmentCall,
        position: [f32; 3],
    },
    Sound(RouteSound),
}
impl Scene {
    /// Original0044f0b0 frame order. Submissions carry original auxiliary
    /// bytes; the host can render them without owning their lifecycle.
    pub fn advance_frame(
        &mut self,
        tick: u32,
        models: &Models<'_>,
        prior: [u8; 284],
        mut submit: impl FnMut(&mut [u8; 284]) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.first_frame {
            for index in 0..4 {
                let slot = self.hourly.effects[..8]
                    .iter()
                    .position(|row| super::word(row, 0) == 0)
                    .unwrap_or(8);
                let row = &mut self.hourly.effects[slot];
                super::put(row, 0, 2);
                super::put(row, 4, 0x688db0 + index * 16);
                super::put(row, 8, 0x687790 + index * 16);
                super::put(row, 12, 0);
                super::put(row, 16, tick.wrapping_sub(1));
            }
            self.first_frame = false;
        }
        for index in 0..8 {
            if super::word(&self.aircraft[index], 0) != 0 {
                self.aircraft_frame(index, tick, models, &mut submit)?;
            }
        }
        for row in &self.trains {
            if self.train_motion.is_none() || super::word(row, 0) == 0 {
                continue;
            }
            let mut auxiliary = prior;
            crate::resident::initialize_auxiliary(&mut auxiliary);
            models.bind(
                0x688880_u32.wrapping_add(super::word(row, 4).wrapping_mul(16)),
                &mut auxiliary,
            )?;
            let mut matrix = models.locator_matrix(
                0x6860e8_u32.wrapping_add(super::word(row, 8).wrapping_mul(16)),
                1,
            )?;
            matrix[9..].copy_from_slice(&[
                f32::from_bits(super::word(row, 0x18)),
                f32::from_bits(super::word(row, 0x1c)),
                -f32::from_bits(super::word(row, 0x20)),
            ]);
            for (i, value) in matrix.iter().enumerate() {
                super::put(&mut auxiliary, 0xbc + i * 4, value.to_bits());
            }
            auxiliary[0xb8] &= !8;
            submit(&mut auxiliary)?;
        }
        for row in &self.hourly.effects[..8] {
            if super::word(row, 0) == 0 {
                continue;
            }
            let mut auxiliary = prior;
            crate::resident::initialize_auxiliary(&mut auxiliary);
            models.bind(super::word(row, 4), &mut auxiliary)?;
            let matrix = models.locator_matrix(super::word(row, 8), self.environment.frame)?;
            for (i, value) in matrix.iter().enumerate() {
                super::put(&mut auxiliary, 0xbc + i * 4, value.to_bits());
            }
            auxiliary[0xb8] &= !8;
            submit(&mut auxiliary)?;
        }
        // The final44e0b0 loop is an original bare RET.
        Ok(())
    }
    /// Original0044e8c0, which4b3870 runs after the44f0b0 transport pass in
    /// every normal city frame. One descriptor is reused for every part: the
    /// crane base at the city origin, then the arm, hook, cargo and rope, each
    /// placed by its locator at the current crane-sequence tick. The cargo
    /// (crate, elephant or shark by the noon roll) is drawn only while the
    /// crane sequence runs.
    pub fn crane_frame(
        &mut self,
        models: &Models<'_>,
        prior: [u8; 284],
        mut submit: impl FnMut(&mut [u8; 284]) -> Result<(), String>,
    ) -> Result<(), String> {
        if !models.crane_available() {
            return Ok(());
        }
        if self.hourly.models.is_none() {
            return Ok(());
        }
        let tick = self.environment.sequence_tick;
        let mut auxiliary = prior;
        crate::resident::initialize_auxiliary(&mut auxiliary);
        // 4df9c0 leaves flag bit 3 set and the pose at zero position, zero
        // angles and unit scale, so4e0b50 rebuilds the identity matrix that
        // 4df9c0 also stored: the base mesh is placed in city coordinates.
        models.bind(models::CRANE_BASE, &mut auxiliary)?;
        auxiliary[0xb8] &= !8;
        submit(&mut auxiliary)?;
        let place = |auxiliary: &mut [u8; 284], locator: u32| -> Result<[f32; 3], String> {
            let matrix = models.locator_matrix(locator, tick)?;
            for (i, value) in matrix.iter().enumerate() {
                super::put(auxiliary, 0xbc + i * 4, value.to_bits());
            }
            Ok([matrix[9], matrix[10], matrix[11]])
        };
        place(&mut auxiliary, models::CRANE_ARM_LOCATOR)?;
        models.bind(models::CRANE_ARM, &mut auxiliary)?;
        submit(&mut auxiliary)?;
        let hook = place(&mut auxiliary, models::CRANE_HOOK_LOCATOR)?;
        models.bind(models::CRANE_HOOK, &mut auxiliary)?;
        submit(&mut auxiliary)?;
        place(&mut auxiliary, models::CRANE_CARGO_LOCATOR)?;
        models.bind(crane_cargo(self.hourly.variant), &mut auxiliary)?;
        if self.environment.sequence_active == 1 {
            submit(&mut auxiliary)?;
        }
        let rope = place(&mut auxiliary, models::CRANE_ROPE_LOCATOR)?;
        let state = &mut self.environment.rope;
        if state.positions.is_empty() {
            state.positions = models.mesh(models::CRANE_ROPE)?.positions(0)?;
        }
        // 4dfa40 copies the bounds that the previous frame's 4eb0d0 rebuild
        // left, before this frame's rescale.
        let definition = state.definition()?;
        crate::resident::bind_auxiliary_model(&mut auxiliary, models::CRANE_ROPE, &definition);
        state.rescale(rope_length(hook, rope));
        submit(&mut auxiliary)
    }
    pub fn advance_logic(
        &mut self,
        _image: &crate::pe::PeImage<'_>,
        models: &Models<'_>,
        tick: u32,
        camera: [f32; 3],
        mut host: impl FnMut(LogicEvent) -> Result<(), String>,
    ) -> Result<(), String> {
        self.environment_tick(tick, models, |call, scene| {
            let position = match call {
                EnvironmentCall::Ship(_) => scene.environment.ship_position,
                EnvironmentCall::Cue(_) | EnvironmentCall::Refresh => {
                    scene.environment.crane_position
                }
            };
            host(LogicEvent::Environment { call, position })
        })?;
        let constants = self.train_motion.map(|v| super::train_motion::Constants {
            speed_scale: v.speed_scale,
            step: v.step,
            zero: v.zero,
            max_distance: v.max_distance,
            origin: camera,
        });
        for (index, row) in self.trains.iter_mut().enumerate() {
            let Some(constants) = constants else {
                super::put(row, 0, 0);
                continue;
            };
            if super::word(row, 0) != 0 {
                super::train_motion::advance(
                    index,
                    row,
                    constants,
                    &mut super::train_motion::Callbacks {
                        audio: &mut |call, _| {
                            host(LogicEvent::Sound(RouteSound {
                                id: call.kind,
                                distance: f32::from_bits(call.arguments[1]),
                                arguments: [0; 2],
                            }))
                        },
                    },
                )?;
            }
        }
        self.proximity_sounds(&mut { tick }, &mut { camera }, |call, _, _, _| {
            host(LogicEvent::Sound(call))
        })
    }
    /// Original0044ec50 environment prefix, preceding train motion/audio.
    pub fn environment_tick(
        &mut self,
        tick: u32,
        models: &Models<'_>,
        mut callback: impl FnMut(EnvironmentCall, &mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.hourly.models.is_none() {
            return Ok(());
        }
        let crane_position = models.crane_position().ok();
        if let Some(position) = crane_position {
            self.environment.crane_position = position;
        } else {
            // A restored crane sequence must not freeze the remaining ship
            // animation when the optional crane resources are unavailable.
            self.environment.sequence_active = 0;
            self.environment.frozen = 0;
        }
        if super::word(&self.hourly.effects[0], 12) == 1 {
            if self.environment.frozen == 0 && super::word(&self.hourly.effects[0], 0) != 0 {
                self.environment.frame = self.environment.frame.wrapping_add(1);
            }
            if super::word(&self.hourly.effects[0], 0) != 0 {
                let mesh = models.mesh(super::word(&self.hourly.effects[0], 8))?;
                if self.environment.frame as i32 >= mesh.frames as i32 {
                    super::put(&mut self.hourly.effects[0], 0, 0);
                    super::put(&mut self.hourly.effects[0], 16, tick.wrapping_sub(1));
                    self.environment.frame = 1;
                }
                let point = mesh
                    .positions(self.environment.frame as usize)?
                    .first()
                    .copied()
                    .ok_or("ship locator has no vertices")?;
                self.environment.ship_position = [point[0], point[1], -point[2]];
                callback(EnvironmentCall::Ship(self.hourly.model_choice), self)?;
            }
        }
        // Sequence timing needs the base position, not the crane's optional
        // draw meshes. Keep it independent of presentation availability.
        if crane_position.is_none() {
            return Ok(());
        }
        self.advance_crane_sequence(callback)
    }

    fn advance_crane_sequence(
        &mut self,
        mut callback: impl FnMut(EnvironmentCall, &mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.environment.sequence_active == 1 {
            self.environment.sequence_tick = self.environment.sequence_tick.wrapping_add(1);
            // Native comparisons reload this global after each audio call.
            for step in crate::gameplay_values::transport::HARBOUR_SOUND_CUE_TIMELINE {
                if self.environment.sequence_tick == step.tick {
                    for cue in step.cues.into_iter().flatten() {
                        callback(EnvironmentCall::Cue(cue), self)?;
                    }
                }
            }
            callback(EnvironmentCall::Refresh, self)?;
        }
        if self.environment.sequence_tick as i32 >= 1790 && self.environment.frozen == 1 {
            self.environment.sequence_active = 0;
            self.environment.frozen = 0;
            self.environment.sequence_tick = 1;
            callback(EnvironmentCall::Cue(32), self)?;
            callback(EnvironmentCall::Cue(28), self)?;
            callback(EnvironmentCall::Refresh, self)?;
        } else if self.hourly.model_choice == 1
            && self.environment.frame == 1500
            && self.environment.sequence_active == 0
        {
            self.environment.sequence_active = 1;
            self.environment.frozen = 1;
            callback(EnvironmentCall::Cue(27), self)?;
            callback(EnvironmentCall::Refresh, self)?;
        }
        Ok(())
    }
    /// Original0044e000 frame consumer. The host receives the actual auxiliary
    /// for4e0d00 submission; lifetime/pose changes remain in the shared state.
    pub fn aircraft_frame(
        &mut self,
        index: usize,
        tick: u32,
        models: &Models<'_>,
        mut submit: impl FnMut(&mut [u8; 284]) -> Result<(), String>,
    ) -> Result<(), String> {
        let row = self
            .aircraft
            .get_mut(index)
            .ok_or("aircraft index outside pool")?;
        let elapsed = tick.wrapping_sub(super::word(row, 16));
        let reference = 0x685cc8_u32.wrapping_add(super::word(row, 8).wrapping_mul(16));
        let matrix = models.locator_matrix(reference, elapsed)?;
        let frames = models.mesh(reference)?.frames;
        let auxiliary: &mut [u8; 284] = (&mut row[20..]).try_into().unwrap();
        for (i, value) in matrix.into_iter().enumerate() {
            super::put(auxiliary, 0xbc + i * 4, value.to_bits());
        }
        for axis in 0..3 {
            super::put(auxiliary, 4 + axis * 4, matrix[9 + axis].to_bits());
        }
        if (elapsed as i32) >= frames as i32 {
            super::put(row, 0, 0);
        } else {
            auxiliary[0xb8] &= !8;
            submit(auxiliary)?;
        }
        Ok(())
    }
    /// Fresh transport state after0044bac0 startup, for a started or loaded
    /// game. The four marina boats belong to the frontend backdrop city: the
    /// one-shot flag at0539d4c that lets44f0b0 create them is consumed by the
    /// frontend's first city render and nothing re-arms it, so a game's effect
    /// bank starts empty and the noon ship takes row 0.
    pub fn fresh(image: &crate::pe::PeImage<'_>, random: [u32; 3]) -> Result<Self, String> {
        let data = image.game_data()?;
        let defaults = data.get(crate::game_data::transport::AMBIENT_DEFAULTS).ok();
        let models = defaults.map(|v| v.ships.map(models::ship_reference));
        let mut state = Self {
            hourly: HourlyEffects {
                tier: 0,
                random,
                model_choice: 0,
                variant: 0,
                auxiliaries: [[0; 300]; 2],
                effects: [[0; 20]; 9],
                models,
            },
            aircraft: [[0; 304]; 8],
            trains: [[0; 60]; 10],
            train_motion: data
                .get(crate::game_data::transport::TRAIN_MOTION)
                .ok()
                .copied(),
            environment: Environment {
                crane_position: [0.; 3],
                ship_position: [0.; 3],
                // 0044bbdd starts transport at frame one. Locator frame zero
                // is a reference pose at the city origin, not a water position.
                frame: 1,
                sequence_tick: defaults.map_or(0, |v| v.sequence_tick),
                sequence_active: 0,
                frozen: 0,
                rope: Rope {
                    length: defaults.map_or(0., |v| v.rope_length),
                    positions: Vec::new(),
                },
            },
            first_frame: false,
        };
        // CRT0044df30 constructs every embedded auxiliary through4df9b0,
        // which delegates to the shared4df9c0 initializer before gameplay.
        for row in &mut state.aircraft {
            crate::resident::initialize_auxiliary((&mut row[20..]).try_into().unwrap());
        }
        for row in &mut state.hourly.auxiliaries {
            crate::resident::initialize_auxiliary((&mut row[16..]).try_into().unwrap());
        }
        Ok(state)
    }
    /// Loading a save clears every effect row and restarts the shared ship
    /// frame at one, so a ship that was mid-route when the game was saved does
    /// not come back. The boat flag stays consumed for the rest of the process.
    pub fn clear_effects_for_load(&mut self) {
        self.hourly.effects = [[0; 20]; 9];
        self.environment.frame = 1;
        self.first_frame = false;
    }
    /// Compose the original hourly scheduler with actual retained pools,
    /// locator geometry and model definitions. Audio submission remains host I/O.
    pub fn advance_hour(
        &mut self,
        inputs: &mut HourlyInputs,
        models: &Models<'_>,
        routes: &[RouteGeometry; 8],
        camera: [f32; 3],
        mut sound: impl FnMut(RouteSound, &mut [[u8; 60]; 10]) -> Result<(), String>,
    ) -> Result<(), String> {
        let train_available = self.train_motion.is_some();
        self.hourly.advance_with_secondary(
            &mut self.aircraft,
            inputs,
            |reference, auxiliary, _| models.bind(reference, auxiliary),
            |tier, route, _, inputs| {
                if !train_available {
                    return Ok(());
                }
                super::spawn_route(
                    &mut self.trains,
                    tier,
                    route,
                    inputs.tick,
                    |index| {
                        routes
                            .get(index as usize)
                            .copied()
                            .ok_or_else(|| "transport route outside table".into())
                    },
                    camera,
                    &mut sound,
                )?;
                Ok(())
            },
        )
    }
}

/// Cargo registration drawn by44e8c0: 0x6899c0 + cargo * 16, with the cargo
/// (0 crate, 1 elephant, 2 shark) rolled with the noon ship by44f2a0.
pub fn crane_cargo(cargo: u32) -> u32 {
    models::CRANE_CARGO.wrapping_add(cargo.wrapping_mul(16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harbour_sequence_cues_match_gameplay_values() {
        use crate::gameplay_values::transport::HARBOUR_SOUND_CUE_TIMELINE;
        let mut scene = Scene {
            hourly: HourlyEffects {
                tier: 0,
                random: [0; 3],
                model_choice: 0,
                variant: 0,
                auxiliaries: [[0; 300]; 2],
                effects: [[0; 20]; 9],
                models: Some([0; 4]),
            },
            aircraft: [[0; 304]; 8],
            trains: [[0; 60]; 10],
            train_motion: None,
            environment: Environment::default(),
            first_frame: false,
        };
        scene.environment.sequence_active = 1;
        for step in HARBOUR_SOUND_CUE_TIMELINE {
            scene.environment.sequence_tick = step.tick - 1;
            let mut cues = Vec::new();
            scene
                .advance_crane_sequence(|call, _| {
                    if let EnvironmentCall::Cue(cue) = call {
                        cues.push(cue);
                    }
                    Ok(())
                })
                .unwrap();
            let expected: Vec<u32> = step.cues.into_iter().flatten().collect();
            assert_eq!(cues, expected, "tick {}", step.tick);
        }
    }
}

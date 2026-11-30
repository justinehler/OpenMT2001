//! Harbour crane frame pass 44e8c0 over synthetic meshes.
use super::{
    HourlyEffects,
    models::{self, Models},
    scene::{self, Environment, Rope, Scene},
};
use crate::mesh::CachedMesh;

/// A part-less cached mesh holding the given frames of stored XYZ positions.
fn mesh_bytes(frames: &[Vec<[f32; 3]>]) -> Vec<u8> {
    let vertices = frames[0].len();
    let mut bytes = vec![0; 164];
    bytes[0..2].copy_from_slice(&(vertices as u16).to_le_bytes());
    bytes[4..6].copy_from_slice(&(frames.len() as u16).to_le_bytes());
    for frame in frames {
        assert_eq!(frame.len(), vertices);
        for value in frame.iter().flatten() {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes.extend(vec![0; vertices * (8 + 12)]);
    bytes
}

/// Four-point locator frames: an origin plus three axis points, each frame
/// moved and rotated differently so that every part gets a distinct pose.
fn locator(seed: f32) -> Vec<u8> {
    let frames: Vec<_> = (0..4)
        .map(|frame| {
            let f = frame as f32;
            let origin = [seed + f, 10. * seed + seed * f, -3. * f];
            vec![
                origin,
                [origin[0] + 1., origin[1] + 0.5 * f, origin[2]],
                [origin[0], origin[1] + 1., origin[2] + 0.25],
                [origin[0] - 0.125 * f, origin[1], origin[2] + 1.],
            ]
        })
        .collect();
    mesh_bytes(&frames)
}

const ROPE: [[f32; 3]; 3] = [
    [0.1, 0.0217331, 0.],
    [-0.1, 1.021733, 0.1],
    [0.1, 0.5, -0.1],
];

struct Fixture {
    meshes: Vec<(u32, Vec<u8>)>,
}

impl Fixture {
    fn new() -> Self {
        let point = |x: f32| mesh_bytes(&[vec![[x, 2. * x, 3. * x]]]);
        Self {
            meshes: vec![
                (models::CRANE_BASE, point(1.)),
                (models::CRANE_ARM, point(2.)),
                (models::CRANE_HOOK, point(3.)),
                (models::CRANE_CARGO, point(4.)),
                (models::CRANE_CARGO + 0x10, point(5.)),
                (models::CRANE_CARGO + 0x20, point(6.)),
                (models::CRANE_ROPE, mesh_bytes(&[ROPE.to_vec()])),
                (models::CRANE_ARM_LOCATOR, locator(1.)),
                (models::CRANE_CARGO_LOCATOR, locator(2.)),
                (models::CRANE_HOOK_LOCATOR, locator(3.)),
                (models::CRANE_ROPE_LOCATOR, locator(4.)),
            ],
        }
    }

    fn models(&self) -> Models<'_> {
        Models::from_fixture_entries(
            self.meshes
                .iter()
                .map(|(reference, bytes)| (*reference, CachedMesh::parse(bytes).unwrap()))
                .collect(),
        )
        .unwrap()
    }
}

fn scene(sequence_tick: u32, active: u8, cargo: u32) -> Scene {
    Scene {
        hourly: HourlyEffects {
            tier: 0,
            random: [0; 3],
            model_choice: 1,
            variant: cargo,
            auxiliaries: [[0; 300]; 2],
            effects: [[0; 20]; 9],
            models: Some([0; 4]),
        },
        aircraft: [[0; 304]; 8],
        trains: [[0; 60]; 10],
        train_motion: None,
        environment: Environment {
            frame: 1500,
            sequence_tick,
            sequence_active: active,
            frozen: active,
            // Original0539d48 starts at -1.
            rope: Rope {
                length: -1.,
                positions: Vec::new(),
            },
            ..Default::default()
        },
        first_frame: false,
    }
}

fn draw(scene: &mut Scene, models: &Models<'_>) -> Vec<[u8; 284]> {
    let mut submitted = Vec::new();
    scene
        .crane_frame(models, [0xa5; 284], |auxiliary| {
            submitted.push(*auxiliary);
            Ok(())
        })
        .unwrap();
    submitted
}

fn reference(auxiliary: &[u8; 284]) -> u32 {
    u32::from_le_bytes(auxiliary[..4].try_into().unwrap())
}

fn matrix(auxiliary: &[u8; 284]) -> [u32; 12] {
    std::array::from_fn(|i| {
        u32::from_le_bytes(auxiliary[0xbc + i * 4..0xc0 + i * 4].try_into().unwrap())
    })
}

fn locator_bits(models: &Models<'_>, locator: u32, tick: u32) -> [u32; 12] {
    models
        .locator_matrix(locator, tick)
        .unwrap()
        .map(f32::to_bits)
}

#[test]
fn idle_crane_draws_base_arm_hook_and_rope_without_cargo() {
    let fixture = Fixture::new();
    let models = fixture.models();
    for tick in [1, 2, 3] {
        let submitted = draw(&mut scene(tick, 0, 0), &models);
        assert_eq!(
            submitted.iter().map(reference).collect::<Vec<_>>(),
            [
                models::CRANE_BASE,
                models::CRANE_ARM,
                models::CRANE_HOOK,
                models::CRANE_ROPE
            ]
        );
        // The base keeps 4df9c0's identity pose in city coordinates.
        let identity = [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.].map(f32::to_bits);
        assert_eq!(matrix(&submitted[0]), identity);
        for (auxiliary, locator) in submitted[1..].iter().zip([
            models::CRANE_ARM_LOCATOR,
            models::CRANE_HOOK_LOCATOR,
            models::CRANE_ROPE_LOCATOR,
        ]) {
            assert_eq!(matrix(auxiliary), locator_bits(&models, locator, tick));
        }
        for auxiliary in &submitted {
            assert_eq!(auxiliary[0xb8] & 9, 1, "enabled, with a producer matrix");
            let expected = models
                .mesh(reference(auxiliary))
                .unwrap()
                .model_definition()
                .unwrap();
            assert_eq!(&auxiliary[0x44..0xb8], &expected);
        }
    }
}

#[test]
fn active_crane_draws_the_noon_cargo_on_its_locator() {
    let fixture = Fixture::new();
    let models = fixture.models();
    for cargo in 0..3 {
        let submitted = draw(&mut scene(2, 1, cargo), &models);
        assert_eq!(submitted.len(), 5);
        assert_eq!(reference(&submitted[3]), 0x6899c0 + cargo * 16);
        assert_eq!(scene::crane_cargo(cargo), 0x6899c0 + cargo * 16);
        assert_eq!(
            matrix(&submitted[3]),
            locator_bits(&models, models::CRANE_CARGO_LOCATOR, 2)
        );
        assert_eq!(reference(&submitted[4]), models::CRANE_ROPE);
    }
}

#[test]
fn rope_heights_follow_the_locator_distance_ratio_across_frames() {
    let fixture = Fixture::new();
    let models = fixture.models();
    let length = |tick| {
        let hook = models
            .locator_matrix(models::CRANE_HOOK_LOCATOR, tick)
            .unwrap();
        let rope = models
            .locator_matrix(models::CRANE_ROPE_LOCATOR, tick)
            .unwrap();
        scene::rope_length([hook[9], hook[10], hook[11]], [rope[9], rope[10], rope[11]])
    };
    let mut state = scene(1, 1, 0);
    let first = draw(&mut state, &models);
    let first_length = length(1);
    let direct = {
        let hook = models
            .locator_matrix(models::CRANE_HOOK_LOCATOR, 1)
            .unwrap();
        let rope = models
            .locator_matrix(models::CRANE_ROPE_LOCATOR, 1)
            .unwrap();
        (0..3)
            .map(|i| (f64::from(rope[9 + i]) - f64::from(hook[9 + i])).powi(2))
            .sum::<f64>()
            .sqrt()
    };
    assert!((first_length - direct).abs() < 1e-9);
    // The stored -1 flips the upward rope to hang down at full length.
    let ratio = (first_length / -1.) as f32;
    let rope = &state.environment.rope;
    assert_eq!(rope.length, first_length as f32);
    for (actual, original) in rope.positions.iter().zip(ROPE) {
        assert_eq!(
            actual[1],
            (f64::from(ratio) * f64::from(original[1])) as f32
        );
        assert_eq!([actual[0], actual[2]], [original[0], original[2]]);
    }
    // The first bind uses the registered mesh bounds, before the rescale.
    let original = models
        .mesh(models::CRANE_ROPE)
        .unwrap()
        .model_definition()
        .unwrap();
    assert_eq!(&first.last().unwrap()[0x44..0xb8], &original);

    let previous = state.environment.rope.clone();
    state.environment.sequence_tick = 2;
    let second = draw(&mut state, &models);
    let second_length = length(2);
    assert_ne!(second_length as f32, first_length as f32);
    let ratio = (second_length / f64::from(previous.length)) as f32;
    let rope = &state.environment.rope;
    assert_eq!(rope.length, second_length as f32);
    for (actual, before) in rope.positions.iter().zip(&previous.positions) {
        assert_eq!(actual[1], (f64::from(ratio) * f64::from(before[1])) as f32);
    }
    // The second bind carries the bounds 4eb0d0 rebuilt after frame one.
    assert_eq!(
        &second.last().unwrap()[0x44..0xb8],
        &previous.definition().unwrap()
    );
    // Net effect: the rope spans the current locator distance, hanging down.
    let span = rope.positions[1][1] - rope.positions[0][1];
    assert!(
        (f64::from(span) + second_length).abs() < 1e-4,
        "{span} vs {second_length}"
    );
}

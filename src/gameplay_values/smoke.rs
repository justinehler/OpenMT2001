//! Chimney puff emission, movement, growth, and fading parameters.

/// Number of puffs retained by each emitter.
pub const PUFF_SLOTS: usize = 20;
/// Logic ticks between attempts to spawn a puff.
pub const SPAWN_INTERVAL: u32 = 10;
/// Remainder range used for initial size and direction draws.
pub const INITIAL_RANDOM_RANGE: i32 = 101;
/// Direction values below this threshold drift in the negative direction.
pub const NEGATIVE_DRIFT_THRESHOLD: i32 = 50;
/// Scale of the initial horizontal drift.
pub const DRIFT_SCALE: f32 = 0.001;
/// Initial upward velocity and empty-slot size.
pub const INITIAL_RISE: f32 = 0.7;
pub const EMPTY_SIZE: f32 = 4.;
/// Initial random size scale and constant addend.
pub const INITIAL_SIZE_SCALE: f32 = 0.05;
pub const INITIAL_SIZE_BASE: f64 = 3.;
/// Random downward-motion range, offset, and multiplier.
pub const MOTION_RANDOM_RANGE: i32 = 6;
pub const MOTION_RANDOM_OFFSET: f64 = 0.1;
pub const MOTION_RANDOM_SCALE: f32 = 0.0125;
/// Reference rise and successive factors used to compute Z drift.
pub const Z_REFERENCE_RISE: f32 = 1.1;
pub const Z_DRIFT_FACTORS: [f64; 2] = [2., -0.25];
/// Size at which fade uses the puff width as its random divisor.
pub const LARGE_FADE_SIZE: f32 = 15.;
/// Fixed random divisor for smaller fading puffs.
pub const SMALL_FADE_DIVISOR: i32 = 5;
/// Alpha decrease scales for large and small puffs.
pub const FADE_SCALES: [f32; 2] = [0.1, 0.4];
/// Alpha increase on each update before fading begins.
pub const ALPHA_INCREASE: i32 = 10;
/// Lower rise threshold and per-update decrease.
pub const MINIMUM_RISE: f32 = 0.1;
pub const RISE_DECREASE: f32 = 0.01;
/// Successive factors used to compute growth on each update.
pub const GROWTH_FACTORS: [f64; 2] = [4., 0.05];

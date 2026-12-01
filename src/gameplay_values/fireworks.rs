//! Parameters for the end-of-game fireworks display.

/// Per-setting launch area and concurrency for the result fireworks display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireworkSetting {
    /// Maximum number of concurrent firework emitters.
    pub emitter_count: usize,
    /// Base world origin of the launch strip.
    pub origin: [f32; 3],
    /// Random X and Z spawn extents added to the origin.
    pub spawn_width: [f32; 2],
}

/// Launch configurations for the two result-screen fireworks settings.
pub const RESULT_SETTINGS: [FireworkSetting; 2] = [
    FireworkSetting {
        emitter_count: 20,
        origin: [-170.0, 0.0, -100.0],
        spawn_width: [80.0, 9.0],
    },
    FireworkSetting {
        emitter_count: 30,
        origin: [-172.0, 0.0, 201.0],
        spawn_width: [310.0, 9.0],
    },
];

/// Launch speed multipliers indexed by emitter kind (0 through 5).
pub const LAUNCH_SPEED_MULTIPLIERS: [f32; 6] = [0.7, 0.8, 0.7, 0.85, 1.0, 0.9];

/// Specification for one RGB channel of a firework spark colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorChannel {
    /// Bitmask applied to the next RNG draw; zero means a fixed channel value
    /// with no RNG draw.
    pub mask: u32,
    /// Base channel value added to the masked RNG draw, or the fixed value
    /// when `mask` is zero.
    pub base: u8,
}

/// Per-palette RGB channel specifications for the seven firework colour kinds.
pub const COLOR_RANGES: [[ColorChannel; 3]; 7] = [
    [
        ColorChannel {
            mask: 0x1f,
            base: 60,
        },
        ColorChannel {
            mask: 0x1f,
            base: 60,
        },
        ColorChannel { mask: 0, base: 255 },
    ],
    [
        ColorChannel { mask: 0, base: 255 },
        ColorChannel {
            mask: 0x1f,
            base: 60,
        },
        ColorChannel {
            mask: 0x1f,
            base: 60,
        },
    ],
    [
        ColorChannel {
            mask: 0x1f,
            base: 60,
        },
        ColorChannel { mask: 0, base: 255 },
        ColorChannel {
            mask: 0x1f,
            base: 60,
        },
    ],
    [
        ColorChannel { mask: 0, base: 255 },
        ColorChannel { mask: 0, base: 170 },
        ColorChannel {
            mask: 0x1f,
            base: 40,
        },
    ],
    [
        ColorChannel { mask: 0, base: 255 },
        ColorChannel { mask: 0, base: 255 },
        ColorChannel {
            mask: 0x1f,
            base: 50,
        },
    ],
    [
        ColorChannel { mask: 0, base: 255 },
        ColorChannel {
            mask: 0x3f,
            base: 60,
        },
        ColorChannel { mask: 0, base: 255 },
    ],
    [
        ColorChannel { mask: 0, base: 255 },
        ColorChannel { mask: 0, base: 255 },
        ColorChannel { mask: 0, base: 255 },
    ],
];

/// Palette indices chosen uniformly for single-colour burst emitters.
pub const SHARED_PALETTE_KINDS: [u8; 4] = [1, 0, 2, 5];

/// Palette indices chosen per spark for crackling burst emitters (kind 1).
pub const CRACKLE_PALETTE_KINDS: [u8; 3] = [4, 3, 6];

/// Number of sparks emitted on burst, indexed by emitter kind (0 through 5).
pub const BURST_SPARK_COUNTS: [usize; 6] = [30, 60, 20, 30, 50, 30];

/// Base burst speed factor relative to emitter size, indexed by emitter kind.
pub const BURST_SPEED_SCALES: [f32; 6] = [0.25, 0.25, 0.2, 0.25, 0.25, 0.25];

/// Random speed variation range added to 1.0, indexed by emitter kind.
pub const BURST_SPEED_VARIATIONS: [f32; 6] = [0.1, 0.15, 0.15, 0.15, 20.0 * 0.01, 0.15];

/// Initial lifetime for non-crackle burst sparks.
pub const BURST_LIFE_DEFAULT: i32 = 127;

/// Initial lifetime for crackling (kind 1) burst sparks.
pub const BURST_LIFE_CRACKLE: i32 = 100;

/// Base particle size multiplier for kind 4 burst sparks.
pub const BURST_SIZE_MULTIPLIER_KIND_4: f32 = 2.5;

/// Base particle size added to the random draw for other burst kinds.
pub const BURST_SIZE_BASE_OTHER: f32 = 2.0;

//! Resident choice and movement defaults. The game's parameter files may
//! override any cell.
use crate::game_data::residents::{ClassWeights, SpeedDefaults};

/// Shopping and housing weights for the low, middle and high classes. Columns:
/// value, prestige, quality, category distance, business distance.
pub const CLASS_WEIGHTS: ClassWeights = ClassWeights {
    rows: [
        [1.0, 1.0, 1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0, 1.0],
    ],
};

/// Walking speed of children, teenagers, adults, pensioners and tourists, and
/// the sideways displacement between walkers.
pub const SPEED_DEFAULTS: SpeedDefaults = SpeedDefaults {
    by_age: [0.4, 0.4, 0.4, 0.4, 0.4],
    variation: 0.2,
};

/// Retail counter increments added to the category owner for each resident
/// wealth class (low, middle, high).
pub const RETAIL_COUNTER_INCREMENTS: [i32; 3] = [40, 20, 10];

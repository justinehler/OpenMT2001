//! Environmental block-sound positions, attenuation, and schedules.

/// Height of every active block sound source.
pub const BLOCK_SOURCE_HEIGHT: f32 = 40.;
/// Distance limit and distance-to-volume scale of nonspatial block sounds.
pub const BLOCK_GAIN_MAX_DISTANCE: f64 = 300.;
pub const BLOCK_GAIN_DISTANCE_SCALE: f32 = f32::from_bits(0x3b11a2b4);
/// Board category containing the school sound source.
pub const SCHOOL_CATEGORY: usize = 41;
/// Half-open school and daytime park sound hour ranges.
pub const SCHOOL_HOURS: [u32; 2] = [8, 16];
pub const PARK_DAY_HOURS: [u32; 2] = [7, 20];
/// Half-open evening owl range and inclusive early-morning endpoint.
pub const OWL_EVENING_HOURS: [u32; 2] = [21, 24];
pub const OWL_MORNING_LAST_HOUR: u32 = 5;
/// Hours that release all park sound handles.
pub const PARK_STOP_HOURS: [u32; 2] = [5, 20];
/// Shared day/night park timer threshold in elapsed logic ticks.
pub const PARK_SOUND_INTERVAL: u32 = 1500;
/// Percent draw range and inclusive daytime admission threshold.
pub const PARK_CHANCE_RANGE: u32 = 101;
pub const PARK_DAY_CHANCE: u32 = 70;
/// Random range and split selecting the two daytime park sounds.
pub const PARK_KIND_RANGE: u32 = 11;
pub const PARK_KIND_SPLIT: u32 = 5;
/// Maximum distances for retaining a day sound and admitting an owl.
pub const PARK_DAY_DISTANCE: f32 = 300.;
pub const OWL_DISTANCE: f32 = 150.;

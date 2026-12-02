//! Scalar gameplay and presentation behaviour constants of the original game.
//!
//! These are the version 1.4 tuning values (rates, scales, offsets and speed
//! caps) that shape simulation and presentation behaviour, kept here as
//! ordinary float literals so they can be reviewed together.

/// Multiplier mapping road vehicle speed onto the 11,025 Hz motor pitch range
/// above the 22,050 Hz base frequency (original 0x4af9bd).
pub const ROAD_MOTOR_SPEED_PITCH_SCALE: f32 = 1.1111112;

/// Reciprocal of the 8.2-cell span along each edge of the 8x8 build-panel
/// planning grid (7 cell steps plus 0.6-cell margins; original 0x4c3150).
pub const BUILD_PANEL_GRID_CELL_SCALE: f32 = 0.12195122;

/// Vertical offset factor subtracted from Y for detail descriptor 0x0108_0202
/// relative to its scaled height (original 0x4846f0).
pub const APPEARANCE_DETAIL_Y_OFFSET_SCALE: f32 = 0.7;

/// Inverse of the 200-unit sky dome radius used when converting dome vertex
/// positions into direction vectors for sky colour lookup.
pub const SKY_DOME_DIRECTION_SCALE: f32 = 0.005;

/// HSV saturation multiplier applied by the texture loader before clamping to
/// unit saturation (original 0x4ff7a0).
pub const TEXTURE_LOADER_SATURATION_SCALE: f32 = 1.4;

/// Fallback speed cap applied when a road vehicle's updated speed exceeds
/// `settings.maximum_speed` (original 0x44c7f0).
pub const ROAD_VEHICLE_SPEED_CLAMP: f32 = 0.8;

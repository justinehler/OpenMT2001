//! Sky dome geometry, cloud motion, and celestial sprite parameters.

/// Number of sectors per ring and dome strips above the bottom ring.
pub const SECTORS: usize = 64;
pub const STRIPS: usize = 16;

/// Sector and ring angular increments, retaining the original binary32 words.
pub const SECTOR_ANGLE_STEP: f32 = f32::from_bits(0x3dc90fdb);
pub const RING_ANGLE_STEP: f32 = f32::from_bits(0x3dd67750);

/// World scale of the dome and bottom-ring radius multiplier.
pub const WORLD_SCALE: f64 = 200.;
pub const BOTTOM_RADIUS_SCALE: f64 = 3.;
pub const BOTTOM_Y: f32 = -90.;

/// Cloud projection ring multiplier, offset, and tangent multiplier.
pub const CLOUD_RING_SCALE: f32 = 0.8;
pub const CLOUD_RING_OFFSET: f32 = 0.2;
pub const CLOUD_TANGENT_SCALE: f32 = 0.85;

/// Texture-coordinate scales for the two cloud layers.
pub const CLOUD_TEXTURE_SCALES: [f32; 2] = [0.3, 1.3];

/// Per-tick motion of the first layer and the secondary U/V coordinates.
pub const CLOUD_MOTION: [f32; 3] = [0.001, 0.0037, 0.0007];

/// Upper angle below which no sky strips are drawn.
pub const MINIMUM_VISIBLE_ANGLE: f32 = -20.;

/// Degrees per visibility strip and base strip-count offset.
pub const VISIBILITY_STRIP_ANGLE: f64 = 6.;
pub const VISIBILITY_STRIP_OFFSET: f64 = 2.;

/// World distance to celestial sprite centers and their half-extent.
pub const CELESTIAL_DISTANCE: f64 = 100.;
pub const CELESTIAL_EXTENT: f32 = 6.;

/// Angular displacement of the moon from the sun.
pub const MOON_ANGLE_OFFSET: f64 = 3.;

/// Magnitude scale and starting alpha of star sprites.
pub const STAR_MAGNITUDE_SCALE: f64 = -32.;
pub const STAR_BASE_ALPHA: i32 = 128;

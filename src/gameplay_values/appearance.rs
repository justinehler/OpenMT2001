//! Proportions and texture coordinates for saved storefront detail geometry.

/// Maximum glyph count accepted by the appearance text constructors.
pub const SIGN_MAX_GLYPHS: usize = 100;

/// Front and backing depths for the two sign quads.
pub const SIGN_LAYER_DEPTHS: [f32; 2] = [0.2, 0.1];

/// Texture coordinates of the picture face and its plain backing.
pub const SIGN_UV: [[f32; 2]; 8] = [
    [1., 1.],
    [0., 1.],
    [1., 0.],
    [0., 0.],
    [0.45, 0.45],
    [0.55, 0.45],
    [0.45, 0.55],
    [0.55, 0.55],
];

/// Fractions of the sign width and height occupied by horizontal text.
pub const TEXT_SIGN_FILL: [f32; 2] = [f32::from_bits(0x3f66_6666), f32::from_bits(0x3f59_999a)];

/// Glyph-height multiplier for the vertical text line advance.
pub const VERTICAL_TEXT_LINE_ADVANCE: f32 = f32::from_bits(0x3f99_999a);

/// Texture coordinates of the tall sign frame.
pub const VERTICAL_FRAME_UV: [[f32; 2]; 4] = [[0.5, 0.5], [4.5, 0.5], [0.5, 12.5], [4.5, 12.5]];

/// Fraction of the requested width occupied by an awning.
pub const AWNING_WIDTH_SCALE: f32 = 0.9;

/// Texture height multiplier and per-strip fraction for awnings.
pub const AWNING_V_SCALE: f32 = 1.5;
pub const AWNING_V_STEP: f32 = 0.125;

/// Angular increment and number of quarter-circle awning strips.
pub const AWNING_ANGLE_STEP: f32 = f32::from_bits(0x3e49_0e56);
pub const AWNING_SEGMENTS: usize = 8;

/// Texture coordinates at each awning cap origin and curved rim.
pub const AWNING_CAP_UV: [[f32; 2]; 2] = [[0.45, 0.45], [0.5, 0.5]];

/// Hanging-flap height and its upper/lower texture coordinates.
pub const AWNING_FLAP_HEIGHT: f32 = 0.5;
pub const AWNING_FLAP_V: [f32; 2] = [0.0625, 0.9375];

/// Width/height fraction and baseline height fraction of a banner.
pub const BANNER_SCALE: f32 = 0.9;
pub const BANNER_BASE_HEIGHT: f32 = 0.7;

/// Left/right proportions of the banner backing and two sign faces.
pub const BANNER_X: [[f32; 2]; 5] = [
    [-0.45, 0.45],
    [-0.15, 0.15],
    [0.15, -0.15],
    [-0.35, 0.35],
    [0.35, -0.35],
];

/// Bottom/top proportions of the backing and upper/lower sign faces.
pub const BANNER_BACK_BOTTOM: f32 = 0.7;
pub const BANNER_BACK_TOP: f32 = 0.45;
pub const BANNER_UPPER_BOTTOM: f32 = 0.1;
pub const BANNER_UPPER_TOP: f32 = 0.35;
pub const BANNER_LOWER_BOTTOM: f32 = 0.6;
pub const BANNER_LOWER_TOP: f32 = 0.2;

/// Depths of the backing and the front/back sign faces.
pub const BANNER_DEPTHS: [f32; 3] = [0., 0.1, -0.1];

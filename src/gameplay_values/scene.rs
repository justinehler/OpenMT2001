//! Fixed world positions and light direction for auction, result, and smoke scenes.

/// World origin of the auction room backdrop mesh.
pub const AUCTION_ROOM_ORIGIN: [f32; 3] = [0.0, 0.0, 0.0];

/// World position of the auctioneer podium and chair.
pub const AUCTION_PODIUM_POSITION: [f32; 3] = [0.0, 2.0, 37.0];

/// World positions of the four side scenery props in the auction room.
pub const AUCTION_SIDE_PROP_POSITIONS: [[f32; 3]; 4] = [
    [14.0, 0.0, -2.0],
    [14.0, 0.0, 22.0],
    [-14.0, 0.0, -2.0],
    [-14.0, 0.0, 22.0],
];

/// Vertical offset of seated bidders and chairs in the auction room.
pub const AUCTION_SEAT_Y: f32 = 0.2;

/// World Z coordinate of the bidder row in the auction room.
pub const AUCTION_SEAT_Z: f32 = 20.0;

/// Half-spacing between adjacent bidder seats along the X axis.
pub const AUCTION_SEAT_HALF_SPACING: f32 = 1.4;

/// Distance between adjacent bidder seats along the X axis.
pub const AUCTION_SEAT_SPACING: f32 = 2.8;

/// Directional light vector used to shade the auction room scene.
pub const AUCTION_LIGHT_DIRECTION: [f32; 3] =
    [f32::from_bits(0x3ee8a86d), f32::from_bits(0x3f641180), 0.0];

/// Fixed city world position of the standing winner in the end-of-game result scene.
pub const RESULT_WINNER_POSITION: [f32; 3] = [
    f32::from_bits(0xc256f7cf),
    f32::from_bits(0x407fbe77),
    f32::from_bits(0x423f9db2),
];

/// Fixed city world position of the seated runner-up in the end-of-game result scene.
pub const RESULT_LOSER_POSITION: [f32; 3] =
    [f32::from_bits(0xc256020c), 4.0, f32::from_bits(0x42338a3d)];

/// Fixed city smoke-stack emitter coordinates prepended before the archive locators.
pub const CHIMNEY_SMOKE_FIXED_POSITION: [f32; 3] = [
    f32::from_bits(0x43922666),
    f32::from_bits(0x42780000),
    f32::from_bits(0xc323e666),
];

/// Vertical lift added to every chimney smoke emitter origin on initialization.
pub const CHIMNEY_SMOKE_LOCATOR_LIFT_Y: f64 = 2.0;

/// Facing angle in degrees of auction bidders and their chairs.
pub const AUCTION_SEATED_YAW: f32 = 180.;

/// Texture crop used by each auction floor marker.
pub const AUCTION_MARKER_UV: [[f32; 2]; 4] =
    [[0.98, 0.98], [0.02, 0.98], [0.02, 0.02], [0.98, 0.02]];

/// Alpha of the floor marker quads.
pub const AUCTION_MARKER_ALPHA: u8 = 63;

/// Podium floor-marker Z coordinate, half-extent, and shade.
pub const AUCTION_PODIUM_MARKER_Z: f32 = 20.;
pub const AUCTION_PODIUM_MARKER_EXTENT: f32 = 1.6;
pub const AUCTION_PODIUM_MARKER_SHADE: u8 = 127;

/// Half-extent and shade of bidder floor markers.
pub const AUCTION_SEAT_MARKER_EXTENT: f32 = 1.;
pub const AUCTION_SEAT_MARKER_SHADE: u8 = 0;

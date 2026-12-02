//! Street-lamp placement, light-halo parameters, vehicle lamps, and auction
//! room spotlight and seat spacing values.

/// Placement of one street lamp post relative to a block centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetLampPlacement {
    /// Exposed street-side bitmask that enables this post.
    pub side_mask: u8,
    /// World X offset from the block centre.
    pub offset_x: f64,
    /// World Z offset from the block centre.
    pub offset_z: f64,
    /// Post yaw in degrees.
    pub yaw: f32,
}

/// The eight street-lamp post positions around a block (two per exposed side).
pub const STREET_LAMP_PLACEMENTS: [StreetLampPlacement; 8] = [
    StreetLampPlacement {
        side_mask: 1,
        offset_x: -16.0,
        offset_z: 41.0,
        yaw: 270.0,
    },
    StreetLampPlacement {
        side_mask: 1,
        offset_x: 16.0,
        offset_z: 41.0,
        yaw: 270.0,
    },
    StreetLampPlacement {
        side_mask: 2,
        offset_x: 41.0,
        offset_z: 16.0,
        yaw: 180.0,
    },
    StreetLampPlacement {
        side_mask: 2,
        offset_x: 41.0,
        offset_z: -16.0,
        yaw: 180.0,
    },
    StreetLampPlacement {
        side_mask: 4,
        offset_x: 16.0,
        offset_z: -41.0,
        yaw: 90.0,
    },
    StreetLampPlacement {
        side_mask: 4,
        offset_x: -16.0,
        offset_z: -41.0,
        yaw: 90.0,
    },
    StreetLampPlacement {
        side_mask: 8,
        offset_x: -41.0,
        offset_z: -16.0,
        yaw: 0.0,
    },
    StreetLampPlacement {
        side_mask: 8,
        offset_x: -41.0,
        offset_z: 16.0,
        yaw: 0.0,
    },
];

/// Inward horizontal offset from a street-lamp post base to its glow centre.
pub const STREET_LAMP_GLOW_INWARD_OFFSET: f32 = 3.0;

/// World Y height of a street-lamp glow halo.
pub const STREET_LAMP_GLOW_HEIGHT: f32 = 17.0;

/// Billboard radius of a street-lamp glow halo.
pub const STREET_LAMP_GLOW_RADIUS: f32 = 5.0;

/// Depth offset applied to street-lamp glow billboards.
pub const STREET_LAMP_GLOW_DEPTH_OFFSET: f32 = -1.0;

/// Packed ARGB colour of a street-lamp glow halo.
pub const STREET_LAMP_GLOW_ARGB: u32 = 0xffff_ffff;

/// Initial RNG seed for assigning per-lamp night-lighting thresholds.
pub const STREET_LAMP_RNG_SEED: u32 = 0x0165_69bf;

/// Billboard radius of road and waterfront light halos.
pub const ROAD_LIGHT_RADIUS: f32 = 5.0;

/// Depth offset applied to road and waterfront light halos.
pub const ROAD_LIGHT_DEPTH_OFFSET: f32 = -2.0;

/// Packed ARGB colour of road and waterfront light halos.
pub const ROAD_LIGHT_ARGB: u32 = 0xafff_ffaf;

/// Packed 0x00RRGGBB colour of vehicle headlights.
pub const VEHICLE_FRONT_LAMP_RGB: u32 = 0x00ff_ffff;

/// Base size of vehicle headlights before collector scaling.
pub const VEHICLE_FRONT_LAMP_SIZE: f32 = 1.0;

/// Packed 0x00RRGGBB colour of vehicle tail lights.
pub const VEHICLE_REAR_LAMP_RGB: u32 = 0x00ff_0000;

/// Base size of vehicle tail lights before collector scaling.
pub const VEHICLE_REAR_LAMP_SIZE: f32 = 0.35;

/// Radius multiplier applied by the halo collector to vehicle lamp sizes.
pub const VEHICLE_LAMP_RADIUS_SCALE: f32 = 3.0;

/// Depth offset applied to vehicle lamp glow billboards.
pub const VEHICLE_LAMP_DEPTH_OFFSET: f32 = -0.7;

/// Number of radial segments in an auction-room spotlight cone.
pub const AUCTION_SPOTLIGHT_SEGMENTS: usize = 32;

/// Base radius of an auction-room spotlight cone.
pub const AUCTION_SPOTLIGHT_RADIUS: f32 = 1.6;

/// World Y height of an auction-room spotlight cone tip.
pub const AUCTION_SPOTLIGHT_HEIGHT: f32 = 8.0;

/// Peak tip alpha for the active bidder's auction spotlight cone.
pub const AUCTION_SPOTLIGHT_ACTIVE_TIP_ALPHA: f32 = 255.0;

/// Fixed tip alpha for inactive bidders' auction spotlight cones.
pub const AUCTION_SPOTLIGHT_IDLE_TIP_ALPHA: u8 = 80;

/// Peak rim alpha for the active bidder's auction spotlight cone.
pub const AUCTION_SPOTLIGHT_ACTIVE_RIM_ALPHA: f32 = 5.0;

/// Fixed rim alpha for inactive bidders' auction spotlight cones.
pub const AUCTION_SPOTLIGHT_IDLE_RIM_ALPHA: u8 = 5;

/// Half-step used to centre the auction bidder row along the X axis.
pub const AUCTION_SEAT_HALF_STEP: f32 = 1.4;

/// Horizontal spacing between consecutive auction bidder seats.
pub const AUCTION_SEAT_STEP: f32 = 2.8;

/// Angular increment in radians of the auction spotlight fan.
pub const AUCTION_SPOTLIGHT_ANGLE_STEP: f32 = 0.19634955;

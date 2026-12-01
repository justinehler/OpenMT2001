//! Board road geometry and fixed city presentation structures.

/// Placement parameters for one fixed presentation building on the city board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedBuildingPlacement {
    /// Board property id where the structure is placed.
    pub property: usize,
    /// Model category queried from the build file.
    pub category: u8,
    /// Additional Z offset applied to the property centre.
    pub z_offset: f32,
    /// Visual variation seed for the structure.
    pub variation: u32,
}

/// Fixed presentation structures placed outside the Lua building pool.
pub const FIXED_BUILDINGS: [FixedBuildingPlacement; 5] = [
    FixedBuildingPlacement {
        property: 2,
        category: 7,
        z_offset: 0.0,
        variation: 0x50,
    },
    FixedBuildingPlacement {
        property: 35,
        category: 8,
        z_offset: 0.0,
        variation: 0x50,
    },
    FixedBuildingPlacement {
        property: 42,
        category: 9,
        z_offset: 0.0,
        variation: 0x50,
    },
    FixedBuildingPlacement {
        property: 39,
        category: 10,
        z_offset: 0.0,
        variation: 0x50,
    },
    FixedBuildingPlacement {
        property: 31,
        category: 12,
        z_offset: 40.0,
        variation: 0x190,
    },
];

/// Mapping from an ASCII board map road rectangle to its world size, kind id
/// and rotation angle in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadPieceShape {
    /// True for intersection rectangles, false for straight road segments.
    pub intersection: bool,
    /// Rectangle width in map grid cells.
    pub grid_width: usize,
    /// Rectangle height in map grid cells.
    pub grid_height: usize,
    /// World-space width and depth of the road piece.
    pub size: [f32; 2],
    /// Engine road kind identifier.
    pub kind: u32,
    /// Rotation angle in degrees.
    pub angle: f32,
}

/// Road piece definitions for every recognized map rectangle shape.
pub const ROAD_PIECES: [RoadPieceShape; 10] = [
    RoadPieceShape {
        intersection: false,
        grid_width: 4,
        grid_height: 5,
        size: [25.0, 82.0],
        kind: 2,
        angle: 0.0,
    },
    RoadPieceShape {
        intersection: false,
        grid_width: 6,
        grid_height: 5,
        size: [37.0, 82.0],
        kind: 4,
        angle: 0.0,
    },
    RoadPieceShape {
        intersection: false,
        grid_width: 7,
        grid_height: 3,
        size: [82.0, 25.0],
        kind: 1,
        angle: 90.0,
    },
    RoadPieceShape {
        intersection: false,
        grid_width: 7,
        grid_height: 4,
        size: [82.0, 37.0],
        kind: 3,
        angle: 90.0,
    },
    RoadPieceShape {
        intersection: false,
        grid_width: 2,
        grid_height: 5,
        size: [12.0, 82.0],
        kind: 6,
        angle: 0.0,
    },
    RoadPieceShape {
        intersection: true,
        grid_width: 4,
        grid_height: 3,
        size: [25.0, 25.0],
        kind: 12,
        angle: 0.0,
    },
    RoadPieceShape {
        intersection: true,
        grid_width: 4,
        grid_height: 4,
        size: [25.0, 37.0],
        kind: 13,
        angle: 0.0,
    },
    RoadPieceShape {
        intersection: true,
        grid_width: 6,
        grid_height: 3,
        size: [37.0, 25.0],
        kind: 14,
        angle: 90.0,
    },
    RoadPieceShape {
        intersection: true,
        grid_width: 6,
        grid_height: 4,
        size: [37.0, 37.0],
        kind: 15,
        angle: 0.0,
    },
    RoadPieceShape {
        intersection: true,
        grid_width: 2,
        grid_height: 3,
        size: [12.0, 25.0],
        kind: 16,
        angle: 0.0,
    },
];

//! Expected mesh topology counts for preloaded rooftop and static detail
//! preview models.

/// Expected vertex, submesh part, and triangle counts for one static mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticModelCounts {
    /// Expected number of vertices in the single-frame mesh.
    pub vertices: usize,
    /// Expected number of submesh parts.
    pub parts: usize,
    /// Expected total triangle count across all parts.
    pub triangles: usize,
}

/// Topology counts for the 20 rooftop detail models, indexed by roof catalogue
/// slot (0 through 19).
pub const ROOF_MODEL_COUNTS: [StaticModelCounts; 20] = [
    StaticModelCounts {
        vertices: 48,
        parts: 3,
        triangles: 26,
    },
    StaticModelCounts {
        vertices: 77,
        parts: 6,
        triangles: 38,
    },
    StaticModelCounts {
        vertices: 25,
        parts: 2,
        triangles: 12,
    },
    StaticModelCounts {
        vertices: 40,
        parts: 4,
        triangles: 20,
    },
    StaticModelCounts {
        vertices: 40,
        parts: 3,
        triangles: 20,
    },
    StaticModelCounts {
        vertices: 50,
        parts: 3,
        triangles: 24,
    },
    StaticModelCounts {
        vertices: 109,
        parts: 2,
        triangles: 54,
    },
    StaticModelCounts {
        vertices: 29,
        parts: 4,
        triangles: 13,
    },
    StaticModelCounts {
        vertices: 56,
        parts: 3,
        triangles: 22,
    },
    StaticModelCounts {
        vertices: 55,
        parts: 2,
        triangles: 28,
    },
    StaticModelCounts {
        vertices: 20,
        parts: 2,
        triangles: 10,
    },
    StaticModelCounts {
        vertices: 44,
        parts: 2,
        triangles: 28,
    },
    StaticModelCounts {
        vertices: 96,
        parts: 4,
        triangles: 68,
    },
    StaticModelCounts {
        vertices: 46,
        parts: 2,
        triangles: 34,
    },
    StaticModelCounts {
        vertices: 38,
        parts: 2,
        triangles: 18,
    },
    StaticModelCounts {
        vertices: 25,
        parts: 2,
        triangles: 12,
    },
    StaticModelCounts {
        vertices: 40,
        parts: 2,
        triangles: 20,
    },
    StaticModelCounts {
        vertices: 40,
        parts: 2,
        triangles: 20,
    },
    StaticModelCounts {
        vertices: 34,
        parts: 2,
        triangles: 28,
    },
    StaticModelCounts {
        vertices: 40,
        parts: 3,
        triangles: 20,
    },
];

/// Topology counts for the 17 static landscape detail models, indexed by
/// static catalogue slot (0 through 16).
pub const STATIC_MODEL_COUNTS: [StaticModelCounts; 17] = [
    StaticModelCounts {
        vertices: 52,
        parts: 3,
        triangles: 24,
    },
    StaticModelCounts {
        vertices: 162,
        parts: 5,
        triangles: 84,
    },
    StaticModelCounts {
        vertices: 185,
        parts: 5,
        triangles: 132,
    },
    StaticModelCounts {
        vertices: 104,
        parts: 6,
        triangles: 60,
    },
    StaticModelCounts {
        vertices: 173,
        parts: 2,
        triangles: 124,
    },
    StaticModelCounts {
        vertices: 166,
        parts: 7,
        triangles: 126,
    },
    StaticModelCounts {
        vertices: 175,
        parts: 6,
        triangles: 126,
    },
    StaticModelCounts {
        vertices: 391,
        parts: 8,
        triangles: 314,
    },
    StaticModelCounts {
        vertices: 353,
        parts: 6,
        triangles: 254,
    },
    StaticModelCounts {
        vertices: 20,
        parts: 2,
        triangles: 10,
    },
    StaticModelCounts {
        vertices: 154,
        parts: 2,
        triangles: 90,
    },
    StaticModelCounts {
        vertices: 118,
        parts: 4,
        triangles: 64,
    },
    StaticModelCounts {
        vertices: 147,
        parts: 6,
        triangles: 98,
    },
    StaticModelCounts {
        vertices: 29,
        parts: 2,
        triangles: 34,
    },
    StaticModelCounts {
        vertices: 619,
        parts: 6,
        triangles: 354,
    },
    StaticModelCounts {
        vertices: 696,
        parts: 7,
        triangles: 432,
    },
    StaticModelCounts {
        vertices: 696,
        parts: 7,
        triangles: 432,
    },
];

//! Computer-player character tables and building footprint area lookups.

/// Signed score adjustment per computer character used during candidate
/// valuation.
pub const CHARACTER_ADJUSTMENTS: [i32; 10] =
    [-650, 850, 450, -1000, 900, -400, 600, 250, 1000, -700];

/// Preferred quality or tier index per computer character used in candidate
/// and auction scoring.
pub const CHARACTER_PREFERRED_TIERS: [i32; 10] = [2, 3, 3, 5, 1, 3, 4, 2, 1, 4];

/// Loan multiplier per computer character for retained loan term queries.
pub const CHARACTER_LOAN_MULTIPLIERS: [i32; 10] = [30, 50, 70, 90, 100, 50, 30, 20, 70, 100];

/// Signed cash reserve adjustment per computer character in budget
/// calculations.
pub const CHARACTER_RESERVES: [i32; 10] = [1650, 150, 550, 2000, 100, 1400, 400, 750, 0, 1700];

/// Floor area for each footprint index (rows 0..5) and floor selector
/// (columns 0..10). Entries of -1 mark unsupported footprint/floor pairs.
pub const FOOTPRINT_FLOOR_AREAS: [[i32; 10]; 5] = [
    [1, 2, 3, 4, 4, -1, -1, -1, -1, -1],
    [2, 3, 4, 5, 4, 6, 8, -1, -1, -1],
    [4, 6, 9, -1, -1, -1, -1, -1, -1, -1],
    [6, 8, 10, 9, 12, 15, 16, -1, -1, -1],
    [8, 10, 12, 9, 12, 15, 18, 16, 20, 24],
];

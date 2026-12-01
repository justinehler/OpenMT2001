//! Auction bidding steps and building quality/promotion tier multipliers.

/// Monetary bid increments for the three auction bid buttons and computer
/// bidder steps, ordered from smallest to largest.
pub const AUCTION_BID_INCREMENTS: [u32; 3] = [50, 100, 500];

/// Modulus applied to the per-player RNG draw when choosing a computer
/// bidder's auction step.
pub const AUCTION_AI_CHOICE_MODULUS: u32 = 101;

/// Random-draw thresholds separating the three computer auction bid steps:
/// draws above the first pick the middle increment, and draws above the second
/// pick the largest increment.
pub const AUCTION_AI_CHOICE_THRESHOLDS: [u32; 2] = [60, 90];

/// Building cost and valuation multipliers for low, medium and high quality
/// tiers.
pub const QUALITY_TIER_MULTIPLIERS: [f32; 3] = [1.0, 1.2, 1.5];

/// Promotion strength multipliers written to a business record for the three
/// promotion tiers.
pub const PROMOTION_TIER_MULTIPLIERS: [f32; 3] = [1.2, 1.6, 2.0];

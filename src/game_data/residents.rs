//! Resident inputs supplied by the player's installation, in engine role order.
use super::{GameItem, ItemKey};

#[derive(Clone, Debug)]
pub struct ClassWeights {
    /// Value, prestige, quality, category distance, business distance.
    pub rows: [[f32; 5]; 3],
}
impl GameItem for ClassWeights {}
pub const CLASS_WEIGHTS: ItemKey<ClassWeights> = ItemKey::new("residents", "class_weights", 1);

#[derive(Clone, Debug)]
pub struct SpeedDefaults {
    pub by_age: [f32; 5],
    pub variation: f32,
}
impl GameItem for SpeedDefaults {}
pub const SPEED_DEFAULTS: ItemKey<SpeedDefaults> = ItemKey::new("residents", "speed_defaults", 1);

#[derive(Clone, Debug)]
pub struct MovementBoundary {
    pub distance: i32,
}
impl GameItem for MovementBoundary {}
pub const MOVEMENT_BOUNDARY: ItemKey<MovementBoundary> =
    ItemKey::new("residents", "movement_boundary", 1);

#[derive(Clone, Debug)]
pub struct AnimationRanges {
    pub by_age: [[[u16; 2]; 14]; 5],
}
impl GameItem for AnimationRanges {}
pub const ANIMATION_RANGES: ItemKey<AnimationRanges> =
    ItemKey::new("residents", "animation_ranges", 1);

#[derive(Clone, Debug)]
pub struct HousingAffordability {
    pub factor: f32,
}
impl GameItem for HousingAffordability {}
pub const HOUSING_AFFORDABILITY: ItemKey<HousingAffordability> =
    ItemKey::new("residents", "housing_affordability", 1);

/// Commodity initialization fields; full/short labels belong to their shared
/// text family and script writes remain authoritative after initialization.
#[derive(Clone, Debug)]
pub struct CommodityDefault {
    pub ordinal: u32,
    pub reserved: [u8; 4],
    pub active: [u8; 4],
    pub value: f32,
    pub markup: f32,
}
#[derive(Clone, Debug)]
pub struct CommodityDefaults {
    pub rows: [CommodityDefault; 32],
}
impl GameItem for CommodityDefaults {}
pub const COMMODITY_DEFAULTS: ItemKey<CommodityDefaults> =
    ItemKey::new("residents", "commodity_defaults", 1);

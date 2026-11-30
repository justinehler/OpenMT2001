//! AI tuning and callback bindings owned by the supplied game data.
use super::{GameItem, ItemKey};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OfferValuation {
    pub prestige_scale: f32,
    pub prestige_offset: f32,
    pub property_scale: f32,
    pub value_scale: f32,
    pub rounding_offset: f64,
    pub integer_scale: f32,
}
impl GameItem for OfferValuation {}
pub const OFFER_VALUATION: ItemKey<OfferValuation> = ItemKey::new("ai", "offer_valuation", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeighborParameters {
    pub padding: f32,
    pub maximum_category: f32,
}
impl GameItem for NeighborParameters {}
pub const NEIGHBOR_PARAMETERS: ItemKey<NeighborParameters> =
    ItemKey::new("ai", "neighbor_parameters", 1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HourlyCallback {
    Hour,
    Day,
    Era,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptCallbacks {
    pub hourly: [String; 3],
}
impl ScriptCallbacks {
    pub fn name(&self, role: HourlyCallback) -> &str {
        &self.hourly[match role {
            HourlyCallback::Hour => 0,
            HourlyCallback::Day => 1,
            HourlyCallback::Era => 2,
        }]
    }
}
impl GameItem for ScriptCallbacks {}
pub const SCRIPT_CALLBACKS: ItemKey<ScriptCallbacks> = ItemKey::new("ai", "script_callbacks", 1);

mod scoring;
pub use scoring::*;

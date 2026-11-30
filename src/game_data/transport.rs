//! Transport inputs have engine roles and preserve source float bit patterns.
use super::{GameItem, ItemKey};

#[derive(Clone, Debug, PartialEq)]
pub struct RoadSignals {
    pub patterns: [[u8; 32]; 2],
}
impl GameItem for RoadSignals {}
pub const ROAD_SIGNALS: ItemKey<RoadSignals> = ItemKey::new("transport", "road_signals", 1);

#[derive(Clone, Debug, PartialEq)]
pub struct RoadGeometry {
    pub masks: [[u32; 4]; 12],
    pub reservations: [[u32; 4]; 12],
}
impl GameItem for RoadGeometry {}
pub const ROAD_GEOMETRY: ItemKey<RoadGeometry> = ItemKey::new("transport", "road_geometry", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadMotion {
    pub unbounded: f32,
    pub end_offset: f32,
    pub lookahead: f32,
    pub entry_space: f32,
    pub spacing: f32,
    pub node_fraction: f32,
    pub distance_scale: f32,
    pub maximum_speed: f32,
    pub response: f32,
    pub acceleration: f32,
    pub minimum_speed: f32,
}
impl GameItem for RoadMotion {}
pub const ROAD_MOTION: ItemKey<RoadMotion> = ItemKey::new("transport", "road_motion", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadConstruction {
    pub lane_offset: f32,
    pub lane_end: f32,
    pub unit: f32,
    pub node_fraction: f32,
    pub connector_inner: f32,
    pub connector_outer: f32,
    pub ramp_end: f32,
    pub ramp_lateral: f32,
    pub ramp_longitudinal: f32,
    pub ramp_control: f32,
    pub ramp_drop: f32,
    pub ramp_depth: f32,
    pub gate_height: f32,
}
impl GameItem for RoadConstruction {}
pub const ROAD_CONSTRUCTION: ItemKey<RoadConstruction> =
    ItemKey::new("transport", "road_construction", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadProjection {
    pub midpoint: f32,
    pub degrees: f32,
    pub heading_offset: f32,
    pub slope_threshold: f32,
}
impl GameItem for RoadProjection {}
pub const ROAD_PROJECTION: ItemKey<RoadProjection> =
    ItemKey::new("transport", "road_projection", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrainMotion {
    pub speed_scale: f32,
    pub step: f32,
    pub zero: f32,
    pub max_distance: f32,
}
impl GameItem for TrainMotion {}
pub const TRAIN_MOTION: ItemKey<TrainMotion> = ItemKey::new("transport", "train_motion", 1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShipModel {
    Liner,
    Cruise,
    Cargo,
    Tanker,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AmbientDefaults {
    pub ships: [ShipModel; 4],
    pub sequence_tick: u32,
    pub rope_length: f32,
}
impl GameItem for AmbientDefaults {}
pub const AMBIENT_DEFAULTS: ItemKey<AmbientDefaults> =
    ItemKey::new("transport", "ambient_defaults", 1);

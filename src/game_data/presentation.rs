//! Source-backed presentation products. Indices select archive texture rows;
//! executable pointers and source locations never reach drawing code.
use super::{GameItem, ItemKey};

/// Startup registration order, also used by the static roof-detail selectors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoofModels {
    pub paths: [String; 20],
}
impl GameItem for RoofModels {}
pub const ROOF_MODELS: ItemKey<RoofModels> = ItemKey::new("render", "roof_models", 1);

#[derive(Clone, Debug, PartialEq)]
pub struct Trees {
    pub colors: [u32; 9],
    pub angles: [f32; 8],
    pub multipliers: [f32; 8],
}
impl GameItem for Trees {}
pub const TREES: ItemKey<Trees> = ItemKey::new("render", "trees", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PulseLights {
    pub rows: [PulseRow; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PulseRow {
    pub counter: u32,
    pub period: u32,
    pub level: i32,
    pub rising: bool,
    pub color: u32,
    pub size: u32,
}
impl GameItem for PulseLights {}
pub const PULSE_LIGHTS: ItemKey<PulseLights> = ItemKey::new("render", "pulse_lights", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LightHalos {
    pub thresholds: [u8; 16],
}
impl GameItem for LightHalos {}
pub const LIGHT_HALOS: ItemKey<LightHalos> = ItemKey::new("render", "light_halos", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Materials {
    pub available: [bool; 45],
}
impl GameItem for Materials {}
pub const MATERIALS: ItemKey<Materials> = ItemKey::new("render", "materials", 1);

#[derive(Clone, Debug, PartialEq)]
pub struct Stars {
    pub records: [[f32; 4]; 584],
}
impl GameItem for Stars {}
pub const STARS: ItemKey<Stars> = ItemKey::new("render", "stars", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppearanceMaterials {
    pub sign_back: [u32; 11],
    pub awning_trim: [u32; 11],
    pub sign_front: [u32; 11],
    pub banner_back: [u32; 11],
}
impl GameItem for AppearanceMaterials {}
pub const APPEARANCE_MATERIALS: ItemKey<AppearanceMaterials> =
    ItemKey::new("render", "appearance_materials", 1);

/// Models of the construction scaffold, one per scaffold shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaffoldModels {
    pub paths: [String; 12],
}
impl GameItem for ScaffoldModels {}
pub const SCAFFOLD_MODELS: ItemKey<ScaffoldModels> = ItemKey::new("render", "scaffold_models", 1);

/// The two opacity curves of the result fireworks. Each is indexed by a
/// particle's remaining life from -256, so it carries the 256 bytes the game
/// reaches before the curve itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FireworkFades {
    pub tables: [[u8; 512]; 2],
}
impl GameItem for FireworkFades {}
pub const FIREWORK_FADES: ItemKey<FireworkFades> = ItemKey::new("render", "firework_fades", 1);

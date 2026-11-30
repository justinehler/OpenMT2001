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

/// Street lights, industrial details and landscape models in descriptor order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaticModels {
    pub paths: [String; 17],
}
impl GameItem for StaticModels {}
pub const STATIC_MODELS: ItemKey<StaticModels> = ItemKey::new("render", "static_models", 1);

/// The scene models and texture collections registered at startup. Their order
/// decides texture cache hits and atlas placement, so it is kept as supplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupScene {
    pub furniture: [String; 4],
    pub players: [String; 30],
    pub details: [String; 24],
    pub map: String,
    pub landscape: [String; 8],
    pub tutor: [String; 3],
    pub industrial: [String; 8],
    pub buildings: Vec<String>,
    pub tree_trunk: String,
    /// Building, water and facade texture collections.
    pub collections: [String; 3],
}
impl GameItem for StartupScene {}
pub const STARTUP_SCENE: ItemKey<StartupScene> = ItemKey::new("render", "startup_scene", 1);

/// Texture handle the original substitutes for a missing facade slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FacadeFallback {
    pub handle: u32,
}
impl GameItem for FacadeFallback {}
pub const FACADE_FALLBACK: ItemKey<FacadeFallback> = ItemKey::new("render", "facade_fallback", 1);

/// Menu texture indices from the ten character records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterArt {
    pub badges: [u32; 10],
    pub portraits: [u32; 10],
    /// The outcome dialog's portrait word (0x48b560). It indexes the ten
    /// records unchecked, so the four positions after them are kept too.
    pub outcome_portraits: [u32; 14],
}
impl GameItem for CharacterArt {}
pub const CHARACTER_ART: ItemKey<CharacterArt> = ItemKey::new("render", "character_art", 1);

/// Control values of the scripted camera's two initial curves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraPaths {
    pub position: [u32; 12],
    pub lookat: [u32; 12],
}
impl GameItem for CameraPaths {}
pub const CAMERA_PATHS: ItemKey<CameraPaths> = ItemKey::new("camera", "initial_paths", 1);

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

/// How the airport's landing-light points are drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct LandingLights {
    pub color: u32,
    /// Half the width of each camera-facing square, in world units.
    pub size: f32,
    /// Added to each light point's height.
    pub y_offset: f32,
    pub depth_offset: f32,
}
impl GameItem for LandingLights {}
pub const LANDING_LIGHTS: ItemKey<LandingLights> = ItemKey::new("render", "landing_lights", 1);

/// What the game itself supplies for the city's four flashing lights; the other
/// two positions come from the flashing-light locator model.
#[derive(Clone, Debug, PartialEq)]
pub struct FlashingLights {
    /// Size of each camera-facing square, before the last light's own scale.
    pub size: f32,
    /// Added to the height of the two lights the locator model places.
    pub y_offset: f32,
    /// Positions of the third and fourth lights.
    pub placed: [[f32; 3]; 2],
}
impl GameItem for FlashingLights {}
pub const FLASHING_LIGHTS: ItemKey<FlashingLights> = ItemKey::new("render", "flashing_lights", 1);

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

/// Primary character colours shared by people meshes and strategic markers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerColors {
    pub primary: [u32; 10],
}
impl GameItem for OwnerColors {}
pub const OWNER_COLORS: ItemKey<OwnerColors> = ItemKey::new("render", "owner_colors", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkerColors {
    pub states: [u32; 3],
}
impl GameItem for MarkerColors {}
pub const MARKER_COLORS: ItemKey<MarkerColors> = ItemKey::new("render", "marker_colors", 1);

#[derive(Clone, Debug, PartialEq)]
pub struct StrategicGeometry {
    pub positions: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub scale: f32,
    pub translation: [f32; 2],
}
impl GameItem for StrategicGeometry {}
pub const STRATEGIC_GEOMETRY: ItemKey<StrategicGeometry> =
    ItemKey::new("render", "strategic_geometry", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrategicSelectors {
    pub business_order: [u32; 45],
    pub commodity_order: [u32; 32],
    pub business_count: u32,
    pub commodity_count: u32,
    pub default_colors: [u32; 4],
}
impl GameItem for StrategicSelectors {}
pub const STRATEGIC_SELECTORS: ItemKey<StrategicSelectors> =
    ItemKey::new("render", "strategic_selectors", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrategicModels {
    pub map: String,
    pub pavement: String,
}
impl GameItem for StrategicModels {}
pub const STRATEGIC_MODELS: ItemKey<StrategicModels> =
    ItemKey::new("render", "strategic_models", 1);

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

/// The six faces of a picking box, each as four of its eight corners in the
/// winding order the projected-box test culls by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickingBoxFaces {
    rows: [[usize; 4]; 6],
}
impl PickingBoxFaces {
    /// Accepts only a closed box: six different faces of four different
    /// corners, with every corner shared by three faces.
    pub fn new(rows: [[usize; 4]; 6]) -> Option<Self> {
        let mut uses = [0; 8];
        let mut faces = [0u8; 6];
        for (face, row) in faces.iter_mut().zip(rows) {
            for corner in row {
                *uses.get_mut(corner)? += 1;
                *face |= 1 << corner;
            }
            if face.count_ones() != 4 {
                return None;
            }
        }
        faces.sort_unstable();
        (uses == [3; 8] && faces.windows(2).all(|pair| pair[0] != pair[1])).then_some(Self { rows })
    }
    pub fn rows(&self) -> &[[usize; 4]; 6] {
        &self.rows
    }
    /// An invented table for synthetic boxes whose corner number holds one
    /// bit per axis, as the engine's own box corners do.
    #[cfg(any(test, feature = "test-support"))]
    pub fn authored() -> Self {
        Self::new([
            [5, 7, 3, 1],
            [7, 5, 4, 6],
            [2, 6, 4, 0],
            [7, 6, 2, 3],
            [3, 2, 0, 1],
            [5, 1, 0, 4],
        ])
        .expect("authored faces close a box")
    }
}
impl GameItem for PickingBoxFaces {}
pub const PICKING_BOX_FACES: ItemKey<PickingBoxFaces> =
    ItemKey::new("render", "picking_box_faces", 1);

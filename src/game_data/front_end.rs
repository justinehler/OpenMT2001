//! Panel, setup, notice and resource-name inputs of the front end. Text rows
//! are canonical language keys; no native address reaches a consumer.
use super::{GameItem, ItemKey};
use crate::executable::text::TextKey;

/// Resource names the game asks for, as the player's executable spells them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceNames(pub Vec<String>);
impl ResourceNames {
    pub fn require(&self, name: &str) -> Result<&str, String> {
        self.0
            .iter()
            .find(|found| *found == name)
            .map(String::as_str)
            .ok_or_else(|| format!("resource name {name} is not among the located names"))
    }
}
impl GameItem for ResourceNames {}
pub const AUCTION_EFFECT_NAMES: ItemKey<ResourceNames> =
    ItemKey::new("audio", "auction_effects", 1);
pub const ERA_MUSIC_NAMES: ItemKey<ResourceNames> = ItemKey::new("audio", "era_music", 1);
pub const RESULT_MUSIC_NAMES: ItemKey<ResourceNames> = ItemKey::new("audio", "result_music", 1);
pub const TRANSPORT_EFFECT_NAMES: ItemKey<ResourceNames> =
    ItemKey::new("audio", "transport_effects", 1);
pub const GAMEPLAY_EFFECT_NAMES: ItemKey<ResourceNames> =
    ItemKey::new("audio", "gameplay_effects", 1);

/// Cached sample resources requested when a city sound owner activates.
pub const PRELOAD_EFFECT_NAMES: ItemKey<ResourceNames> =
    ItemKey::new("audio", "cached_sample_preloads", 1);

/// The colour words shared by the interface panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelColors {
    pub colors: [u32; 18],
}
impl PanelColors {
    /// The panel body backing.
    pub fn body(&self) -> u32 {
        self.colors[14]
    }
}
impl GameItem for PanelColors {}
pub const PANEL_COLORS: ItemKey<PanelColors> = ItemKey::new("interface", "panel_colors", 1);

/// Selectable characters: labels, colour and generic texture selectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterRecords {
    pub rows: [CharacterRecord; 10],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterRecord {
    pub name: TextKey,
    pub description: TextKey,
    pub color: u32,
    pub token: u32,
    pub portrait: u32,
    /// Portrait button images in the table's order: normal, hover, held.
    pub buttons: [u32; 3],
}
impl GameItem for CharacterRecords {}
pub const CHARACTER_RECORDS: ItemKey<CharacterRecords> =
    ItemKey::new("players", "character_records", 1);

/// Host-setup objective controls in table order. Some versions have no row
/// for the objective kind without a modifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectiveOptions {
    pub rows: Vec<crate::skirmish::Rule>,
}
impl GameItem for ObjectiveOptions {}
pub const OBJECTIVE_OPTIONS: ItemKey<ObjectiveOptions> =
    ItemKey::new("setup", "objective_options", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrategicCamera {
    pub eye_offset: f32,
}
impl GameItem for StrategicCamera {}
pub const STRATEGIC_CAMERA: ItemKey<StrategicCamera> =
    ItemKey::new("interface", "strategic_camera", 1);

/// An executable literal notice (these are not language-bank rows).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub title: Vec<u8>,
    pub body: Vec<u8>,
}
impl GameItem for Notice {}
pub const INCOMPATIBLE_SAVE_NOTICE: ItemKey<Notice> =
    ItemKey::new("interface", "incompatible_save_notice", 1);
/// Not every version carries this notice.
pub const MISSING_LEVEL_NOTICE: ItemKey<Notice> =
    ItemKey::new("interface", "missing_level_notice", 1);

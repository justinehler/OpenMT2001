//! Interface text and image bindings from the player's executable.
use super::{GameItem, ItemKey};

/// Literals of the interface text built at process birth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextLiterals {
    /// Format of the version label; each game version carries its own.
    pub version: Vec<u8>,
    pub space: Vec<u8>,
    pub colors: [u32; 4],
}
impl GameItem for TextLiterals {}
pub const TEXT_LITERALS: ItemKey<TextLiterals> = ItemKey::new("interface", "text_literals", 1);

/// Archive name of the 640x480 interface image collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageCollection {
    pub path: Vec<u8>,
}
impl GameItem for ImageCollection {}
pub const IMAGE_COLLECTION: ItemKey<ImageCollection> =
    ItemKey::new("interface", "image_collection", 1);

/// Lines shown while a multiplayer map is transferred. Not every version of
/// the game carries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapTransferNotices {
    pub downloading: Vec<u8>,
    pub overwrite: Vec<u8>,
    pub missing: Vec<u8>,
    pub write_failed: Vec<u8>,
}
impl GameItem for MapTransferNotices {}
pub const MAP_TRANSFER_NOTICES: ItemKey<MapTransferNotices> =
    ItemKey::new("interface", "map_transfer_notices", 1);

/// Model archive name of each interface panel, by registration ordinal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelModels {
    pub primary: [Vec<u8>; 16],
    pub frontend: [Vec<u8>; 23],
    pub auction: [Vec<u8>; 7],
}
impl GameItem for PanelModels {}
pub const PANEL_MODELS: ItemKey<PanelModels> = ItemKey::new("interface", "panel_models", 1);

/// Distances and factors the panel constructors lay their children out with.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PanelMetrics {
    pub text_inset: f32,
    pub content_inset: f32,
    pub bottom_margin: f32,
    pub center_factor: f32,
    pub status_line_height: f32,
    pub edge_margin: f32,
    pub zero: f32,
    pub explanation_height: f32,
    pub explanation_top: f32,
    pub rights_button_top: f32,
    pub amount_inset: f32,
    pub title_top: f32,
    pub second_pair_top: f32,
    pub page_button_top: f32,
    pub columns_top: f32,
    pub row_advance: f32,
    pub business_final_top: f32,
    pub business_button_top: f32,
    pub business_row_gap: f32,
    pub business_navigation_top: f32,
    pub notice_offset: f32,
    pub row_height: f32,
    pub shared_title_height: f32,
    pub info_icon_inset: f64,
    pub prestige_bias: f64,
    pub info_scale: f64,
    /// Factor applied to the depth of every bound panel model vertex.
    pub model_depth_factor: f32,
}

/// One region of the main panel with its four colour words.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PanelRegion {
    /// Only the window region names a model part.
    pub name: Option<Vec<u8>>,
    pub colors: [u32; 4],
}

/// One mode button of the main panel.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PanelMode {
    pub name: Vec<u8>,
    pub image: u32,
    pub option: u32,
    pub button: u32,
    /// Canonical text identity.
    pub caption: u32,
}

/// Model region names the constructors look up.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PanelNames {
    pub overlay: Vec<u8>,
    pub previous: Vec<u8>,
    pub next: Vec<u8>,
    pub title_first: Vec<u8>,
    pub title_second: Vec<u8>,
    pub window: Vec<u8>,
    pub navigator_window: Vec<u8>,
    pub navigator_back: Vec<u8>,
}

/// Layout inputs of the navigator and main panel construction.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PanelLayout {
    pub metrics: PanelMetrics,
    pub regions: [PanelRegion; 6],
    pub modes: [PanelMode; 6],
    pub names: PanelNames,
    pub title_color: u32,
    pub currency_prefix_format: Vec<u8>,
    pub currency_suffix_format: Vec<u8>,
}
impl GameItem for PanelLayout {}
pub const PANEL_LAYOUT: ItemKey<PanelLayout> = ItemKey::new("interface", "panel_layout", 1);

/// Image and caption of one summary button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PanelInfo {
    pub image: u32,
    /// Canonical text identity.
    pub caption: u32,
}

/// Labels, images and category groups of the property panel. Text fields are
/// canonical identities; image fields index the interface image collection.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PropertyPanel {
    pub row_labels: [u32; 3],
    pub mode_captions: [u32; 3],
    pub mode_images: [u32; 3],
    pub info: [PanelInfo; 5],
    pub category_titles: [u32; 5],
    pub utility_categories: [u32; 4],
    pub other_categories: [u32; 4],
}
impl GameItem for PropertyPanel {}
pub const PROPERTY_PANEL: ItemKey<PropertyPanel> = ItemKey::new("interface", "property_panel", 1);

/// Float bit patterns of the transform a property descriptor is reset to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertyReset {
    pub transform: [u32; 12],
}
impl GameItem for PropertyReset {}
pub const PROPERTY_RESET: ItemKey<PropertyReset> = ItemKey::new("interface", "property_reset", 1);

/// Hover captions that the executable holds itself, outside the language bank,
/// for scene objects picked by descriptor kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescriptorCaptions {
    /// One caption for each of [`Self::KINDS`], in that order.
    pub rows: [Vec<u8>; 5],
}
impl DescriptorCaptions {
    pub const KINDS: [u16; 5] = [3, 5, 6, 9, 12];

    pub fn get(&self, kind: u16) -> Option<&[u8]> {
        let row = Self::KINDS.iter().position(|&known| known == kind)?;
        Some(&self.rows[row])
    }
}
impl GameItem for DescriptorCaptions {}
pub const DESCRIPTOR_CAPTIONS: ItemKey<DescriptorCaptions> =
    ItemKey::new("interface", "descriptor_captions", 1);

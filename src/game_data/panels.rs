//! Owned panel inputs. Indices are bounded selectors, never native pointers.
use super::{GameItem, ItemKey};

macro_rules! item {
    ($ty:ident, $key:ident, $name:literal, {$($field:ident: $value:ty),* $(,)?}) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $ty { $(pub $field: $value),* }
        impl GameItem for $ty {}
        pub const $key: ItemKey<$ty> = ItemKey::new("panel", $name, 1);
    };
}
item!(TextPalette, TEXT_PALETTE, "text_palette", { colors: [u32; 19] });
// The records' colour and badge are `presentation::OWNER_COLORS` and
// `CHARACTER_ART`; only the remaining panel columns are listed here.
item!(CharacterStyles, CHARACTER_STYLES, "character_styles", { rows: [CharacterStyle; 10] });
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterStyle {
    pub auction_portrait: u32,
    pub player_button: u32,
}
item!(BlockMembership, BLOCK_MEMBERSHIP, "block_membership", { categories: [u32; 8] });
item!(StrategicIcons, STRATEGIC_ICONS, "strategic_icons", { rows: [StrategicIcon; 17] });
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrategicIcon {
    pub texture: u32,
    pub label: crate::executable::text::TextKey,
    pub color: u32,
}
item!(AuctionFrames, AUCTION_FRAMES, "auction_frames", { characters: [[[u16; 2]; 3]; 10] });
// Font collection paths are `process::FONT_PATHS`, shared with the text manager.
item!(PanelResources, PANEL_RESOURCES, "panel_resources", {
    cursor: String, billboards: String, meshes: Vec<String>,
});
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReportRounding {
    pub bias: f64,
}
impl GameItem for ReportRounding {}
pub const REPORT_ROUNDING: ItemKey<ReportRounding> = ItemKey::new("panel", "report_rounding", 1);

item!(AuctionTimerLabels, AUCTION_TIMER_LABELS, "auction_timer_labels", { labels: [Vec<u8>;2] });
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UtilityProjections {
    pub factors: [f32; 3],
}
impl GameItem for UtilityProjections {}
pub const UTILITY_PROJECTIONS: ItemKey<UtilityProjections> =
    ItemKey::new("panel", "utility_projections", 1);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropertyReport {
    pub initial: f32,
}
impl GameItem for PropertyReport {}
pub const PROPERTY_REPORT: ItemKey<PropertyReport> = ItemKey::new("panel", "property_report", 1);

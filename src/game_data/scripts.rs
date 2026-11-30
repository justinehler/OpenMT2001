//! Numeric VM bindings, in engine-declared semantic order. All values are
//! supplied data; symbol names below are the existing script interface.
use super::{GameItem, ItemKey};

#[derive(Clone, Debug, PartialEq)]
pub struct NumericBindings {
    pub values: Vec<f32>,
}
impl GameItem for NumericBindings {}

pub const CAMERA: ItemKey<NumericBindings> = ItemKey::new("scripts", "camera", 1);
pub const TUTORIAL: ItemKey<NumericBindings> = ItemKey::new("scripts", "tutorial", 1);
pub const OBJECTIVES: ItemKey<NumericBindings> = ItemKey::new("scripts", "objectives", 1);

pub const CAMERA_SYMBOLS: &[&str] = &["BLOCKCAM", "BUILDINGCAM"];

pub const TUTORIAL_SYMBOLS: &[&str] = &[
    "TUT_TOGGLE_VIEW",
    "TUT_MPP_GREENBUTTON_6",
    "TUT_MPP_GREENBUTTON_1",
    "TUT_MPP_GREENBUTTON_3",
    "TUT_MPP_GREENBUTTON_2",
    "TUT_MPP_GREENBUTTON_4",
    "TUT_MPP_GREENBUTTON_5",
    "TUT_MPP_INFOBUTTON_1",
    "TUT_MPP_INFOBUTTON_2",
    "TUT_MPP_INFOBUTTON_3",
    "TUT_MPP_INFOBUTTON_4",
    "TUT_MPP_INFOBUTTON_5",
    "TUT_MPP_BLOCK_LANDRENT",
    "TUT_MPP_BLOCK_LEFT_TOGGLE",
    "TUT_MPP_BLOCK_RIGHT_TOGGLE",
    "TUT_MPP_BLOCK_BUYBLOCK",
    "TUT_BUILD_RIGHTS_BUTTON",
    "TUT_GAME_AUCTION_STARTTIMER",
    "TUT_AUCTION_TIMER_PANEL",
    "TUT_BEGINAUCTION",
    "TUT_ENDAUCTION",
    "TUT_AUCTION_50",
    "TUT_AUCTION_100",
    "TUT_AUCTION_500",
    "TUT_MYGO",
    "TUT_AUCTION_PASS",
    "TUT_AUCTION_PULLOUT",
    "TUT_MPP_BUILDING_LEFT_TOGGLE",
    "TUT_MPP_BUILDING_RIGHT_TOGGLE",
    "TUT_HYPERLINK",
    "TUT_AERIAL_BUSINESS_LOCATOR",
    "TUT_AERIAL_LOCATOR_LISTMYBUSINESS",
    "TUT_AERIAL_BUTTON_2",
    "TUT_AERIAL_BUTTON_3",
    "TUT_AERIAL_BUTTON_4",
    "TUT_AERIAL_INFOBUTTON_1",
    "TUT_AERIAL_INFOBUTTON_2",
    "TUT_AERIAL_INFOBUTTON_3",
    "TUT_AERIAL_INFOBUTTON_4",
    "TUT_AERIAL_INFOBUTTON_5",
    "TUT_AERIAL_INFOBUTTON_6",
    "TUT_BUILD_SELECT_TYPE",
    "TUT_BUILD_SELECT_USE",
    "TUT_BUILD_SELECT_BACK_DRAG_BUTTON",
    "TUT_BUILD_SELECT_BACK_DRAG_TEXT",
    "TUT_BUILD_CHANGE_DESIGN",
    "TUT_BUILD_CHANGE_FLOOR",
    "TUT_BUILD_QUALITY_LOW",
    "TUT_BUILD_QUALITY_MED",
    "TUT_BUILD_QUALITY_HIGH",
    "TUT_BUILD_ACCEPT",
    "TUT_BUILD_CANCEL",
    "TUT_BUILD_PANEL",
    "TUT_END_BUILD",
    "TUT_BUILD_BACKREGION0",
    "TUT_BUILD_BACKREGION1",
    "TUT_BUILD_BACKREGION2",
    "TUT_MPP_BUILDING_REFURBISH",
    "TUT_MPP_BUILDING_DEMOLISH",
    "TUT_MPP_BUILDING_REFURBISH_LIST",
    "TUT_BAP_PLUS_BUTTON_1",
    "TUT_BAP_MINUS_BUTTON_1",
    "TUT_BAP_PLUS_BUTTON_2",
    "TUT_BAP_MINUS_BUTTON_2",
    "TUT_BAP_OK_BUTTON",
];

pub const OBJECTIVE_SYMBOLS: &[&str] = &[
    "OBJECTIVE_FIRST_TO_BE_MAYOR",
    "OBJECTIVE_WEAKEST_LINK",
    "OBJECTIVE_PROFIT",
    "OBJECTIVE_PAPERWEALTH_BY_DATE",
    "OBJECTIVE_PAPERWEALTH_BY_AMOUNT",
    "OBJECTIVE_SALES",
];
/// Source-owned definition fields. Activity includes the native padding bytes
/// because the existing runtime/save row retains them across script overrides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommodityDefinition {
    pub ordinal: u32,
    pub label: crate::executable::text::NativeTextRow,
    pub short_label: crate::executable::text::NativeTextRow,
    pub metadata: u32,
    pub activity: [u8; 4],
    pub value: f32,
    pub markup: f32,
}
impl CommodityDefinition {
    pub fn encode(self) -> [u8; 28] {
        let mut row = [0; 28];
        for (offset, value) in [
            (0, self.ordinal),
            (4, self.label.0),
            (8, self.short_label.0),
            (12, self.metadata),
            (20, self.value.to_bits()),
            (24, self.markup.to_bits()),
        ] {
            row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        row[16..20].copy_from_slice(&self.activity);
        row
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct CommodityDefaults {
    pub rows: [CommodityDefinition; 32],
}
impl GameItem for CommodityDefaults {}
pub const COMMODITY_DEFAULTS: ItemKey<CommodityDefaults> =
    ItemKey::new("scripts", "commodity_defaults", 1);

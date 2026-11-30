//! Numeric VM bindings, in engine-declared semantic order. All values are
//! supplied data; symbol names below are the existing script interface.
use super::{GameItem, ItemKey};

#[derive(Clone, Debug, PartialEq)]
pub struct NumericBindings {
    pub values: Vec<f32>,
}
impl GameItem for NumericBindings {}

/// Script event of each decade's introduction, 1940 first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EraIntroductions {
    pub names: [String; 5],
}
impl GameItem for EraIntroductions {}
pub const ERA_INTRODUCTIONS: ItemKey<EraIntroductions> =
    ItemKey::new("scripts", "era_introductions", 1);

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

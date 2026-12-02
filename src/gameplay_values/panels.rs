//! Panel layout, colour, animation and report parameters.
use crate::{
    executable::text::TextKey,
    game_data::panels::{
        AuctionFrames, BlockMembership, CharacterStyle, CharacterStyles, PropertyReport,
        ReportRounding, StrategicIcon, StrategicIcons, TextPalette, UtilityProjections,
    },
};

/// Rounding bias added before truncating report percentages to whole numbers.
pub const REPORT_ROUNDING: ReportRounding = ReportRounding { bias: 0.005 };

/// Projection multipliers for the three forecast horizons in utility reports.
pub const UTILITY_PROJECTIONS: UtilityProjections = UtilityProjections {
    factors: [0.25, 0.5, 0.75],
};

/// Starting accumulator value when summing a property's business profit rows.
pub const PROPERTY_REPORT: PropertyReport = PropertyReport { initial: 0.0 };

/// Nineteen ARGB text and panel colours used across interface panels.
pub const TEXT_PALETTE: TextPalette = TextPalette {
    colors: [
        0xffff_ffff,
        0xff00_0000,
        0xffff_0000,
        0xff28_8be1,
        0xff00_ff00,
        0xffff_ff00,
        0xffff_8080,
        0xffc5_edbb,
        0xff64_6464,
        0xff6e_d1e1,
        0xffe5_6464,
        0xffce_5542,
        0xffbe_bebe,
        0xff76_e1fd,
        0xbb00_0a28,
        0xff1f_2f70,
        0xff3a_fd87,
        0xff01_762f,
        0xff80_8080,
    ],
};

/// Auction portrait and player button texture indices for the ten characters.
pub const CHARACTER_STYLES: CharacterStyles = CharacterStyles {
    rows: [
        CharacterStyle {
            auction_portrait: 147,
            player_button: 241,
        },
        CharacterStyle {
            auction_portrait: 144,
            player_button: 253,
        },
        CharacterStyle {
            auction_portrait: 150,
            player_button: 229,
        },
        CharacterStyle {
            auction_portrait: 153,
            player_button: 217,
        },
        CharacterStyle {
            auction_portrait: 156,
            player_button: 221,
        },
        CharacterStyle {
            auction_portrait: 159,
            player_button: 225,
        },
        CharacterStyle {
            auction_portrait: 162,
            player_button: 233,
        },
        CharacterStyle {
            auction_portrait: 165,
            player_button: 249,
        },
        CharacterStyle {
            auction_portrait: 168,
            player_button: 237,
        },
        CharacterStyle {
            auction_portrait: 171,
            player_button: 245,
        },
    ],
};

/// Eight category indices included in the block report membership list.
pub const BLOCK_MEMBERSHIP: BlockMembership = BlockMembership {
    categories: [39, 42, 35, 2, 4, 17, 43, 44],
};

/// Seventeen strategic-map icons: texture index, canonical label key and ARGB tint.
pub const STRATEGIC_ICONS: StrategicIcons = StrategicIcons {
    rows: [
        StrategicIcon {
            texture: 0xcb,
            label: TextKey(0x8e1),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xcc,
            label: TextKey(0x905),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xcd,
            label: TextKey(0x935),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xce,
            label: TextKey(0x8d1),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xcf,
            label: TextKey(0x8d9),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xd0,
            label: TextKey(0x959),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xd1,
            label: TextKey(0x8ed),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xd2,
            label: TextKey(0x921),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xd3,
            label: TextKey(0x94d),
            color: 0xff80_8080,
        },
        StrategicIcon {
            texture: 0xd4,
            label: TextKey(0x969),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd5,
            label: TextKey(0x8cd),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd6,
            label: TextKey(0x919),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd7,
            label: TextKey(0x97d),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd8,
            label: TextKey(0x92d),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd8,
            label: TextKey(0x8d5),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd8,
            label: TextKey(0x91d),
            color: 0xff92_a686,
        },
        StrategicIcon {
            texture: 0xd8,
            label: TextKey(0x96d),
            color: 0xff92_a686,
        },
    ],
};

/// Start and end animation frame numbers for each of the ten auction actors
/// across their three poses.
pub const AUCTION_FRAMES: AuctionFrames = AuctionFrames {
    characters: [
        [[1, 20], [21, 70], [71, 170]],
        [[1, 20], [21, 55], [56, 126]],
        [[1, 40], [41, 89], [90, 260]],
        [[1, 20], [21, 55], [56, 179]],
        [[1, 20], [21, 70], [71, 219]],
        [[1, 20], [21, 69], [70, 203]],
        [[1, 20], [21, 69], [70, 219]],
        [[1, 20], [21, 69], [70, 209]],
        [[1, 20], [21, 53], [54, 170]],
        [[1, 20], [21, 70], [71, 239]],
    ],
};

/// Salmon separator shared by report lists.
pub const REPORT_SUBTOTAL_RULE_COLOR: u32 = 0xffe55f49;

/// Shared side-button backing images: normal, selected, hover and disabled.
pub const SIDE_BUTTON_IMAGES: [usize; 4] = [191, 192, 193, 194];

/// Name and cash offsets from the participant plate edges (0x414f90).
pub const AUCTION_PARTICIPANT_TEXT_INSET: f32 = 2.;

/// Shared Commission Poll caption and list offsets from the main frame.
pub const POLL_CAPTION_TOP: f32 = 5.;
pub const POLL_CAPTION_BOTTOM: f32 = 40.;
pub const POLL_BODY_TOP: f32 = 50.;
pub const POLL_SUMMARY_BOTTOM_INSET: f32 = 10.;
/// Height of the Poll results heading band.
pub const POLL_HEADING_HEIGHT: f32 = 10.;

/// Font manager spacing and baseline used by strategic label widgets.
pub const STRATEGIC_LABEL_GAP: i32 = -1;
pub const STRATEGIC_LABEL_BASELINE: i32 = 0;

/// World-overlay label bounds and category admission at panel construction.
pub const WORLD_FRAME_BOUNDS: [f32; 4] = [0., 0., 1., 1.];
pub const WORLD_LABEL_BOUNDS: [f32; 4] = [0., 0., 200., 40.];
pub const WORLD_ALWAYS_LABEL_CATEGORY: usize = 41;
pub const WORLD_LAST_LABEL_TITLE: i32 = 45;
pub const WORLD_MARKER_IMAGE: u32 = 91;
/// Property icon positions, indexed by the number of icons in the group.
pub const WORLD_ICON_POSITIONS: [&[[f32; 2]]; 6] = [
    &[],
    &[[0., 0.]],
    &[[-8., 0.], [8., 0.]],
    &[[-13., 0.], [13., 0.], [0., 0.]],
    &[[-8., -8.], [8., -8.], [8., 8.], [-8., 8.]],
    &[[-8., -8.], [8., -8.], [-13., 8.], [13., 8.], [0., 8.]],
];
pub const WORLD_UNOWNED_COLOR: u32 = 0xff808080;
pub const WORLD_CLEAR_COLOR: u32 = 0xffffffff;

pub const VOTING_ROWS: usize = 6;
pub const VOTING_PERCENT_INSET: f32 = 3.;
pub const VOTING_PERCENT_HEIGHT: f32 = 15.;
pub const VOTING_COUNT_Y: f32 = -4.;
pub const VOTING_BUTTON_TEXT: u32 = 0x59b;
pub const VOTING_TITLE_TEXT: u32 = 0x603;
pub const VOTING_NOTICE_TEXT: [u32; 2] = [0x606, 0x607];
pub const VOTING_NOTICE_MODE: u32 = 2;
pub const VOTING_DURATION: u32 = 750;
pub const VOTING_FONTS: [u32; 5] = [2, 0, 1, 3, 1];
pub const PANEL_CENTER_STYLE: u32 = 4;
pub const PANEL_KEEP_STYLE_OFFSET: i32 = -999;
/// Clock construction region, text and image parameters.
pub const CLOCK_ASSET_REGION_ORDER: [usize; 12] = [3, 0, 2, 6, 7, 8, 10, 11, 12, 1, 9, 13];
pub const CLOCK_LABEL_LAYOUT: [(usize, u32); 3] = [(7, 3), (8, 3), (5, 4)];
pub const CLOCK_TEXT_INSET: i32 = 4;
pub const CLOCK_TEXT_FONT: u32 = 2;
pub const CLOCK_ICON_FONT: u32 = 3;
pub const CLOCK_ICON_MODE: u32 = 3;
pub const CLOCK_ICON_STYLE: u32 = 4;
pub const CLOCK_CHANCE_IMAGES: [usize; 4] = [285; 4];
pub const CLOCK_CASH_INVALID: f32 = -1.;
pub const CLOCK_ICON_LAYOUT: [(usize, [usize; 4], Option<u32>, Option<u32>); 3] = [
    (10, [82, 84, usize::MAX, 83], Some(1115), None),
    (3, [usize::MAX; 4], None, Some(1141)),
    (11, [285; 4], None, Some(1489)),
];

/// Bottom-navigation source layout and control parameters.
pub const BOTTOM_REGIONS: [u32; 2] = [0, 3];
pub const BOTTOM_CONTROL_SHIFTS: [f32; 3] = [0., 75., -37.];
pub const BOTTOM_CONTROL_IMAGES: [[usize; 4]; 3] = [
    [117, 115, usize::MAX, 116],
    [191, 193, 17, 192],
    [191, 193, 17, 192],
];
pub const BOTTOM_FAST_IMAGES: [usize; 4] = [193, 191, 17, 194];
pub const BOTTOM_SPEED_ALTERNATE_IMAGES: [usize; 2] = [194, 192];
pub const BOTTOM_OVERLAYS: [Option<usize>; 3] = [None, Some(303), Some(65)];
pub const BOTTOM_MANAGER_CAPTION: u32 = 1681;
pub const BOTTOM_MODE_CAPTIONS: [u32; 2] = [1142, 1143];
pub const BOTTOM_SPEED_CAPTIONS: [u32; 2] = [1144, 1145];
pub const BOTTOM_STRATEGIC_MODE: u32 = 3;
pub const BOTTOM_CONTROL_MODE: u32 = 3;

pub const EVENT_ROWS: usize = 5;
pub const EVENT_LABELS: usize = EVENT_ROWS * 2 + 1;
pub const EVENT_TEXT_ORDER: [usize; EVENT_LABELS] = [10, 1, 0, 3, 2, 5, 4, 7, 6, 9, 8];
pub const EVENT_GREEN_TEXT: u32 = 1491;
pub const EVENT_BODY_TEXT: u32 = 1496;
pub const EVENT_TITLE_TEXT: u32 = 1501;
pub const EVENT_TEXT_INSET: f32 = 3.;
pub const EVENT_GREEN_COLOR: u32 = 0xff01762f;
pub const EVENT_BODY_COLOR: u32 = 0x80000d5a;
pub const PANEL_TITLE_COLORS: [u32; 4] = [0xff909090, 0xff909090, 0x80909090, 0x80909090];
pub const EVENT_FONT: u32 = 3;
pub const PANEL_LEFT_STYLE: u32 = 3;
pub const EVENT_POSITION: [f32; 2] = [0., -100.];

pub const INPUT_CARET_COLOR: u32 = 0xffffffff;
pub const INPUT_BUFFER_LIMIT: usize = 128;
pub const CHAT_FONT: u32 = 3;
pub const CHAT_RECIPIENTS: usize = 6;
pub const CHAT_ICON_SLOTS: usize = 5;
pub const CHAT_INPUT_WIDTH: i32 = 230;
pub const CHAT_INPUT_LENGTH: i32 = 215;
pub const CHAT_LABEL_TEXT: [u32; 2] = [0x5c9, 0x5ca];
pub const CHAT_ACTION_TEXT: [u32; 2] = [0x5cb, 0x6e1];
pub const CHAT_ACTION_KEYS: [u32; 7] = [0, 2, 3, 4, 5, 6, 7];
pub const CHAT_ENABLED_CONTROLS: [u32; 6] = [0x4f, 0x50, 0x51, 0x52, 0x53, 0x54];
pub const CHAT_ENABLED_TREE: u32 = 0x55;

pub const VOTING_HIT_MODE: u32 = 1;

pub const LOCATOR_TEXTS: usize = 17;
pub const LOCATOR_REGIONS: usize = 32;
pub const LOCATOR_FONT: u32 = 3;
/// Embedded text index, retained region, alignment, X/Y inset, language id.
pub const LOCATOR_LABEL_LAYOUT: [(usize, usize, u32, i32, i32, Option<u32>); 13] = [
    (1, 5, 3, 4, -2, None),
    (3, 8, 4, 0, 0, Some(0x58d)),
    (5, 10, 4, 0, 0, Some(0x58f)),
    (6, 11, 1, 0, 0, Some(0x590)),
    (7, 12, 1, 0, 0, Some(0x591)),
    (8, 13, 4, 0, 0, Some(0x592)),
    (9, 14, 4, 0, 0, Some(0x593)),
    (11, 16, 4, 0, 0, Some(0x594)),
    (12, 17, 4, 0, 0, Some(0x594)),
    (13, 18, 4, 0, 0, Some(0x594)),
    (14, 19, 4, 0, 0, Some(0x594)),
    (15, 24, 4, 0, 0, Some(0x595)),
    (16, 27, 4, 0, 0, Some(0x595)),
];
pub const LOCATOR_CONTROL_REGIONS: [usize; 10] = [3, 4, 21, 22, 23, 25, 26, 28, 30, 31];
/// Normal, pressed, disabled, hover image ordinals.
pub const LOCATOR_CONTROL_IMAGES: [[Option<usize>; 4]; 10] = [
    [Some(0x61), Some(0x63), None, Some(0x62)],
    [Some(0x65), Some(0x67), None, Some(0x66)],
    [Some(0x4f), Some(0x51), None, Some(0x50)],
    [Some(0x55), Some(0x57), Some(0x8f), Some(0x56)],
    [Some(0x61), Some(0x63), None, Some(0x62)],
    [Some(0x65), Some(0x67), None, Some(0x66)],
    [Some(0x61), Some(0x63), None, Some(0x62)],
    [Some(0x65), Some(0x67), None, Some(0x66)],
    [Some(0x76), Some(0x78), Some(0x79), Some(0x77)],
    [Some(0x7a), Some(0x7c), Some(0x7d), Some(0x7b)],
];
pub const LOCATOR_CONTROL_TEXT: [Option<u32>; 10] = [
    None,
    None,
    Some(0x59b),
    Some(0x59e),
    None,
    None,
    None,
    None,
    None,
    None,
];
pub const LOCATOR_CONTROL_MODE: u32 = 3;
pub const LOCATOR_RENT_MODE: u32 = 4;
pub const LOCATOR_RATIO_TEXT: [u32; 2] = [0x21, 0x20];
pub const LOCATOR_COMPOSITE_IMAGES: [Option<usize>; 4] = [Some(93), Some(95), None, Some(94)];
pub const LOCATOR_COMPOSITE_DEPTH: f32 = 0.2;
pub const LOCATOR_COMPOSITE_CAPACITY: usize = 512;
pub const LOCATOR_METRIC_LABELS: [usize; 4] = [11, 12, 13, 14];
pub const LOCATOR_METRIC_REGIONS: [usize; 4] = [16, 17, 18, 19];
pub const LOCATOR_RATIO_LABELS: [usize; 2] = [15, 16];
pub const LOCATOR_RATIO_REGIONS: [usize; 2] = [24, 27];
// Card construction and action parameters.
pub const CARD_FONTS: [u32; 2] = [3, 0];
pub const CARD_TITLE_TEXT: u32 = 0x46e;
pub const CARD_BODY_GAP: i8 = 2;
pub const CARD_ACTION_KEYS: [u32; 4] = [1, 2, 0, 3];
pub const CARD_SKIN_ORDER: [usize; 4] = [0, 1, 0, 2];
pub const CARD_ACTION_TEXT: [u32; 4] = [1487, 1485, 1127, 1486];
pub const CARD_BUTTON_FONT: u32 = 3;
pub const CARD_BUTTON_MODE: u32 = 3;
pub const CARD_HIT_MODE: u32 = 1;
pub const CARD_LAST_POSITIVE_OPERATION: i32 = 6;

// Primary modal setup and queue parameters.
pub const PROMPT_BODY_WEIGHT: f32 = 3.;
pub const PROMPT_BODY_SCALE: f32 = 0.25;
pub const PROMPT_BODY_INSET: f32 = 2.;
pub const PROMPT_TEXT_OFFSET: i32 = 4;
pub const PROMPT_FONTS: [u32; 2] = [3, 0];
pub const PROMPT_BODY_GAP: i8 = 2;
pub const PROMPT_BUTTON_KEYS: [u32; 4] = [3, 2, 1, 0];
pub const PROMPT_BUTTON_MODE: u32 = 3;
pub const PROMPT_BUTTON_FONT: u32 = 3;
pub const PROMPT_ENABLED_CONTROLS: [u32; 3] = [0, 1, 2];
pub const PROMPT_TIMEOUT: i32 = 1000;
pub const PROMPT_HIDE_ACTION_LIMIT: u32 = 3;
pub const PROMPT_ANIMATION_STEP: f32 = 0.05;
/// Comparison layout regions in constructor order, indexed in the supplied model.
pub const COMPARISON_REGIONS: [u32; 51] = [
    18, 13, 14, 15, 16, 17, 25, 20, 21, 22, 23, 24, 32, 27, 28, 29, 30, 31, 39, 34, 35, 36, 37, 38,
    46, 41, 42, 43, 44, 45, 53, 48, 49, 50, 51, 52, 59, 60, 61, 62, 63, 64, 4, 5, 54, 65, 66, 56,
    67, 57, 58,
];
pub const COMPARISON_CONTROL_REGIONS: [usize; 9] = [36, 37, 38, 39, 40, 41, 45, 46, 49];
pub const COMPARISON_CONTROL_IMAGES: [[usize; 4]; 3] = [
    [97, 99, usize::MAX, 98],
    [101, 103, usize::MAX, 102],
    [88, 90, usize::MAX, 89],
];
pub const COMPARISON_TOGGLE_IMAGES: [usize; 2] = [72, 71];
pub const COMPARISON_FRAME_TARGETS: [i32; 2] = [1, 10];
pub const COMPARISON_TEXT_FONT: u32 = 3;
pub const COMPARISON_NAME_INSET: f32 = 13.;
pub const COMPARISON_NAME_STYLE: u32 = 3;
pub const COMPARISON_AMOUNT_STYLE: u32 = 5;
pub const COMPARISON_CAPTION_STYLE: u32 = 4;
pub const COMPARISON_NAME_WIDTH_IMAGE: usize = 110;
pub const COMPARISON_TUTORIALS: [u32; 3] = [77, 78, 76];

pub const BUILD_OWNER_SPAN: u32 = 0x790;
pub const BUILD_STAGE_OFFSETS: [f32; 4] = [4., 7., 10., 13.];
pub const BUILD_CONTROL_MODE: u32 = 3;
pub const BUILD_TITLE_INSET: f32 = 10.;
pub const BUILD_BUTTON_TOP: f32 = 235.;
pub const BUILD_LINE_HEIGHT: f32 = 14.;
pub const BUILD_TAB_RIGHT_INSET: f32 = 22.;
pub const BUILD_TAB_ADVANCE: f32 = 28.;
pub const BUILD_CATALOG_TOP: f32 = 28.;
pub const BUILD_CATALOG_HEIGHT_SUBTRACTIONS: [f32; 3] = [126., 8., 39.];
pub const BUILD_PRODUCTS_HEIGHT_SUBTRACTIONS: [f32; 3] = [84., 8., 42.];
pub const BUILD_PRODUCTS_TOP: f32 = 74.;
pub const BUILD_DIMENSIONS_TOP: f32 = 56.;
pub const BUILD_DIMENSIONS_HEIGHT: f32 = 35.;
pub const BUILD_KIND_HEIGHT: f32 = 35.;
pub const BUILD_FOOTPRINT_TOP: f32 = 84.;
pub const BUILD_FLOOR_SLIDER_TOP: f32 = 113.;
pub const BUILD_FLOOR_HEADING_TOP: f32 = 98.;
pub const BUILD_TIME_TOP: f32 = 214.;
pub const BUILD_DESIGN_SLIDER_TOP: f32 = 171.;
pub const BUILD_DESIGN_TOP: f32 = 157.;
pub const BUILD_STOCK_TOP: f32 = 128.;
pub const BUILD_QUALITY_TOP: f32 = 141.;
pub const BUILD_QUALITY_LEFT: [f32; 3] = [10., 60., 110.];
pub const BUILD_QUALITY_TEXT_WIDTH: f32 = 100.;
pub const BUILD_HEADER_TOP: f32 = 184.;
pub const BUILD_QUOTE_TOP: f32 = 200.;
pub const BUILD_ARROW_TOP: [f32; 3] = [45., 73., 101.];
pub const BUILD_ARROW_INSET: f32 = 4.;
pub const BUILD_ARROW_FIRST_BOTTOM_INSET: f32 = 3.;
pub const BUILD_CATALOG_BOTTOM_INSET: f32 = 4.;
pub const BUILD_PROFILE_INSET: [f32; 2] = [2., 1.];
pub const BUILD_PROFILE_GAP: i8 = 2;
pub const BUILD_PROFILE_HORIZONTAL: i32 = -1;
pub const BUILD_PROFILE_LIMIT: usize = 256;
pub const BUILD_PRODUCTS_CAPACITY: usize = 6;
pub const BUILD_INDICATOR_INSET: i32 = 2;
pub const BUILD_INDICATOR_MINIMUM: f32 = 15.;
pub const BUILD_INDICATOR_INITIAL_EXTENT: f32 = 10.;
pub const BUILD_SLIDER_MAXIMUM: f32 = 1.;
pub const BUILD_TEXT_FONT: u32 = 3;
pub const BUILD_TITLE_FONT: u32 = 1;
pub const BUILD_BUTTON_FONT: u32 = 2;
pub const BUILD_QUALITY_FONT: u32 = 0;
pub const BUILD_HEADING_COLOR_INDEX: u32 = 16;
pub const BUILD_VALUE_COLOR_INDEX: u32 = 0;
pub const BUILD_CATALOG_COLOR_INDEX: u32 = 9;
pub const BUILD_VALUE_BACKGROUND: u32 = 0xff000a48;
pub const BUILD_TEXT_IDS: [u32; 15] = [
    1436, 1511, 1512, 1513, 1514, 1515, 1516, 1518, 1520, 1656, 1655, 1657, 1521, 1517, 1519,
];
pub const BUILD_CATALOG_TEXT_GAP: i8 = 2;
pub const BUILD_CATALOG_STYLES: [[i32; 3]; 2] = [[0, 0, 3], [2, 3, 3]];
pub const BUILD_INDICATOR_ARROW_IMAGES: [[[usize; 4]; 2]; 2] = [
    [[97, 99, 100, 98], [101, 103, 104, 102]],
    [[105, 107, 108, 106], [93, 95, 96, 94]],
];
pub const BUILD_LOCKED_CATALOG_RESET: i32 = 999;
pub const BUILD_KIND_TEXT_IDS: [u32; 3] = [860, 859, 861];
pub const BUILD_TITLE_ID_DELTA: u32 = 3;
pub const BUILD_MAIN_MODE: u32 = 1;

pub const REPORT_OWNER_SPAN: u32 = 0x76a4;
pub const REPORT_TEXT_FONT: u32 = 3;
/// Embedded text slot, region, alignment, horizontal inset, resource identity.
pub const REPORT_HEADERS: [[u32; 5]; 14] = [
    [1, 3, 3, 4, 0],
    [4, 7, 5, 0, 1],
    [5, 8, 4, 0, 0x58d],
    [6, 9, 4, 0, 0x5be],
    [7, 10, 4, 0, 0x5bf],
    [8, 11, 4, 0, 0x5c0],
    [9, 12, 4, 0, 0x5c1],
    [10, 13, 4, 0, 0x5c2],
    [11, 14, 4, 0, 0x5c3],
    [12, 22, 3, 0, 0x5c4],
    [13, 23, 4, 0, 0x5c5],
    [14, 24, 4, 0, 0x5c6],
    [15, 25, 4, 0, 0x5c7],
    [16, 26, 4, 0, 0x5c8],
];
pub const REPORT_ROW_FRACTION: f32 = 1.0 / 6.0;
pub const REPORT_DROPDOWN_LIMIT: usize = 512;
pub const REPORT_DROPDOWN_DEPTH: f32 = 0.2;
pub const REPORT_DROPDOWN_INSET: f32 = 2.;
pub const REPORT_DROPDOWN_STYLE: [i32; 4] = [105, 107, -1, 106];
pub const REPORT_INITIAL_BUTTONS: [[u32; 7]; 4] = [
    [0, 28, 79, 81, u32::MAX, 80, 0x59b],
    [1, 29, 85, 87, 143, 86, 0x59e],
    [8, 4, 97, 99, u32::MAX, 98, 0],
    [9, 5, 101, 103, u32::MAX, 102, 0],
];
pub const REPORT_DETAIL_IMAGES: [[i32; 4]; 2] = [[118, 120, 121, 119], [122, 124, 125, 123]];
pub const REPORT_DETAIL_REGION_STARTS: [usize; 2] = [42, 54];
pub const REPORT_DETAIL_SLOT_STARTS: [u32; 2] = [10, 22];
pub const REPORT_HIGHLIGHT_SLOT: u32 = 34;
pub const REPORT_HIGHLIGHT_MODE: u32 = 2;
pub const REPORT_DETAIL_MODE: u32 = 4;
pub const REPORT_CONTROL_MODE: u32 = 3;
pub const REPORT_CONTROL_CAPTION_STYLE: u32 = 4;
pub const REPORT_VALUE_FIRST_CELL: usize = 22;
pub const REPORT_PRODUCT_ROWS: usize = 6;
pub const REPORT_VALUE_COLUMN_ORDER: [usize; 6] = [1, 2, 6, 3, 4, 5];
pub const REPORT_VALUE_REGIONS: [usize; 7] = [15, 16, 17, 18, 19, 20, 21];
pub const REPORT_COMMODITY_WIDTH: f32 = 20.;
pub const REPORT_COMMODITY_INSET: i32 = 20;
pub const REPORT_VALUE_PITCH: i32 = 17;
pub const REPORT_VALUE_SCROLL: i32 = 2;
pub const REPORT_TOTAL_ORDER: [[usize; 3]; 4] =
    [[3, 16, 26], [0, 13, 23], [1, 14, 24], [2, 15, 25]];
pub const REPORT_VALUE_STYLE: u32 = 1;
pub const REPORT_COMMODITY_STYLE: u32 = 0;
pub const REPORT_TOTAL_STYLE: u32 = 4;
pub const REPORT_COLUMN_LABEL_CELLS: [usize; 3] = [17, 18, 19];
pub const REPORT_COLUMN_LABEL_REGIONS: [usize; 3] = [31, 34, 37];
pub const REPORT_COLUMN_MODULI: [u32; 3] = [2, 3, 3];
pub const REPORT_COLUMN_REVERSE_STEP: u32 = 2;
pub const REPORT_COLUMN_FORWARD_STEP: u32 = 4;
pub const REPORT_CLOSE_TUTORIAL: u32 = 53;
pub const REPORT_EDIT_TUTORIAL: u32 = 7;
pub const BUILD_ADJUSTMENT_HEADING_STYLE: u32 = 0;
pub const CITY_BACKINGS: usize = 6;
pub const CITY_CONTROL_MODE: u32 = 3;
pub const CITY_SELECTOR_MODE: u32 = 4;
pub const CITY_FONT: u32 = 3;
pub const CITY_TITLE_FONT: u32 = 1;
pub const CITY_TITLE_INSET: f32 = 8.;
pub const CITY_LIST_MARGIN: f32 = 50.;
pub const CITY_HEADER_TOP: f32 = 5.;
pub const CITY_HEADER_BOTTOM: f32 = 40.;
pub const CITY_HEADER_GAP: f32 = 10.;
pub const CITY_LIST_GAP: i8 = 2;
pub const CITY_PRIMARY_STYLE: u32 = 0;
pub const CITY_SECONDARY_STYLE: u32 = 2;
pub const CITY_LIST_INSET: i32 = 3;
pub const CITY_ARROW_SIZE_IMAGE: usize = 105;
pub const CITY_DIVIDER_IMAGE: usize = 76;
pub const CITY_UP_IMAGES: [Option<usize>; 4] = [Some(105), Some(107), None, Some(106)];
pub const CITY_DOWN_IMAGES: [Option<usize>; 4] = [Some(93), Some(95), None, Some(94)];
pub const CITY_INDICATOR_IMAGES: [[Option<usize>; 4]; 2] = [
    [Some(105), Some(107), Some(108), Some(106)],
    [Some(93), Some(95), Some(96), Some(94)],
];
pub const CITY_INDICATOR_EXTENT: f32 = 10.;
pub const CITY_INDICATOR_MARGIN: i32 = 2;
pub const CITY_INDICATOR_MINIMUM: f32 = 15.;
pub const CITY_DESCRIPTION_COUNT: usize = 8;
pub const CITY_DESCRIPTION_Y: [f32; 8] = [43., 57., 93., 107., 153., 167., 213., 227.];
pub const CITY_DESCRIPTION_HEIGHT: [f32; 2] = [30., 80.];
pub const CITY_DESCRIPTION_TEXT: [u32; 8] = [13, 14, 15, 16, 17, 18, 1801, 1441];
pub const CITY_DESCRIPTION_LEFT: f32 = 40.;
pub const CITY_DESCRIPTION_WIDTH_INSET: f32 = 38.;
pub const CITY_SELECTION_TOP: f32 = 40.;
pub const CITY_SELECTION_BOTTOM: f32 = 70.;
pub const CITY_SELECTION_GUTTER: f32 = 4.;
pub const CITY_SELECTION_SCROLL_TOP: f32 = 42.;
pub const CITY_SELECTION_END: f32 = 5.;
pub const CITY_TAB_IMAGES: [Option<usize>; 4] = [Some(191), Some(193), Some(17), Some(192)];
pub const CITY_TAB_FIFTH: usize = 194;
pub const CITY_PAGE_IMAGES: [Option<usize>; 4] = [Some(13), Some(15), Some(17), Some(14)];
pub const CITY_PAGE_FIFTH: usize = 16;
pub const CITY_PAGE_DIMENSION: usize = 13;
pub const CITY_PAGE_SPACING: usize = 195;
pub const CITY_PAGE_SCALE: f64 = 0.9;
pub const CITY_PAGE_X: f32 = 1.;
pub const CITY_PAGE_Y: f32 = 2.;
pub const CITY_SHARED_TITLE_HEIGHT: f32 = 14.;
pub const CITY_SHARED_TITLE_GAP: i32 = 2;
pub const CITY_PERIOD_TOP: f32 = 45.;
pub const CITY_FINANCE_TOP: f32 = 60.;
pub const CITY_LOWER_TOP: f32 = 21.;
pub const CITY_LOWER_HEADING_SHIFT: f32 = 4.;
pub const CITY_LOWER_HEADING: u32 = 0x70a;
pub const CITY_PERIOD_INITIAL: u32 = 0x21;
pub const CITY_HALF: f32 = 0.5;
pub const CITY_PERIOD_ARROW_IMAGE: usize = 97;
pub const CITY_LEFT_IMAGES: [Option<usize>; 4] = [Some(97), Some(99), None, Some(98)];
pub const CITY_RIGHT_IMAGES: [Option<usize>; 4] = [Some(101), Some(103), None, Some(102)];
pub const CITY_PERIOD_STYLE: u32 = 1;
pub const CITY_INITIAL_TAB_CAPTION: u32 = 0x5aa;
pub const CITY_INITIAL_PAGE_CAPTION: u32 = 0x5a2;
pub const CITY_TITLE_MARKER: u8 = 16;
pub const CITY_CONTOUR_INSET: f64 = 0.025;
pub const CITY_INITIAL_OVERLAY: u32 = 4;
pub const CITY_NO_INDEX: u32 = u32::MAX;
pub const CITY_ENTRY_HEIGHT: f32 = 10.;

// Main toolbar lifecycle and dispatch parameters.
pub const MAIN_MODE_COUNT: usize = 6;
pub const MAIN_INFO_COUNT: usize = 5;
pub const MAIN_OPEN_FRAMES: u32 = 10;
pub const MAIN_CLOSED_FRAMES: u32 = 1;
pub const MAIN_OPEN_FRAME: u16 = 9;
pub const MAIN_MODE_GROUP_BASE: u32 = 9;
pub const MAIN_INFO_GROUP_BASE: u32 = 15;
pub const MAIN_PROPERTY_ACTION_GROUPS: [Option<u32>; 4] = [None, Some(91), Some(33), Some(34)];
pub const MAIN_BUSINESS_ACTION_GROUPS: [Option<u32>; 7] =
    [None, None, Some(39), None, Some(38), None, None];
pub const MAIN_OPEN_IMAGE: u32 = 0x68af44;
pub const MAIN_CLOSED_IMAGE: u32 = 0x68af48;

pub const MAIN_BUSINESS_ACTION_KEYS: [usize; 5] = [1, 2, 4, 5, 6];

pub const LOCATOR_OWNER_SPAN: u32 = 0x2330;

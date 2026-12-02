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

// Secondary descriptor graph and Escape menu construction.
pub const FRONTEND_PANEL_COUNT: usize = 23;
pub const RESUME_SPAN: u32 = 0x3a0;
pub const RESUME_ACTION_SLOTS: [usize; 4] = [0, 2, 1, 4];
pub const RESUME_FONT: u32 = 4;
pub const RESUME_MENU_MODE: i32 = 4;
pub const RESUME_CLICK_EVENT: u32 = 12;

// Secondary archive descriptor construction.
pub const FRONTEND_DESCRIPTOR_ANGLE: f32 = 180.;
pub const FRONTEND_DESCRIPTOR_KIND: u16 = 11;
pub const FRONTEND_CONFIRMATION_SPAN: u32 = 0x388;

// Shared frontend row and scroll controls.
pub const FRONTEND_ROW_CAPACITY_LIMIT: usize = 256;
pub const FRONTEND_ROW_FONT: u32 = 3;
pub const FRONTEND_ROW_GAP: i8 = 2;
pub const FRONTEND_ROW_INSET: i32 = -1;
pub const FRONTEND_ROW_BOUNDS_INSET: [f32; 2] = [2., 1.];
pub const FRONTEND_SCROLL_EXTENT: f32 = 10.;
pub const FRONTEND_SCROLL_TRACK_PADDING: i32 = 2;
pub const FRONTEND_SCROLL_MINIMUM_HEIGHT: f32 = 15.;
pub const FRONTEND_SCROLL_CENTER: f32 = 0.5;
pub const FRONTEND_ARROW_MODE: [u32; 2] = [3, 4];
pub const FRONTEND_SCROLL_EVENT: u32 = 25;

// Session browser construction order and specialized refresh frontier.
pub const SESSION_SPAN: u32 = 0x1b6c;
pub const SESSION_REGIONS: usize = 20;
pub const SESSION_TEXTS: usize = 13;
pub const SESSION_REGION_WRITES: [usize; 18] =
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15, 16, 17, 19];
pub const SESSION_TEXT_REGIONS: [usize; 12] = [0, 1, 4, 8, 9, 10, 11, 14, 15, 16, 17, 13];
pub const SESSION_TEXT_FONTS: [u32; 12] = [4, 1, 1, 1, 1, 1, 1, 3, 3, 3, 3, 1];
pub const SESSION_EARLY_COLOR_TEXTS: [usize; 4] = [3, 4, 5, 6];
pub const SESSION_LATE_COLOR_TEXT: usize = 11;
pub const SESSION_EMPTY_TEXTS: [usize; 4] = [7, 8, 9, 10];
pub const SESSION_ACTION_REGIONS: [usize; 3] = [5, 6, 7];
pub const SESSION_ACTION_RGB: [[u8; 3]; 3] = [[175, 6, 6], [80, 148, 34], [166, 133, 0]];
pub const SESSION_ACTION_FONT: u32 = 1;
pub const SESSION_INITIAL_ROWS: usize = 10;
pub const SESSION_LIST_REGIONS: [usize; 2] = [2, 19];
pub const SESSION_NETWORK_VERSION: [u32; 2] = [1, 4];
pub const SESSION_REFRESH_LIMIT: u32 = 6;
pub const SESSION_DETAIL_FONT: u32 = 3;

pub const SESSION_CAPTION_COLOR: u8 = 16;
pub const SESSION_DETAIL_STYLES: [u32; 2] = [0, 2];
pub const SESSION_DETAIL_OFFSETS: [i32; 2] = [3, 3];

// Selectable Rect3 rows and image trigger event identities.
pub const FRONTEND_LIST_ENTRY_HEIGHT: f32 = 10.;
pub const FRONTEND_ACTION_MODE: u32 = 3;
pub const FRONTEND_TRIGGER_IDLE: u32 = 11;
pub const FRONTEND_TRIGGER_LEAVE: u32 = 34;
pub const FRONTEND_TRIGGER_ENTER: u32 = 35;
pub const FRONTEND_TRIGGER_CHANGED: u32 = 36;

pub const FRONTEND_LIST_ROW_MODE: u32 = 2;

// Frontend network host layout.
pub const HOST_SETUP_SPAN: u32 = 0x11bdc;
pub const HOST_SETUP_REGIONS: usize = 28;
pub const HOST_SETUP_TEXTS: usize = 12;
pub const HOST_SETUP_INITIAL_REGIONS: [usize; 10] = [1, 2, 7, 8, 10, 12, 13, 14, 3, 17];
pub const HOST_SETUP_INITIAL_FONTS: [u32; 10] = [4, 1, 1, 1, 1, 1, 3, 3, 1, 3];
pub const HOST_SETUP_COLOR_TEXTS: [usize; 4] = [2, 3, 4, 5];
pub const HOST_SETUP_DETAIL_INSET: f32 = 20.;
pub const HOST_SETUP_ACTION_REGIONS: [usize; 2] = [5, 6];
pub const HOST_SETUP_ACTION_RGB: [[u8; 3]; 2] = [[80, 148, 34], [175, 6, 6]];
pub const HOST_SETUP_SPIN_REGIONS: [usize; 4] = [18, 19, 20, 21];
pub const HOST_SETUP_SPIN_VARIANTS: [usize; 4] = [0, 1, 0, 1];
pub const HOST_SETUP_SPIN_MODE: u32 = 4;
pub const HOST_SETUP_INPUT_REGION: usize = 13;
pub const HOST_SETUP_INPUT_FONT: u32 = 3;
pub const HOST_SETUP_INPUT_LIMIT: i32 = 16;
pub const HOST_SETUP_FIRST_LIST_REGION: usize = 22;
pub const HOST_SETUP_SECOND_LIST_REGION: usize = 17;
pub const HOST_SETUP_FIRST_LIST_SHRINK: f32 = 130.;
pub const HOST_SETUP_LIST_KEYS: [u32; 3] = [0, 100, 1];
pub const HOST_SETUP_SCROLL_KEYS: [u32; 3] = [1, 101, 2];
pub const HOST_SETUP_LIST_INSETS: [i32; 3] = [0, 3, 0];
pub const HOST_SETUP_LIST_FONT: u32 = 2;
pub const HOST_SETUP_TOGGLE_KEYS: [u32; 3] = [10, 11, 12];
pub const HOST_SETUP_LABEL_KEYS: [u32; 3] = [0, 1, 3];
pub const HOST_SETUP_TOGGLE_PEERS: [[usize; 2]; 3] = [[1, 2], [0, 2], [0, 1]];
pub const HOST_SETUP_FOOTER_SHIFT: f32 = 241.;
pub const HOST_SETUP_FOOTER_LIST_SHIFT: [f32; 2] = [25., 105.];
pub const HOST_SETUP_FILE_ROWS: usize = 256;
pub const HOST_SETUP_FILE_COLUMNS: usize = 256;
pub const HOST_SETUP_CLEAR_COLUMNS: usize = 255;

pub const HOST_SETUP_PREFERENCES: usize = 7;
pub const HOST_SETUP_BACK_PANELS: [u8; 2] = [1, 21];

pub const HOST_SETUP_ACTION_FONT: u32 = 1;
pub const HOST_SETUP_SPIN_FONT: u32 = 3;
pub const HOST_SETUP_LABEL_FONT: u32 = 1;
pub const HOST_SETUP_TITLE_FONTS: [u32; 2] = [4, 1];
pub const HOST_SETUP_NO_OBJECTIVE: u32 = 0;
pub const HOST_SETUP_MONEY_OBJECTIVES: [u32; 2] = [3, 5];

// Participant lobby construction and state domains.
pub const LOBBY_SPAN: u32 = 0x22ac;
pub const LOBBY_REGIONS: usize = 80;
pub const LOBBY_TEXTS: usize = 14;
pub const LOBBY_SLOTS: usize = 6;
pub const LOBBY_CHARACTERS: i32 = 10;
pub const LOBBY_NO_PLAYER: i32 = -1;
pub const LOBBY_HUMAN: i32 = 0;
pub const LOBBY_COMPUTER: i32 = 1;
pub const LOBBY_OPEN: i32 = 2;
pub const LOBBY_CLOSED: i32 = 3;
pub const LOBBY_INPUT_WIDTH: i32 = 80;
pub const LOBBY_INPUT_LIMIT: i32 = 31;
pub const LOBBY_CHAT_WIDTH: i32 = 250;
pub const LOBBY_CHAT_LIMIT: i32 = 50;
pub const LOBBY_NAME_FONT: u32 = 3;
pub const LOBBY_CHAT_FONT: u32 = 1;
pub const LOBBY_NOTICE_REGIONS: [usize; 10] = [61, 62, 68, 63, 70, 71, 72, 75, 76, 77];
pub const LOBBY_NOTICE_FONTS: [u32; 10] = [4, 1, 1, 1, 1, 1, 1, 1, 1, 1];
pub const LOBBY_COLOR_TEXTS: [usize; 3] = [4, 5, 6];
pub const LOBBY_ACTION_RGB: [[u8; 3]; 2] = [[175, 6, 6], [80, 148, 34]];
pub const LOBBY_INPUT_REGIONS: [usize; 7] = [2, 12, 22, 32, 42, 52, 65];
pub const LOBBY_REGION_ORDER: [usize; 76] = [
    60, 61, 62, 0, 10, 20, 30, 40, 50, 1, 11, 21, 31, 41, 51, 2, 12, 22, 32, 42, 52, 3, 13, 23, 33,
    43, 53, 4, 14, 24, 34, 44, 54, 5, 15, 25, 35, 45, 55, 6, 7, 16, 17, 26, 27, 36, 37, 46, 47, 56,
    57, 8, 18, 28, 38, 48, 58, 9, 19, 29, 39, 49, 59, 68, 69, 70, 71, 72, 75, 76, 77, 63, 64, 65,
    66, 67,
];
pub const LOBBY_ACTION_REGIONS: [usize; 26] = [
    6, 7, 16, 17, 26, 27, 36, 37, 46, 47, 56, 57, 8, 18, 28, 38, 48, 58, 9, 19, 29, 39, 49, 59, 66,
    67,
];
pub const LOBBY_ARROW_END: usize = 12;
pub const LOBBY_SLOT_END: usize = 18;
pub const LOBBY_READY_END: usize = 24;
pub const LOBBY_CANCEL: usize = 24;
pub const LOBBY_LAUNCH: usize = 25;
pub const LOBBY_CANCEL_PANELS: [u8; 2] = [4, 21];

pub const FRONT_HUB_SPAN: u32 = 0x3b8;
pub const FRONT_HUB_SLOTS: [usize; 7] = [1, 6, 0, 2, 4, 3, 5];
pub const FRONT_HUB_FINGERPRINT_BOUNDS: [[f32; 4]; 3] = [
    [0., 0., 200., 100.],
    [0., 35., 200., 100.],
    [0., 50., 200., 100.],
];
pub const FRONT_HUB_FINGERPRINT_FONTS: [u32; 3] = [4, 2, 2];
pub const FRONT_HUB_FINGERPRINT_STYLE: u32 = 1;
pub const FRONT_HUB_ACTION_FONT: u32 = 4;
pub const FRONT_HUB_TARGETS: [u8; 6] = [16, 18, 21, 1, 11, 5];
pub const FRONT_HUB_IDLE_LIMIT: i32 = 6000;
pub const FRONT_HUB_ORBIT: [f32; 6] = [-53., 5., 44., 30., 30., 0.0005];
pub const FRONT_HUB_ORBIT_HIGH: f32 = 15.;
pub const FRONT_HUB_CAMERA_KIND: i32 = 15;

pub const SETTINGS_HUB_SPAN: u32 = 0x3bc;
pub const SETTINGS_HUB_FONTS: [u32; 7] = [4, 4, 4, 4, 4, 1, 1];
pub const SETTINGS_HUB_RESTRICTED: [usize; 3] = [3, 4, 6];
pub const SETTINGS_HUB_TARGETS: [u8; 4] = [6, 8, 7, 19];
pub const SETTINGS_HUB_BACK: [u8; 2] = [4, 0];
pub const SETTINGS_HUB_TITLE_KEY: u32 = 4;
pub const SETTINGS_HUB_TITLE_FONT: u32 = 4;

pub const AUDIO_SETTINGS_SPAN: u32 = 0x44c;
pub const AUDIO_ACTION_FONT: u32 = 1;
pub const AUDIO_LABEL_KEYS: [u32; 8] = [1, 2, 3, 6, 7, 8, 9, 10];
pub const AUDIO_LABEL_REGIONS: [usize; 8] = [0, 1, 5, 8, 9, 10, 11, 2];
pub const AUDIO_LABEL_FONTS: [u32; 8] = [1, 1, 4, 3, 3, 3, 3, 1];
pub const AUDIO_LABEL_STYLES: [u32; 8] = [9, 9, 9, 9, 9, 9, 9, 4];
pub const AUDIO_SLIDER_KEYS: [u32; 2] = [4, 5];
pub const AUDIO_SLIDER_EXTENT: f32 = 100.;
pub const AUDIO_BACK_PANEL: u8 = 5;

pub const GAMEPLAY_SETTINGS_SPAN: u32 = 0x4a8;
pub const GAMEPLAY_ROWS: usize = 3;
pub const GAMEPLAY_LABEL_KEYS: [u32; 14] = [1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15, 17, 18];
pub const GAMEPLAY_LABEL_REGIONS: [usize; 14] = [0, 1, 2, 5, 6, 7, 10, 11, 12, 16, 17, 18, 20, 21];
pub const GAMEPLAY_LABEL_FONTS: [u32; 14] = [1, 3, 3, 1, 3, 3, 1, 3, 3, 1, 4, 1, 3, 3];
pub const GAMEPLAY_LABEL_STYLES: [u32; 14] = [9, 9, 3, 9, 9, 3, 9, 9, 3, 9, 9, 4, 9, 9];
pub const GAMEPLAY_HEADING_INDICES: [usize; 4] = [0, 3, 6, 9];
pub const GAMEPLAY_STATE_INDICES: [usize; 3] = [1, 4, 7];
pub const GAMEPLAY_TOGGLE_KEYS: [u32; 3] = [4, 8, 12];
pub const GAMEPLAY_LINE_REGIONS: [usize; 4] = [4, 9, 14, 15];
pub const GAMEPLAY_SLIDER_KEY: u32 = 16;
pub const GAMEPLAY_SLIDER_EXTENT: f32 = 100.;
pub const GAMEPLAY_BACK_PANEL: u8 = 5;

pub const GRAPHICS_SETTINGS_SPAN: u32 = 0x4ac;
pub const GRAPHICS_LABEL_KEYS: [u32; 14] = [1, 2, 3, 4, 5, 6, 8, 10, 11, 13, 15, 16, 19, 20];
pub const GRAPHICS_LABEL_REGIONS: [usize; 14] = [0, 1, 2, 3, 4, 5, 7, 9, 11, 13, 15, 17, 21, 22];
pub const GRAPHICS_LABEL_FONTS: [u32; 14] = [4, 1, 1, 1, 1, 3, 3, 3, 3, 3, 3, 3, 3, 3];
pub const GRAPHICS_LABEL_STYLES: [u32; 14] = [9, 4, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9];
pub const GRAPHICS_RADIO_KEYS: [u32; 5] = [7, 9, 12, 14, 17];
pub const GRAPHICS_RADIO_REGIONS: [usize; 5] = [6, 8, 12, 14, 18];
pub const GRAPHICS_FIRST_RADIOS: [usize; 3] = [0, 2, 4];
pub const GRAPHICS_SECOND_RADIOS: [usize; 2] = [1, 3];
pub const GRAPHICS_BACKING_REGIONS: [usize; 3] = [10, 16, 19];
pub const GRAPHICS_SLIDER_KEY: u32 = 18;
pub const GRAPHICS_SLIDER_EXTENT: f32 = 100.;
pub const GRAPHICS_SLIDER_INITIAL: i32 = 50;
pub const GRAPHICS_BACK_PANEL: u8 = 5;

pub const SCENARIO_SELECTOR_SPAN: u32 = 0x4bc;
pub const SCENARIO_LABEL_KEYS: [u32; 8] = [2, 3, 4, 5, 6, 12, 14, 16];
pub const SCENARIO_LABEL_REGIONS: [usize; 8] = [0, 5, 6, 7, 8, 14, 16, 18];
pub const SCENARIO_LABEL_FONTS: [u32; 8] = [4, 1, 1, 1, 1, 1, 1, 1];
pub const SCENARIO_LABEL_STYLES: [u32; 8] = [9, 9, 9, 9, 9, 3, 3, 3];
pub const SCENARIO_DETAIL_KEYS: [u32; 2] = [7, 8];
pub const SCENARIO_LIST_KEYS: [u32; 2] = [9, 10];
pub const SCENARIO_RADIO_KEYS: [u32; 3] = [11, 13, 15];
pub const SCENARIO_RADIO_REGIONS: [usize; 3] = [13, 15, 17];
pub const SCENARIO_CUP_REGIONS: [usize; 3] = [10, 11, 12];
pub const SCENARIO_LIST_INSET: i32 = 3;
pub const SCENARIO_LIST_FONT: u32 = 2;
pub const SCENARIO_LIST_SCROLL_TOP: f32 = 1.;
pub const SCENARIO_TARGETS: [u8; 2] = [10, 21];

pub const TOKEN_PLAYER_SPAN: u32 = 0x22f4;
pub const TOKEN_PLAYER_REGIONS: usize = 64;
pub const TOKEN_PLAYER_TEXTS: usize = 15;
pub const TOKEN_PLAYER_SLOTS: usize = 6;
pub const TOKEN_PLAYER_REGION_ORDER: [usize; 59] = [
    44, 45, 46, 0, 9, 16, 23, 30, 37, 1, 2, 11, 18, 25, 32, 39, 3, 12, 19, 26, 33, 40, 4, 13, 20,
    27, 34, 41, 5, 14, 21, 28, 35, 42, 6, 7, 8, 15, 22, 29, 36, 43, 50, 51, 52, 53, 54, 55, 56, 57,
    58, 59, 60, 61, 47, 48, 49, 62, 63,
];
pub const TOKEN_PLAYER_NOTICE_REGIONS: [usize; 15] =
    [45, 46, 50, 62, 52, 53, 57, 58, 63, 3, 12, 19, 26, 33, 40];
pub const TOKEN_PLAYER_NOTICE_FONTS: [u32; 15] = [4, 1, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1];
pub const TOKEN_PLAYER_NOTICE_STYLES: [u32; 15] = [9, 9, 9, 9, 9, 9, 9, 9, 0, 9, 9, 9, 9, 9, 9];
pub const TOKEN_PLAYER_ACTION_REGIONS: [usize; 4] = [6, 7, 48, 49];
pub const TOKEN_PLAYER_INPUT_REGIONS: [usize; 6] = [2, 11, 18, 25, 32, 39];
pub const TOKEN_PLAYER_ACTION_RGB: [[u8; 3]; 4] =
    [[0, 0, 0], [0, 0, 0], [175, 6, 6], [80, 148, 34]];
pub const TOKEN_PLAYER_INPUT_WIDTH: i32 = 80;
pub const TOKEN_PLAYER_INPUT_LIMIT: i32 = 31;
pub const TOKEN_PLAYER_INPUT_FONT: u32 = 3;
pub const TOKEN_PLAYER_INFORMATION_GAP: i8 = 1;
pub const TOKEN_PLAYER_BACK_PANELS: [u8; 5] = [18, 21, 2, 9, 22];
pub const TOKEN_PLAYER_CHARACTER_DOMAIN: i32 = 10;
pub const TOKEN_PLAYER_LEFT_STEP: i32 = 9;
pub const TOKEN_PLAYER_NO_PLAYER: i32 = -1;

pub const FRONTEND_LINE_COLOR: u8 = 9;
pub const SAVE_BROWSER_SPAN: u32 = 0x538;
pub const SAVE_BROWSER_PAIRS: usize = 5;
pub const SAVE_BROWSER_BOUND_PAIRS: usize = 6;
pub const SAVE_BROWSER_TITLE_KEY: u32 = 3;
pub const SAVE_BROWSER_LIST_KEYS: [u32; 2] = [16, 18];
pub const SAVE_BROWSER_SCROLL_KEYS: [u32; 2] = [17, 19];
pub const SAVE_BROWSER_LIST_FONTS: [u32; 2] = [3, 2];
pub const SAVE_BROWSER_LIST_BOTTOM: f32 = 25.;
pub const SAVE_BROWSER_VALUE_INDICES: [usize; 5] = [2, 4, 6, 8, 10];
pub const SAVE_BROWSER_BACK_PANEL: u8 = 4;
pub const PANEL_VISUAL_STATE_IMAGE_FIELDS: [u32; 4] = [0x300, 0x304, 0x308, 0x30c];
pub const FRONTEND_STANDARD_ACTION_FONT: u32 = 1;
pub const SAVE_BROWSER_TITLE_FONT: u32 = 4;
pub const SAVE_BROWSER_CAPTION_FONT: u32 = 1;

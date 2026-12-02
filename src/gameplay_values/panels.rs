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

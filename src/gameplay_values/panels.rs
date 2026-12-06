//! Panel layout, colour, animation and report parameters.
use crate::{
    executable::text::TextKey,
    game_data::panels::{
        AuctionFrames, BlockMembership, CharacterStyle, CharacterStyles, PropertyReport,
        ReportRounding, StrategicIcon, StrategicIcons, TextPalette, UtilityProjections,
    },
};

/// Maximum encoded directory-name bytes admitted by the profile picker (498850).
pub const PROFILE_PICKER_NAME_MAX_BYTES: usize = 31;

/// Held UI services skipped after a mode-4 button's initial press (443360).
pub const BUTTON_REPEAT_PAUSE_TICKS: u8 = 10;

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

/// Shared side-button backing images: normal, held, hover, selected, disabled.
pub const SIDE_BUTTON_IMAGES: [usize; 5] = [191, 192, 193, 194, 17];

/// Character-frame colour-word adjustments (0x414349/0x414357).
pub const AUCTION_PARTICIPANT_FRAME_SUBTRACT: u32 = 0x01000000;
pub const AUCTION_PARTICIPANT_FRAME_ADD: u32 = 0x7f000000;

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

/// Left and right business detail arrows, each in normal/hover/held order.
pub const BUSINESS_DETAIL_ARROW_IMAGES: [usize; 6] = [97, 98, 99, 101, 102, 103];

/// Frame-clock mask and exclusive threshold for the comparison cash warning.
pub const COMPARISON_CASH_FLASH_MASK: u32 = 31;
pub const COMPARISON_CASH_FLASH_THRESHOLD: u32 = 16;
/// Generic warning overlay used above the normal per-player cash icon.
pub const COMPARISON_CASH_WARNING_IMAGE: usize = 180;

/// Disabled lower child of the property amount spinner.
pub const PROPERTY_AMOUNT_DISABLED_IMAGE: usize = 121;

/// Resident name widgets share the title area's left/right edges.
pub const RESIDENT_NAME_HEIGHT: f32 = 7.;
pub const RESIDENT_NAME_LINE_STEP: f32 = 10.;

pub const LOBBY_CHAT_MAX_BYTES: usize = 50;
pub const LOBBY_CHAT_MAX_WIDTH: i32 = 250;

pub const RESIDENT_MONETARY_HEADING: u32 = 0x4a1;

pub const SAVE_NAME_BACKDROP: u32 = 0xaa000000;
pub const SAVE_NAME_INPUT_FILL: u32 = 0xff002896;

/// Caption identifiers installed by 0x407970 from 0x5332b8.
pub const BUSINESS_MODE_CAPTION_IDS: [u32; 6] = [31, 60, 90, 86, 89, 61];
/// Caption identifiers of the two information choices at 0x5332ac/0x5332b4.
pub const BUSINESS_INFORMATION_CAPTION_IDS: [u32; 2] = [1162, 1164];
/// Catalog identity excluded from the business conversion selector (407970).
pub const BUSINESS_CONVERSION_EXCLUDED_KIND: u32 = 43;
/// Business group the Poll page stores as its map highlight key (0x410ee0);
/// the same catalog identity (homes) the poll sampler counts at 0x48b030.
pub const POLL_HIGHLIGHT_GROUP: u32 = 42;

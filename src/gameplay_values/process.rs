//! Process startup, interface panel, setup option and character-record parameters.
use crate::{
    executable::text::TextKey,
    game_data::{
        front_end::{CharacterRecord, CharacterRecords, PanelColors, StrategicCamera},
        interface::{PanelInfo, PropertyPanel, PropertyReset},
        process::FontSelector,
    },
    skirmish::Rule,
};

/// Initial font-selector state before the first font selection runs.
pub const FONT_SELECTOR: FontSelector = FontSelector {
    cached: 0,
    pending: [0, 0],
};

/// Float bit patterns of the 3x4 identity transform a property descriptor is
/// reset to.
pub const PROPERTY_RESET: PropertyReset = PropertyReset {
    transform: [
        0x3f80_0000,
        0,
        0,
        0,
        0x3f80_0000,
        0,
        0,
        0,
        0x3f80_0000,
        0,
        0,
        0,
    ],
};

/// Labels, icons and category groups of the property panel. Text fields are
/// canonical language keys and image fields index the interface image archive.
pub const PROPERTY_PANEL: PropertyPanel = PropertyPanel {
    row_labels: [54, 55, 56],
    mode_captions: [29, 50, 52],
    mode_images: [66, 19, 18],
    info: [
        PanelInfo {
            image: 291,
            caption: 1157,
        },
        PanelInfo {
            image: 197,
            caption: 1158,
        },
        PanelInfo {
            image: 65,
            caption: 1159,
        },
        PanelInfo {
            image: 64,
            caption: 1160,
        },
        PanelInfo {
            image: 67,
            caption: 1161,
        },
    ],
    category_titles: [34, 33, 1502, 1503, 1504],
    utility_categories: [39, 42, 35, 2],
    other_categories: [4, 17, 43, 44],
};

/// Eighteen ARGB colours shared by the interface panels.
pub const PANEL_COLORS: PanelColors = PanelColors {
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
    ],
};

/// Skirmish objective setup rows in table order: kind, canonical label key,
/// minimum, maximum, step and initial value.
pub const OBJECTIVE_OPTIONS: [Rule; 7] = [
    Rule {
        kind: 3,
        label: 1884,
        minimum: 5000,
        maximum: 20000,
        step: 1000,
        initial: 10000,
    },
    Rule {
        kind: 6,
        label: 1885,
        minimum: 500,
        maximum: 10000,
        step: 500,
        initial: 2000,
    },
    Rule {
        kind: 4,
        label: 1886,
        minimum: 1940,
        maximum: 2000,
        step: 5,
        initial: 1960,
    },
    Rule {
        kind: 5,
        label: 1887,
        minimum: 10000,
        maximum: 100000,
        step: 10000,
        initial: 3000,
    },
    Rule {
        kind: 1,
        label: 1890,
        minimum: 1,
        maximum: 5,
        step: 1,
        initial: 3,
    },
    Rule {
        kind: 2,
        label: 1891,
        minimum: 1,
        maximum: 5,
        step: 1,
        initial: 3,
    },
    Rule {
        kind: 0,
        label: 2238,
        minimum: 0,
        maximum: 0,
        step: 0,
        initial: 0,
    },
];

/// Eye offset used when positioning the strategic-map camera.
pub const STRATEGIC_CAMERA: StrategicCamera = StrategicCamera { eye_offset: 0.1 };

/// Selectable player characters: canonical name and description keys, ARGB
/// colour, board token index, portrait index and normal/hover/held button indices.
pub const CHARACTER_RECORDS: CharacterRecords = CharacterRecords {
    rows: [
        CharacterRecord {
            name: TextKey(0x6d0),
            description: TextKey(0x747),
            color: 0xffbd_0000,
            token: 1,
            portrait: 0x110,
            buttons: [0x93, 0x94, 0x95],
        },
        CharacterRecord {
            name: TextKey(0x6d1),
            description: TextKey(0x74f),
            color: 0xff0d_00f1,
            token: 0,
            portrait: 0x108,
            buttons: [0x90, 0x91, 0x92],
        },
        CharacterRecord {
            name: TextKey(0x6d2),
            description: TextKey(0x74a),
            color: 0xfffd_96b1,
            token: 2,
            portrait: 0x10b,
            buttons: [0x96, 0x97, 0x98],
        },
        CharacterRecord {
            name: TextKey(0x6d3),
            description: TextKey(0x748),
            color: 0xff00_a203,
            token: 3,
            portrait: 0x107,
            buttons: [0x99, 0x9a, 0x9b],
        },
        CharacterRecord {
            name: TextKey(0x6d4),
            description: TextKey(0x74e),
            color: 0xfff1_7100,
            token: 4,
            portrait: 0x10f,
            buttons: [0x9c, 0x9d, 0x9e],
        },
        CharacterRecord {
            name: TextKey(0x6d5),
            description: TextKey(0x750),
            color: 0xff00_94e8,
            token: 5,
            portrait: 0x10a,
            buttons: [0x9f, 0xa0, 0xa1],
        },
        CharacterRecord {
            name: TextKey(0x6d6),
            description: TextKey(0x74b),
            color: 0xffff_f201,
            token: 6,
            portrait: 0x10d,
            buttons: [0xa2, 0xa3, 0xa4],
        },
        CharacterRecord {
            name: TextKey(0x6d7),
            description: TextKey(0x749),
            color: 0xff9d_ffe5,
            token: 7,
            portrait: 0x10e,
            buttons: [0xa5, 0xa6, 0xa7],
        },
        CharacterRecord {
            name: TextKey(0x6d8),
            description: TextKey(0x74c),
            color: 0xff73_3826,
            token: 8,
            portrait: 0x10c,
            buttons: [0xa8, 0xa9, 0xaa],
        },
        CharacterRecord {
            name: TextKey(0x6d9),
            description: TextKey(0x74d),
            color: 0xffbe_27b9,
            token: 9,
            portrait: 0x109,
            buttons: [0xab, 0xac, 0xad],
        },
    ],
};

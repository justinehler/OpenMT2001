//! Parameters of city drawing and mouse picking.
use crate::game_data::presentation::{PulseLights, PulseRow};

/// The six faces of a picking box, each as four of its eight corners in the
/// winding order the projected-box test culls by.
pub const PICKING_BOX_FACES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [5, 4, 6, 7],
    [1, 5, 7, 3],
    [4, 0, 2, 6],
    [2, 3, 7, 6],
    [0, 4, 5, 1],
];

/// Starting state of the four pulsing city lights: each row's tick counter and
/// period, brightness level and direction, colour (0x00RRGGBB) and size.
pub const PULSE_LIGHTS: PulseLights = PulseLights {
    rows: [
        PulseRow {
            counter: 0,
            period: 2,
            level: 0,
            rising: true,
            color: 0x00ff0000,
            size: 5,
        },
        PulseRow {
            counter: 0,
            period: 4,
            level: 0,
            rising: true,
            color: 0x00ff0000,
            size: 5,
        },
        PulseRow {
            counter: 0,
            period: 2,
            level: 0,
            rising: true,
            color: 0x000000ff,
            size: 5,
        },
        PulseRow {
            counter: 0,
            period: 3,
            level: 0,
            rising: true,
            color: 0x00ffffff,
            size: 7,
        },
    ],
};

/// RGB scaling factors applied to the sun elevation when computing the base
/// sky reflection colour on water surfaces.
pub const SKY_BASE_COLOR_FACTORS: [f32; 3] = [183.0, 210.0, 270.0];

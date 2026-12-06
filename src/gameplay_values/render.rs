//! Parameters of city drawing and mouse picking.
use crate::game_data::presentation::{
    FlashingLights, LandingLights, LightHalos, MarkerColors, OwnerColors, PulseLights, PulseRow,
    StrategicGeometry, StrategicSelectors, Trees,
};

pub mod sky;
mod stars;
pub use stars::STARS;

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

/// Primary colour (0xAARRGGBB) of each of the ten characters, used for their
/// people and strategic map markers.
pub const OWNER_COLORS: OwnerColors = OwnerColors {
    primary: [
        0xffbd0000, 0xff0d00f1, 0xfffd96b1, 0xff00a203, 0xfff17100, 0xff0094e8, 0xfffff201,
        0xff9dffe5, 0xff733826, 0xffbe27b9,
    ],
};

/// The three state colours (0xAARRGGBB) of people markers.
pub const MARKER_COLORS: MarkerColors = MarkerColors {
    states: [0xe6ff0000, 0xe60000ff, 0xe600ff00],
};

/// Foliage colours (0xAARRGGBB), and the turn in radians and size multiplier
/// of each tree variation.
pub const TREES: Trees = Trees {
    colors: [
        0xffb4c8c8, 0xffbed2d2, 0xffc8dcdc, 0xffd2e6e6, 0xffdcc8c8, 0xffe6d2d2, 0xfff0dcdc,
        0xfffae6e6, 0xffffffff,
    ],
    angles: [
        0.0, 1.1623893, 2.1991148, 3.4557521, 5.0265484, 4.2097344, 5.6548667, 3.0473452,
    ],
    multipliers: [1.0, 1.15, 0.87, 0.95, 1.11, 0.84, 1.07, 0.9],
};

/// Colour (0xAARRGGBB), half size, height offset and depth offset of the
/// airport landing light points.
pub const LANDING_LIGHTS: LandingLights = LandingLights {
    color: 0xffffffff,
    size: 2.0,
    y_offset: 0.5,
    depth_offset: 0.0,
};

/// Collector radius scale used by the flashing city lights (004b5760).
pub const CITY_PULSE_RADIUS_SCALE: f32 = 1.0;

/// Lowest detail setting disables the city pulse pass (00452770).
pub const CITY_PULSE_DISABLED_DETAIL: u8 = 0;

/// Size and height offset of the flashing city lights, and the positions of
/// the two the locator model does not place.
pub const FLASHING_LIGHTS: FlashingLights = FlashingLights {
    size: 5.0,
    y_offset: 0.5,
    placed: [[-219.1, 105.7, -394.5], [-1715.53, 136.6, 1110.13]],
};

/// The sixteen brightness thresholds of road light halos.
pub const LIGHT_HALOS: LightHalos = LightHalos {
    thresholds: [
        10, 16, 32, 47, 64, 80, 96, 110, 127, 140, 155, 170, 192, 211, 230, 250,
    ],
};

/// Corners and texture coordinates of the strategic map ground, and the scale
/// and horizontal shift applied to the city on it.
pub const STRATEGIC_GEOMETRY: StrategicGeometry = StrategicGeometry {
    positions: [
        [-40.600002, 0.3, -40.600002],
        [-40.600002, 0.3, 40.600002],
        [40.600002, 0.3, 40.600002],
        [40.600002, 0.3, -40.600002],
    ],
    uvs: [[0.0, 7.0], [0.0, 0.0], [7.0, 0.0], [7.0, 7.0]],
    scale: 0.527,
    translation: [220.0, 30.0],
};

/// Listing order and count of the business and commodity selectors on the
/// strategic map, and its four default colours (0xAARRGGBB).
pub const STRATEGIC_SELECTORS: StrategicSelectors = StrategicSelectors {
    business_order: [
        41, 40, 42, 0, 19, 17, 27, 22, 1, 12, 20, 11, 37, 3, 2, 8, 14, 31, 32, 33, 15, 4, 39, 6, 5,
        34, 30, 43, 16, 26, 44, 28, 10, 18, 9, 38, 23, 13, 35, 25, 7, 21, 36, 24, 29,
    ],
    commodity_order: [
        18, 11, 3, 29, 19, 23, 4, 25, 5, 16, 9, 2, 1, 17, 28, 13, 6, 15, 0, 7, 12, 27, 10, 26, 14,
        8, 24, 31, 21, 20, 30, 22,
    ],
    business_count: 45,
    commodity_count: 32,
    default_colors: [0xff777777, 0xff777777, 0x66777777, 0x66777777],
};

/// Phase advance per elapsed tick shared by the water rendering routes.
pub const WATER_PHASE_TICK_STEP: f32 = f32::from_bits(0x3983126f);

/// Last frame of each scaffold edge animation; a floor consumes one full cycle.
pub const SCAFFOLD_LAST_FRAME: usize = 24;

/// Scale added to all three axes of a new building on each logic tick while its
/// scaffold stands (0x4b0810, construction stage 3); the stage ends at 1.0.
pub const CONSTRUCTION_SCALE_STEP: f32 = f32::from_bits(0x3c23d70a);

/// Rate of the logic callback 0x481680 in Hz. One callback runs as many
/// scheduler iterations (logic ticks) as the selected game speed.
pub const LOGIC_CALLBACK_HZ: f64 = 25.0;

/// Distinct edge models for the ground or elevated scaffold floor.
pub const SCAFFOLD_MODELS_PER_FLOOR: usize = 6;

/// Mode-3 detail alpha comparison reference, normalized to the texture domain.
pub const DETAIL_ALPHA_REF: f64 = 128.0 / 255.0;

/// Landscape material rows used by the building constructor.
pub const LANDSCAPE_FACADE_BASE: usize = 0;
pub const LANDSCAPE_FLAT_ROOF: usize = 1;
pub const LANDSCAPE_SECOND_ROOF: usize = 2;
pub const LANDSCAPE_PITCHED_ROOF: usize = 7;

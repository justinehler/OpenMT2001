//! Road traffic parameters.
use crate::game_data::transport::RoadSignals;

/// Traffic light schedule: for each of the two crossing directions, the state
/// code of every one of the 32 signal phases.
pub const ROAD_SIGNALS: RoadSignals = RoadSignals {
    patterns: [
        [
            71, 71, 71, 71, 71, 71, 71, 71, 71, 71, 71, 71, 71, 71, 65, 82, 82, 82, 82, 82, 82, 82,
            82, 82, 82, 82, 82, 82, 82, 82, 82, 82,
        ],
        [
            82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 82, 71, 71, 71, 71, 71, 71,
            71, 71, 71, 71, 71, 71, 71, 71, 65, 82,
        ],
    ],
};

/// Lamp offsets, heights and lower-lamp drop on a traffic-light post model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficLightLampGeometry {
    /// Forward offset, sideways offset and height for the first lamp pair.
    pub first_pair: [f32; 3],
    /// Forward offset, sideways offset and height for the second lamp pair.
    pub second_pair: [f32; 3],
    /// Vertical drop from the upper lamp to the lower lamp in each pair.
    pub lower_lamp_drop: f32,
}

/// Lamp offsets, heights and vertical drop for the traffic-light post model.
pub const TRAFFIC_LIGHT_LAMP_GEOMETRY: TrafficLightLampGeometry = TrafficLightLampGeometry {
    first_pair: [15.92, -1.0, 12.85],
    second_pair: [25.143, -1.242, 5.135],
    lower_lamp_drop: 1.95,
};

/// Population requirement for an aircraft spawn at a scheduled hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AircraftSpawnRule {
    /// Hour of day (0..24) when the rule applies.
    pub hour: u32,
    /// Minimum population threshold, or `None` when the spawn is unconditional.
    pub min_population: Option<i32>,
    /// When true, population must be strictly greater than `min_population`;
    /// when false, population must be greater than or equal to it.
    pub strictly_above: bool,
}

/// Minimum population required for the noon aircraft spawn.
pub const AIRCRAFT_NOON_MIN_POPULATION: i32 = 400;

/// Off-noon hourly aircraft spawn schedule and population limits.
pub const AIRCRAFT_SPAWN_SCHEDULE: [AircraftSpawnRule; 8] = [
    AircraftSpawnRule {
        hour: 6,
        min_population: Some(200),
        strictly_above: false,
    },
    AircraftSpawnRule {
        hour: 8,
        min_population: Some(800),
        strictly_above: false,
    },
    AircraftSpawnRule {
        hour: 10,
        min_population: None,
        strictly_above: false,
    },
    AircraftSpawnRule {
        hour: 14,
        min_population: Some(200),
        strictly_above: false,
    },
    AircraftSpawnRule {
        hour: 16,
        min_population: Some(400),
        strictly_above: true,
    },
    AircraftSpawnRule {
        hour: 18,
        min_population: None,
        strictly_above: false,
    },
    AircraftSpawnRule {
        hour: 20,
        min_population: Some(800),
        strictly_above: false,
    },
    AircraftSpawnRule {
        hour: 22,
        min_population: Some(200),
        strictly_above: false,
    },
];

/// One timed step in the harbour crane sound cue timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HarbourSoundCueStep {
    /// Sequence tick at which the cues fire.
    pub tick: u32,
    /// Up to two cue ids emitted in order at this tick.
    pub cues: [Option<u32>; 2],
}

/// Harbour crane sound cue timeline during an active crane sequence.
pub const HARBOUR_SOUND_CUE_TIMELINE: [HarbourSoundCueStep; 4] = [
    HarbourSoundCueStep {
        tick: 2,
        cues: [Some(29), None],
    },
    HarbourSoundCueStep {
        tick: 300,
        cues: [Some(31), Some(30)],
    },
    HarbourSoundCueStep {
        tick: 800,
        cues: [Some(29), Some(32)],
    },
    HarbourSoundCueStep {
        tick: 1400,
        cues: [Some(30), Some(31)],
    },
];

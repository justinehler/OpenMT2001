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

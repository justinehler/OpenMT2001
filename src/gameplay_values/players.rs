//! Player session and starting-cash parameters.
use crate::game_data::players::{InitialCash, Notification, SaveCompatibility};

/// Cash each player starts a new game with.
pub const INITIAL_CASH: InitialCash = InitialCash { amount: 5000.0 };

/// Cash threshold below which a player's low-cash notification triggers.
pub const NOTIFICATION: Notification = Notification { threshold: 0.0 };

/// Ten-word compatibility signature written into and checked against saved
/// session headers.
pub const SAVE_COMPATIBILITY: SaveCompatibility = SaveCompatibility {
    words: [
        0xfe40_3412,
        0x0028_dd34,
        0x40fe_1234,
        0x4321_ef04,
        0x43dd_8200,
        0x0000_000b,
        0,
        0,
        0,
        0,
    ],
};

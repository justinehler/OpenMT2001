//! Notices whose words are literals in the executable, not language rows.
use super::{GameItem, ItemKey};

/// The multiplayer warning dialogs (0x481520, 0x450a30), as the player's
/// executable words them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiplayerWarnings {
    /// The title shared by every warning.
    pub title: Vec<u8>,
    /// One per compared simulation field, in comparison order.
    pub differences: [Vec<u8>; 7],
    pub late_command: Vec<u8>,
}
impl GameItem for MultiplayerWarnings {}
pub const MULTIPLAYER_WARNINGS: ItemKey<MultiplayerWarnings> =
    ItemKey::new("interface", "multiplayer_warnings", 1);

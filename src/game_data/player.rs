//! Immutable inputs copied when resetting an AI player.
use super::{GameItem, ItemKey};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiResetTemplates {
    /// Includes the terminator, with no adjacent source bytes.
    pub name: Vec<u8>,
    pub strategy: [u8; 264],
    pub finance: [u8; 264],
}
impl GameItem for AiResetTemplates {}
pub const AI_RESET_TEMPLATES: ItemKey<AiResetTemplates> =
    ItemKey::new("player", "ai_reset_templates", 1);

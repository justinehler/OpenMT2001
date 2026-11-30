//! Player text bindings refer only to the supplied language bank.
use super::{GameItem, ItemKey};
use crate::executable::text::NativeTextRow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterNameBindings {
    pub rows: [NativeTextRow; 10],
}
impl GameItem for CharacterNameBindings {}
pub const CHARACTER_NAMES: ItemKey<CharacterNameBindings> =
    ItemKey::new("players", "character_names", 1);

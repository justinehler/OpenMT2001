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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InitialCash {
    pub amount: f32,
}
impl GameItem for InitialCash {}
pub const INITIAL_CASH: ItemKey<InitialCash> = ItemKey::new("players", "initial_cash", 1);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultName {
    pub bytes: Vec<u8>,
}
impl GameItem for DefaultName {}
pub const DEFAULT_NAME: ItemKey<DefaultName> = ItemKey::new("players", "default_name", 1);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notification {
    pub threshold: f32,
}
impl GameItem for Notification {}
pub const NOTIFICATION: ItemKey<Notification> = ItemKey::new("players", "notification", 1);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub selectors: [i32; 6],
}
impl GameItem for Appearance {}
pub const APPEARANCE: ItemKey<Appearance> = ItemKey::new("players", "appearance", 1);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveCompatibility {
    pub words: [u32; 10],
}
impl SaveCompatibility {
    pub fn encode(self) -> [u8; 40] {
        let mut bytes = [0; 40];
        for (word, bytes) in self.words.into_iter().zip(bytes.as_chunks_mut::<4>().0) {
            *bytes = word.to_le_bytes();
        }
        bytes
    }
}
impl GameItem for SaveCompatibility {}
pub const SAVE_COMPATIBILITY: ItemKey<SaveCompatibility> =
    ItemKey::new("session", "save_compatibility", 1);

//! Interface text and image bindings from the player's executable.
use super::{GameItem, ItemKey};

/// Literals of the interface text built at process birth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextLiterals {
    /// Format of the version label; each game version carries its own.
    pub version: Vec<u8>,
    pub space: Vec<u8>,
    pub colors: [u32; 4],
}
impl GameItem for TextLiterals {}
pub const TEXT_LITERALS: ItemKey<TextLiterals> = ItemKey::new("interface", "text_literals", 1);

/// Archive name of the 640x480 interface image collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageCollection {
    pub path: Vec<u8>,
}
impl GameItem for ImageCollection {}
pub const IMAGE_COLLECTION: ItemKey<ImageCollection> =
    ItemKey::new("interface", "image_collection", 1);

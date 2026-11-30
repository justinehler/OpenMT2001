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

/// Lines shown while a multiplayer map is transferred. Not every version of
/// the game carries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapTransferNotices {
    pub downloading: Vec<u8>,
    pub overwrite: Vec<u8>,
    pub missing: Vec<u8>,
    pub write_failed: Vec<u8>,
}
impl GameItem for MapTransferNotices {}
pub const MAP_TRANSFER_NOTICES: ItemKey<MapTransferNotices> =
    ItemKey::new("interface", "map_transfer_notices", 1);

//! Process birth inputs. Mutable process and font owners consume these once;
//! city resets never replay source initialization. No source addresses escape.
use super::{GameItem, ItemKey};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendLoader {
    pub pause: [u8; 9],
    pub disable_music: u8,
    pub suspended: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderProducts {
    pub alternative: u8,
    pub media: u8,
    pub count: u32,
    pub quit: u8,
    pub activity: [u32; 2],
    pub frontend: FrontendLoader,
}

impl GameItem for LoaderProducts {}
pub const STARTUP: ItemKey<LoaderProducts> = ItemKey::new("process", "startup", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontSelector {
    pub cached: u32,
    pub pending: [u32; 2],
}
impl GameItem for FontSelector {}
pub const FONT_SELECTOR: ItemKey<FontSelector> = ItemKey::new("process", "font_selector", 1);

/// Resource names supplied by the executable, in the engine's font slot order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontPaths {
    pub collections: [Vec<u8>; 3],
    pub language_format: Vec<u8>,
    pub table_stems: [Vec<u8>; 6],
}
impl GameItem for FontPaths {}
pub const FONT_PATHS: ItemKey<FontPaths> = ItemKey::new("process", "font_paths", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardFontPath {
    pub format: Vec<u8>,
}
impl GameItem for BoardFontPath {}
pub const BOARD_FONT_PATH: ItemKey<BoardFontPath> = ItemKey::new("process", "board_font_path", 1);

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

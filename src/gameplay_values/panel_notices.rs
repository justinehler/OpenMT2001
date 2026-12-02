//! Numeric layout and lifecycle values for the notice and console owners.
pub const CITY_LABEL_COUNT: usize = 20;
pub const CITY_ENTRY_COUNT: usize = 50;
pub const CITY_NOTICE_LIMIT: usize = 19;
pub const CITY_EMBEDDED_TEXT_COUNT: usize = 8;
pub const CITY_BOUNDS: [f32; 4] = [191., 10., 492., 11.];
pub const CITY_ROW_TOP: f32 = 5.;
pub const CITY_ROW_BOTTOM: f32 = 16.;
pub const CITY_ROW_STEP: f32 = 12.;
pub const CITY_ROW_FONT: u32 = 3;
pub const CITY_COLLAPSED_ROWS: usize = 3;
pub const CITY_INITIAL_HEIGHT: u32 = 10;
pub const CITY_NOTICE_TICKS: u32 = 700;

pub const AUCTION_TEXT_COUNT: usize = 4;
pub const AUCTION_TEXT_FONTS: [u32; 4] = [3, 3, 0, 3];
pub const AUCTION_TIMER_LABEL_TEXT: u32 = 1135;
pub const AUCTION_COMPACT_FRAME: i32 = 1;
pub const AUCTION_EXPANDED_FRAME: i32 = 2;
pub const AUCTION_TITLE_BUTTON_FACTOR: f32 = 0.5;
pub const AUCTION_TICKS_PER_SECOND: i32 = 50;
pub const AUCTION_BEEP_SECONDS: i32 = 5;
pub const AUCTION_CATEGORY_COUNT: u32 = 52;
pub const AUCTION_SHOW_EVENT: u32 = 61;
pub const AUCTION_HIDE_EVENT: u32 = 62;
pub const AUCTION_HIT_MODE: u32 = 1;

//! Selected-property status shared by the session and the property panel.

/// 0x405540 clears the caption first, then installs this language row only
/// for reservation byte 1. Other nonzero values do not mean auction pending.
pub const AUCTION_CAPTION: u32 = 1407;

pub fn locked_categories(categories: &[[u8; 380]]) -> Vec<usize> {
    categories
        .iter()
        .enumerate()
        .filter_map(|(i, row)| (row[0x6c] == 1).then_some(i))
        .collect()
}

pub fn selection_caption(category: Option<usize>, locked: &[usize]) -> Option<u32> {
    category
        .filter(|category| locked.contains(category))
        .map(|_| AUCTION_CAPTION)
}

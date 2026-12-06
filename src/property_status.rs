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

/// Whether any block has a lease or sale request pending or an auction
/// triggered for it. The city runs one auction at a time, so while one is
/// pending every block's offer controls give way to the notice.
pub fn any_locked(categories: &[[u8; 380]]) -> bool {
    categories.iter().any(|row| row[0x6c] == 1)
}

/// The notice shows for whichever block is selected, not only for the locked
/// one: the original keeps it on the page until the auction is cleaned up.
pub fn selection_caption(category: Option<usize>, locked: &[usize]) -> Option<u32> {
    category
        .filter(|_| !locked.is_empty())
        .map(|_| AUCTION_CAPTION)
}

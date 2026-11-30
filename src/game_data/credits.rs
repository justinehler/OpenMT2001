//! The end credits as supplied: names in their original characters, headings
//! as language-bank rows.
use super::{GameItem, ItemKey};
use crate::executable::text::TextKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreditRecord {
    pub heading: Option<TextKey>,
    /// Up to five names, in display order.
    pub names: Vec<Vec<u8>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credits {
    /// Heading of the first record, which has no names.
    pub opening: TextKey,
    /// Shuffled into one record each, ahead of the fixed records.
    pub programmers: [Vec<u8>; 11],
    pub records: [CreditRecord; 20],
}
impl GameItem for Credits {}
pub const CREDITS: ItemKey<Credits> = ItemKey::new("session", "credits", 1);

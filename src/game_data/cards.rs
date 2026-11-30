//! Complete event records, retaining exact field widths and flag bytes.
use super::{GameItem, ItemKey};
use crate::executable::text::NativeTextRow;

#[cfg(any(test, feature = "test-support"))]
pub mod testing;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRecord {
    encoded: [u8; 20],
}
impl CardRecord {
    pub(crate) fn decode(encoded: [u8; 20]) -> Self {
        Self { encoded }
    }
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes([
            self.encoded[at],
            self.encoded[at + 1],
            self.encoded[at + 2],
            self.encoded[at + 3],
        ])
    }
    pub fn kind(&self) -> u32 {
        self.word(0)
    }
    pub(crate) fn native_body(&self) -> NativeTextRow {
        NativeTextRow(self.word(4))
    }
    /// Signed amount for financial cards; target-role selector for type 2.
    pub fn operand(&self) -> i32 {
        self.word(8) as i32
    }
    pub fn effect(&self) -> u32 {
        self.word(12)
    }
    pub fn notice(&self) -> bool {
        self.encoded[16] != 0
    }
    pub(crate) fn encoded_flags_invalid(&self) -> bool {
        self.encoded[16] > 1 || self.encoded[17] > 1 || self.encoded[18..20] != [0; 2]
    }
    pub fn first_day(&self) -> bool {
        self.encoded[17] != 0
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn encoded(&self) -> &[u8; 20] {
        &self.encoded
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRecords {
    pub rows: [CardRecord; 83],
}
impl GameItem for CardRecords {}
pub const RECORDS: ItemKey<CardRecords> = ItemKey::new("cards", "records", 1);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardAmounts {
    pub scale: f32,
}
impl GameItem for CardAmounts {}
pub const AMOUNTS: ItemKey<CardAmounts> = ItemKey::new("cards", "amounts", 1);

/// Result of the supplied category-admission predicate for each world category.
/// The native comparison operands remain extraction inputs, never engine rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategorySelection {
    pub blocked: [bool; 52],
}
impl GameItem for CategorySelection {}
pub const CATEGORY_SELECTION: ItemKey<CategorySelection> =
    ItemKey::new("cards", "category_selection", 1);

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionParameters {
    pub external_threshold: f32,
    pub owned_threshold: f32,
    pub category_threshold: f32,
    pub monopoly_floor: f32,
    pub monopoly_retention: f32,
    pub ownership_discount: f32,
}
impl GameItem for SelectionParameters {}
pub const SELECTION_PARAMETERS: ItemKey<SelectionParameters> =
    ItemKey::new("cards", "selection_parameters", 1);

/// What the money and takeover cards take from the copy, apart from each
/// card's own record.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectParameters {
    /// Starting values of the lowest-cash and highest-cash searches.
    pub lowest_cash_start: f32,
    pub highest_cash_start: f32,
    pub buyout_factor: f64,
    /// Categories counted by the two per-property charges.
    pub transport_categories: [u32; 4],
    pub utility_categories: [u32; 4],
}
impl GameItem for EffectParameters {}
pub const EFFECT_PARAMETERS: ItemKey<EffectParameters> =
    ItemKey::new("cards", "effect_parameters", 1);

/// Portrait texture of each character on card, outcome and message dialogs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticePortraits {
    pub textures: [u32; 10],
}
impl GameItem for NoticePortraits {}
pub const NOTICE_PORTRAITS: ItemKey<NoticePortraits> = ItemKey::new("cards", "notice_portraits", 1);

/// Complete invented table for tests that exercise one row in a larger PE.
/// Call before setting the row under test. Production extraction never uses it.
#[cfg(any(test, feature = "test-support"))]
pub fn seed_fixture(bytes: &mut Vec<u8>, table_offset: usize) {
    // Distinguish the authored allocation from its zero-filled surroundings.
    bytes[table_offset - 4..table_offset].fill(0xcd);
    bytes[table_offset + 83 * 20..table_offset + 83 * 20 + 4].fill(0xcd);
    bytes[table_offset..table_offset + 83 * 20].fill(0);
    for i in 0..83 {
        let row = table_offset + i * 20;
        bytes[row + 4..row + 8].copy_from_slice(&3u32.to_le_bytes());
    }
    seed_scale_reference(bytes, table_offset);
    for (index, kind) in [(80, 1u32), (81, 2), (82, 3)] {
        let row = table_offset + index * 20;
        bytes[row..row + 4].copy_from_slice(&kind.to_le_bytes());
        if kind == 2 {
            bytes[row + 12..row + 16].copy_from_slice(&6u32.to_le_bytes());
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
fn seed_scale_reference(bytes: &mut Vec<u8>, table_offset: usize) {
    // An authored instruction grammar with variable registers and source VAs.
    let raw = crate::executable::raw_pe::RawPe::parse(bytes).unwrap();
    let section = raw
        .sections()
        .iter()
        .find(|s| table_offset >= s.raw.offset.0 && table_offset - s.raw.offset.0 < s.raw.len)
        .unwrap();
    let native = raw.base().0 + section.rva + (table_offset - section.raw.offset.0) as u32;
    // A separate code section keeps data-only fixtures out of unrelated
    // instruction discovery scans, including resident-input locators.
    let count = raw.sections().len();
    let first_raw = raw.sections().iter().map(|s| s.raw.offset.0).min().unwrap();
    let code_rva = raw
        .sections()
        .iter()
        .map(|s| u64::from(s.rva) + s.mapped_len())
        .max()
        .unwrap()
        .next_multiple_of(4096);
    let header = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    let optional = u16::from_le_bytes(bytes[header + 20..header + 22].try_into().unwrap()) as usize;
    let entry = header + 24 + optional + count * 40;
    assert!(entry + 40 <= first_raw);
    let code = bytes.len().next_multiple_of(512);
    bytes.resize(code + 512, 0);
    bytes[header + 6..header + 8].copy_from_slice(&((count + 1) as u16).to_le_bytes());
    bytes[entry..entry + 40].fill(0);
    for (field, value) in [
        (8, 512),
        (12, code_rva as u32),
        (16, 512),
        (20, code as u32),
        (36, 0x60000020),
    ] {
        bytes[entry + field..entry + field + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut register = ((table_offset / 4) % 7) as u8;
    if register >= 4 {
        register += 1;
    }
    bytes[code] = 0xdb;
    bytes[code + 1] = 0x80 | register;
    bytes[code + 2..code + 6].copy_from_slice(&(native + 8).to_le_bytes());
    bytes[code + 6] = 0x50 | ((table_offset / 16) % 8) as u8;
    bytes[code + 7] = 0xd8;
    bytes[code + 8] = 0x0d;
    bytes[code + 9..code + 13].copy_from_slice(&(native - 8).to_le_bytes());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardLabels {
    pub body: Option<crate::executable::text::TextKey>,
    pub notice: Option<crate::executable::text::TextKey>,
    pub affected: Option<crate::executable::text::TextKey>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardTextBindings {
    pub rows: [CardLabels; 83],
}
impl GameItem for CardTextBindings {}
pub const TEXT: ItemKey<CardTextBindings> = ItemKey::new("cards", "text", 1);

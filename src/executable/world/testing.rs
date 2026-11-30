//! Invented catalog records for synthetic city fixtures, never player defaults.
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
pub fn write_catalogs(bytes: &mut [u8], categories: usize, districts: usize) {
    for i in 0..52 {
        let row = categories + i * 88;
        put(bytes, row, 7000 + i as u32);
        bytes[row + 4] = (i % 12) as u8;
        let name = format!("Invented block {i}");
        bytes[row + 5..row + 5 + name.len()].copy_from_slice(name.as_bytes());
    }
    for i in 0..12 {
        let row = districts + i * 60;
        put(bytes, row, 0xff010000 + i as u32);
        put(bytes, row + 4, 0xffab0000 + i as u32);
        let name = format!("Invented_district_{i}");
        bytes[row + 8..row + 8 + name.len()].copy_from_slice(name.as_bytes());
    }
}

/// Selected category fields supplied by a test, without pretending its sparse
/// executable is a structurally discoverable world catalog.
pub fn category_kinds(kinds: [u8; 52], sentinel_is_utility: bool) -> super::CategoryCatalog {
    super::CategoryCatalog {
        rows: std::array::from_fn(|i| super::Category {
            label: super::NativeTextRow(0),
            district: kinds[i],
            name: format!("Invented category {i}"),
        }),
        sentinel_is_utility: Some(sentinel_is_utility),
        encoded: Vec::new(),
    }
}

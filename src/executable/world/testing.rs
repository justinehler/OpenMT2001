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

/// Attach authored discovery instructions and map-name tables in a separate
/// executable section. Registers and unused immediate operands are invented.
/// Existing map rectangles are preserved; row-zero markers
/// distinguish the format without introducing extra roads or city blocks.
pub fn write_city_inputs(bytes: &mut Vec<u8>, map: usize) {
    let raw = super::super::raw_pe::RawPe::parse(bytes).unwrap();
    let section = raw
        .sections()
        .iter()
        .find(|s| map >= s.raw.offset.0 && map + 70 * 113 <= s.raw.offset.0 + s.raw.len)
        .unwrap();
    let map_va = raw.base().0 + section.rva + (map - section.raw.offset.0) as u32;
    let rva = raw
        .sections()
        .iter()
        .map(|s| s.rva + s.mapped_len() as u32)
        .max()
        .unwrap()
        .next_multiple_of(0x1000);
    let base = raw.base().0 + rva;
    let count = raw.sections().len();
    let first_raw = raw.sections().iter().map(|s| s.raw.offset.0).min().unwrap();
    let pe = super::word(&bytes[0x3c..]) as usize;
    let optional_size = u16::from_le_bytes(bytes[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let entry = pe + 24 + optional_size + count * 40;
    assert!(entry + 40 <= first_raw);
    let code = bytes.len();
    bytes.resize(code + 0x2000, 0);
    bytes[pe + 6..pe + 8].copy_from_slice(&((count + 1) as u16).to_le_bytes());
    put(bytes, entry + 8, 0x2000);
    put(bytes, entry + 12, rva);
    put(bytes, entry + 16, 0x2000);
    put(bytes, entry + 20, code as u32);
    put(bytes, entry + 36, 0x20000000);
    for row in bytes[map..map + 70 * 113].as_chunks_mut::<113>().0 {
        for cell in &mut row[..109] {
            if *cell == 0 {
                *cell = b' ';
            }
        }
    }
    bytes[map + 100..map + 103].copy_from_slice(b".+*");
    let c = &mut bytes[code..];
    c[0] = 0xbb;
    put(c, 1, map_va);
    c[5] = 0xbf;
    put(c, 6, 0x1731a52b);
    instruction(c, 10, &[0x33, 0xd2]);
    instruction(c, 12, &[0x2b, 0xfb]);
    for (at, op) in [
        (0x100, &[0xd9, 5][..]),
        (0x106, &[0xd8, 0x0d][..]),
        (0x10c, &[0x6a, 37][..]),
        (0x10e, &[0xd8, 0x25][..]),
        (0x114, &[0xd9, 0x1d][..]),
        (0x11a, &[0xd9, 5][..]),
        (0x120, &[0xd8, 0x0d][..]),
        (0x126, &[0xd8, 0x2d][..]),
        (0x12c, &[0xd9, 0x1d][..]),
    ] {
        instruction(c, at, op);
    }
    for (at, offset) in [
        (0x102, 0x1400),
        (0x108, 0x1410),
        (0x110, 0x145c),
        (0x11c, 0x1404),
        (0x122, 0x1410),
        (0x128, 0x1458),
    ] {
        put(c, at, base + offset);
    }
    for (at, op) in [
        (0x200, &[0xd9, 0x47, 0xf1][..]),
        (0x203, &[0xd8, 0x25][..]),
        (0x209, &[0x83, 0xc7, 61][..]),
        (0x20c, &[0x4a][..]),
        (0x20d, &[0xd9, 0x5f, 0xe1][..]),
        (0x210, &[0xd9, 0x47, 0xe5][..]),
        (0x213, &[0xd8, 0x25][..]),
        (0x219, &[0xd9, 0x5f, 0xe5][..]),
        (0x21c, &[0x75, (-27i8) as u8][..]),
    ] {
        instruction(c, at, op);
    }
    put(c, 0x205, base + 0x1454);
    put(c, 0x215, base + 0x1450);
    for (code, table, stride, role) in [(0x1100, 0x1200, 46, "kind"), (0x1150, 0x1300, 84, "class")]
    {
        c[code] = 0xba;
        put(c, code + 1, base + table as u32);
        for (at, op) in [
            (5, &[0x52][..]),
            (6, &[0x57][..]),
            (7, &[0xe8][..]),
            (12, &[0x83, 0xc4, 12][..]),
            (15, &[0x85, 0xd2][..]),
            (17, &[0x75, 5][..]),
            (19, &[0x8b, 0xf1][..]),
            (21, &[0x83, 0xc2, stride][..]),
            (24, &[0x41][..]),
            (25, &[0x81, 0xfa][..]),
            (31, &[0x7c, (-25i8) as u8][..]),
            (33, &[0x5b][..]),
            (34, &[0x5a][..]),
            (35, &[0x8b, 0xc1][..]),
            (37, &[0x5f][..]),
            (38, &[0x5b][..]),
            (39, &[0xc3][..]),
        ] {
            instruction(c, code + at, op);
        }
        put(c, code + 27, base + table as u32 + u32::from(stride) * 3);
        for i in 0..3 {
            let name = format!("Invented_{role}_{i}");
            let at = table + i * usize::from(stride);
            c[at..at + name.len()].copy_from_slice(name.as_bytes());
        }
    }
}
fn instruction(bytes: &mut [u8], at: usize, opcode: &[u8]) {
    assert!(opcode.len() <= 3);
    bytes[at..at + opcode.len()].copy_from_slice(opcode);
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

include!("resource_oracles.rs");
use super::*;
use crate::{
    executable::notice::Report,
    game_data::{
        Availability, GameDataStore,
        presentation::{
            CHARACTER_ART, MARKER_COLORS, OWNER_COLORS, STARTUP_SCENE, STRATEGIC_SELECTORS,
        },
    },
};
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
// Authored tables and instructions. Source base, section RVA and raw offset move independently.
fn fixture(base: u32, rva: u32, raw: usize, copies: usize) -> Vec<u8> {
    let mut b = vec![0xa5; raw + copies * 0x1000];
    b[..0x400].fill(0);
    b[..2].copy_from_slice(b"MZ");
    put(&mut b, 0x3c, 0x80);
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    b[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    b[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    b[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut b, 0xb4, base);
    for (i, (rva, offset, len, flags)) in [
        (0x1000, 0x400, 0x400, 0x60000020),
        (rva, raw, copies * 0x1000, 0xc0000040),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 0x178 + i * 40;
        put(&mut b, at + 8, len as u32);
        put(&mut b, at + 12, rva);
        put(&mut b, at + 16, len as u32);
        put(&mut b, at + 20, offset as u32);
        put(&mut b, at + 36, flags);
    }
    let mut code = 0x400;
    for copy in 0..copies {
        let start = raw + copy * 0x1000;
        for i in 0..19 {
            put(&mut b, start + i * 4, 0xff123400 + i as u32);
        }
        for i in 0..10 {
            let at = start + 0x100 + i * 40;
            for (field, value) in [
                (0, 0xff214300 + i as u32),
                (8, 11 + i as u32),
                (16, 33 + i as u32),
                (28, 77 + i as u32),
            ] {
                put(&mut b, at + field, value);
            }
        }
        for i in 0..8 {
            put(&mut b, start + 0x500 + i * 4, (i * 3 + 1) as u32);
        }
        for i in 0..17 {
            for (j, v) in [i as u32 + 7, 300 + i as u32, 0xff526700 + i as u32]
                .into_iter()
                .enumerate()
            {
                put(&mut b, start + 0x600 + i * 12 + j * 4, v);
            }
        }
        for pose in 0..3 {
            for end in 0..2 {
                for i in 0..10 {
                    put(
                        &mut b,
                        start + 0x700 + pose * 80 + end * 40 + i * 4,
                        (pose * 17 + end * 9 + i + 2) as u32,
                    );
                }
            }
        }
        for (offset, fields) in [
            (0, &[0, 12, 36, 56, 68, 72][..]),
            (0x100, &[0, 8, 12, 16, 28]),
            (0x500, &[0, 12, 16, 28]),
            (0x600, &[0, 4, 8]),
            (0x700, &[0, 40, 80, 120, 160, 200]),
        ] {
            for field in fields {
                b[code] = 0x68;
                put(
                    &mut b,
                    code + 1,
                    base + rva + (copy * 0x1000 + offset) as u32 + field,
                );
                code += 5;
            }
        }
    }
    b
}
fn store(bytes: &[u8]) -> GameDataStore {
    let image = PeImage::parse(bytes).unwrap();
    let mut b = StoreBuilder::new(Report::default());
    extract(&image, &mut b).unwrap();
    b.finish().unwrap()
}
#[test]
fn moved_tables_produce_identical_owned_items() {
    let a = fixture(0x600000, 0x7000, 0x800, 1);
    let b = fixture(0xb00000, 0x20000, 0xc00, 1);
    let (a, b) = (store(&a), store(&b));
    assert_eq!(a.get(TEXT_PALETTE).unwrap(), b.get(TEXT_PALETTE).unwrap());
    assert_eq!(
        a.get(CHARACTER_STYLES).unwrap(),
        b.get(CHARACTER_STYLES).unwrap()
    );
    assert_eq!(
        a.get(BLOCK_MEMBERSHIP).unwrap(),
        b.get(BLOCK_MEMBERSHIP).unwrap()
    );
    assert_eq!(
        a.get(STRATEGIC_ICONS).unwrap(),
        b.get(STRATEGIC_ICONS).unwrap()
    );
    assert_eq!(
        a.get(AUCTION_FRAMES).unwrap(),
        b.get(AUCTION_FRAMES).unwrap()
    );
}
#[test]
fn equal_duplicate_candidates_are_ambiguous() {
    let bytes = fixture(0x600000, 0x7000, 0x800, 2);
    let s = store(&bytes);
    for key in [
        TEXT_PALETTE.id(),
        CHARACTER_STYLES.id(),
        BLOCK_MEMBERSHIP.id(),
        STRATEGIC_ICONS.id(),
        AUCTION_FRAMES.id(),
    ] {
        assert_eq!(
            s.info(&key).unwrap().availability,
            Availability::Unavailable(Absence::Ambiguous)
        );
    }
    assert!(s.require_city("authored city").is_ok());
}
#[test]
fn malformed_membership_disables_only_its_family_and_notices_once() {
    let mut bytes = fixture(0x600000, 0x7000, 0x800, 1);
    put(&mut bytes, 0x800 + 0x500, 99);
    let s = store(&bytes);
    for _ in 0..3 {
        assert!(s.get(BLOCK_MEMBERSHIP).is_err());
    }
    assert!(s.get(TEXT_PALETTE).is_ok());
    assert!(s.get(STRATEGIC_ICONS).is_ok());
    assert_eq!(
        s.capabilities()
            .notices()
            .iter()
            .filter(|n| n.feature == "Block report membership")
            .count(),
        1
    );
}
#[test]
fn missing_references_and_section_boundary_do_not_select_partial_tables() {
    let mut bytes = fixture(0x600000, 0x7000, 0x800, 1);
    put(&mut bytes, 0x401, 0x607000 + 0xff0);
    assert!(store(&bytes).get(TEXT_PALETTE).is_err());
}
fn original(key: &str) {
    let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let source = Source::new(image.raw());
    let offsets = source.known.unwrap();
    let oracle = RESOURCE_OFFSETS[match key {
        "EXE_10" => 0,
        "EXE_12" => 1,
        "EXE_13" => 2,
        _ => 3,
    }];

    // The production store, so every item is the one the game requests.
    let s = image.game_data().unwrap();
    let resources = s.get(PANEL_RESOURCES).unwrap();
    let fonts = s.get(crate::game_data::process::FONT_PATHS).unwrap();
    let names = fonts
        .collections
        .iter()
        .map(Vec::as_slice)
        .chain([resources.cursor.as_bytes(), resources.billboards.as_bytes()])
        .chain(resources.meshes.iter().map(String::as_bytes));
    assert_eq!(names.clone().count(), oracle.len());
    for (name, offset) in names.zip(oracle) {
        let tail = &bytes[*offset..];
        let end = tail.iter().position(|b| *b == 0).unwrap();
        assert!(name == &tail[..end], "resource differs from its own source");
    }
    // Records owned by the render items, checked at this copy's own positions.
    let version = match key {
        "EXE_10" => 0,
        "EXE_12" => 1,
        "EXE_13" => 2,
        _ => 3,
    };
    let scene = s.get(STARTUP_SCENE).unwrap();
    let mascot =
        &crate::executable::model_references::TransportModelReferences::extract(image.raw())
            .unwrap()
            .ambient[16];
    let models = scene.furniture.iter().chain(&scene.players).chain([mascot]);
    let model_offsets = AUCTION_OFFSETS[version]
        .iter()
        .chain(&RESULT_OFFSETS[version]);
    assert_eq!(models.clone().count(), model_offsets.clone().count());
    for (name, &offset) in models.zip(model_offsets) {
        let tail = &bytes[offset..];
        let end = tail.iter().position(|b| *b == 0).unwrap();
        assert!(
            name.as_bytes() == &tail[..end],
            "scene model differs from its own source"
        );
    }
    let rounding_offset = match key {
        "EXE_10" => 0x11a050,
        "EXE_12" => 0x11b050,
        "EXE_13" => 0x123050,
        _ => 0x125050,
    };
    let expected = f64::from_le_bytes(
        bytes[rounding_offset..rounding_offset + 8]
            .try_into()
            .unwrap(),
    );
    assert_eq!(
        s.get(REPORT_ROUNDING).unwrap().bias.to_bits(),
        expected.to_bits()
    );

    let (factors, people, profit, labels) = match key {
        "EXE_10" => (
            [0x11a04c, 0x11a02c, 0x11a048],
            0x1236d0,
            0x11a040,
            [0x123a7c, 0x123a94],
        ),
        "EXE_12" => (
            [0x11b048, 0x11b02c, 0x11b044],
            0x1246b0,
            0x11b040,
            [0x124a5c, 0x124a74],
        ),
        "EXE_13" => (
            [0x123048, 0x12302c, 0x123044],
            0x1316b0,
            0x123040,
            [0x131a5c, 0x131a74],
        ),
        _ => (
            [0x125048, 0x12502c, 0x125044],
            0x1336b0,
            0x125040,
            [0x133a5c, 0x133a74],
        ),
    };
    let scalar = |at| word(&bytes[at..]);
    assert!(
        s.get(UTILITY_PROJECTIONS)
            .unwrap()
            .factors
            .map(f32::to_bits)
            == factors.map(scalar)
    );
    assert!(s.get(MARKER_COLORS).unwrap().states == words::<3>(&bytes[people..]));
    assert!(s.get(PROPERTY_REPORT).unwrap().initial.to_bits() == scalar(profit));
    for (label, offset) in s
        .get(AUCTION_TIMER_LABELS)
        .unwrap()
        .labels
        .iter()
        .zip(labels)
    {
        let tail = &bytes[offset..];
        let end = tail.iter().position(|b| *b == 0).unwrap();
        assert!(label == &tail[..end]);
    }
    let at = |family: usize, len| &bytes[offsets[family]..offsets[family] + len];
    assert_eq!(s.get(TEXT_PALETTE).unwrap(), &palette(at(0, 76)).unwrap());
    assert_eq!(
        s.get(CHARACTER_STYLES).unwrap(),
        &characters(at(1, 400)).unwrap()
    );
    // The records' other columns and both orders come from the render items.
    let column = |field: usize| -> [u32; 10] {
        std::array::from_fn(|row| word(&at(1, 400)[row * 40 + field..]))
    };
    assert_eq!(s.get(OWNER_COLORS).unwrap().primary, column(0));
    assert_eq!(s.get(CHARACTER_ART).unwrap().portraits, column(8));
    let orders: [usize; 2] = match key {
        "EXE_10" => [0x12be54, 0x12c2a8],
        "EXE_12" => [0x12ccec, 0x12d140],
        "EXE_13" => [0x139d1c, 0x13a170],
        _ => [0x13bdc4, 0x13c218],
    };
    let selectors = s.get(STRATEGIC_SELECTORS).unwrap();
    assert_eq!(selectors.business_order, words::<45>(&bytes[orders[0]..]));
    assert_eq!(selectors.commodity_order, words::<32>(&bytes[orders[1]..]));
    assert_eq!(
        s.get(BLOCK_MEMBERSHIP).unwrap(),
        &membership(at(2, 32)).unwrap()
    );
    let mut expected = icons(at(3, 204)).unwrap();
    for row in &mut expected.rows {
        row.label = super::super::text::TextKey(image.canonical_text_id(row.label.0));
    }
    assert_eq!(s.get(STRATEGIC_ICONS).unwrap(), &expected);
    assert_eq!(s.get(AUCTION_FRAMES).unwrap(), &frames(at(4, 240)).unwrap());
    // The same file treated as an unknown build must find the same tables.
    let discover = Source::with_known(image.raw(), None);
    assert_eq!(
        discover
            .locate(0, 76, &[0, 12, 36, 56, 68, 72], palette)
            .unwrap(),
        *s.get(TEXT_PALETTE).unwrap()
    );
    assert_eq!(
        discover
            .locate(1, 400, &[0, 8, 12, 16, 28], characters)
            .unwrap(),
        *s.get(CHARACTER_STYLES).unwrap()
    );
    assert_eq!(
        discover
            .locate(2, 32, &[0, 12, 16, 28], membership)
            .unwrap(),
        *s.get(BLOCK_MEMBERSHIP).unwrap()
    );
    assert_eq!(
        discover.locate(3, 204, &[0, 4, 8], icons).unwrap(),
        icons(at(3, 204)).unwrap()
    );
    assert_eq!(
        discover
            .locate(4, 240, &[0, 40, 80, 120, 160, 200], frames)
            .unwrap(),
        *s.get(AUCTION_FRAMES).unwrap()
    );
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn v14_items_equal_own_source() {
    original("EXE");
}
#[test]
#[ignore = "requires supplied original 1.3 executable"]
fn v13_items_equal_own_source() {
    original("EXE_13");
}
#[test]
#[ignore = "requires supplied original 1.2 executable"]
fn v12_items_equal_own_source() {
    original("EXE_12");
}
#[test]
#[ignore = "requires supplied original 1.0 executable"]
fn v10_items_equal_own_source() {
    original("EXE_10");
}
fn resource_fixture() -> Vec<u8> {
    let mut bytes = fixture(0x600000, 0x7000, 0x800, 1);
    let mut next = 0x1100;
    let mut name = |bytes: &mut [u8], value: String| {
        let at = next;
        bytes[at..at + value.len()].copy_from_slice(value.as_bytes());
        bytes[at + value.len()] = 0;
        next += value.len() + 1;
        0x607000 + (at - 0x800) as u32
    };
    let fonts: Vec<_> = (0..5)
        .map(|i| name(&mut bytes, format!("authored/font-{i}.gtd")))
        .collect();
    let mut at = 0x4b0;
    for i in [0, 1, 2, 0, 1, 2, 3, 4] {
        bytes[at] = 0x68;
        put(&mut bytes, at + 1, fonts[i]);
        at += 5;
    }
    for i in 0..46 {
        let path = name(&mut bytes, format!("authored/mesh-{i}.tm"));
        bytes[at] = 0x56;
        bytes[at + 1] = 0x68;
        put(&mut bytes, at + 2, 0x607c00 + i * 16);
        bytes[at + 6] = 0x68;
        put(&mut bytes, at + 7, path);
        bytes[at + 11] = 0xe8;
        put(
            &mut bytes,
            at + 12,
            0x601010u32.wrapping_sub(0x601000 + (at - 0x400) as u32 + 16),
        );
        at += 16;
    }
    bytes
}
#[test]
fn source_registration_roles_preserve_cursor_billboards_and_mesh_order() {
    let bytes = resource_fixture();
    let data = store(&bytes);
    let resources = data.get(PANEL_RESOURCES).unwrap();
    assert_eq!(resources.cursor, "authored/font-3.gtd");
    assert_eq!(resources.billboards, "authored/font-4.gtd");
    assert_eq!(resources.meshes.len(), 46);
    for (i, path) in resources.meshes.iter().enumerate() {
        assert_eq!(path, &format!("authored/mesh-{i}.tm"));
    }
}

#[test]
fn registration_source_rebasing_preserves_owned_paths() {
    let original = resource_fixture();
    let mut moved = original.clone();
    put(&mut moved, 0xb4, 0xb00000);
    for at in 0x400..0x7fd {
        let address = word(&moved[at..]);
        if (0x607000..0x608000).contains(&address) {
            put(&mut moved, at, address + 0x500000);
        }
    }
    assert_eq!(
        store(&original).get(PANEL_RESOURCES).unwrap(),
        store(&moved).get(PANEL_RESOURCES).unwrap()
    );
}
#[test]
fn rounding_instruction_shape_reads_moved_authored_operand() {
    for (base, rva, raw) in [(0x600000, 0x7000, 0x800), (0xb00000, 0x20000, 0xc00)] {
        let mut b = fixture(base, rva, raw, 1);
        let at = 0x700;
        // Invented register/SIB operands, addresses, branch/call displacements
        // and clamp immediate; no bytes are copied from a source executable.
        b[at..at + 3].copy_from_slice(&[0xd9, 0x04, 0xad]);
        put(&mut b, at + 3, 0x31726485);
        b[at + 7..at + 9].copy_from_slice(&[0xdc, 0x05]);
        put(&mut b, at + 9, base + rva + 0x900);
        b[at + 13] = 0xe8;
        put(&mut b, at + 14, 0x10293847);
        b[at + 18..at + 25].copy_from_slice(&[0x8b, 0xf8, 0x83, 0xff, 71, 0x7e, 9]);
        b[at + 25] = 0xbf;
        put(&mut b, at + 26, 71);
        b[raw + 0x900..raw + 0x908].copy_from_slice(&17.0625f64.to_le_bytes());
        assert_eq!(
            store(&b).get(REPORT_ROUNDING).unwrap().bias.to_bits(),
            17.0625f64.to_bits()
        );
    }
}
#[test]
fn adjacent_routine_using_same_loader_is_not_part_of_font_registration() {
    let mut b = resource_fixture();
    let first = 0x4b0 + 8 * 5;
    let end = first + 46 * 16;
    b[end..end + 4].copy_from_slice(&[0x83, 0xc4, 29, 0xc3]);
    let at = end + 4;
    b[at] = 0x6a;
    b[at + 1] = 63;
    b[at + 2] = 0x68;
    put(&mut b, at + 3, 0x607ff0);
    let path = word(&b[first + 7..]);
    b[at + 7] = 0x68;
    put(&mut b, at + 8, path);
    b[at + 12] = 0xe8;
    put(
        &mut b,
        at + 13,
        0x601010u32.wrapping_sub(0x601000 + (at - 0x400) as u32 + 17),
    );
    assert_eq!(store(&b).get(PANEL_RESOURCES).unwrap().meshes.len(), 46);
}
fn reports_fixture(base: u32, rva: u32, raw: usize) -> Vec<u8> {
    let mut b = fixture(base, rva, raw, 1);
    let address = |offset| base + rva + offset;
    for i in 0..3 {
        let at = 0x4b0 + i * 48;
        b[at..at + 6].copy_from_slice(&[0xd9, 0x44, 0x24, 71, 0xd8, 0x0d]);
        put(&mut b, at + 6, address(0x900 + i as u32 * 4));
        b[at + 10..at + 17].copy_from_slice(&[0x83, 0xc4, 28, 0xd9, 0x1c, 0x24, 0xe8]);
        put(
            &mut b,
            at + 17,
            (base + 0x1010).wrapping_sub(base + 0x1000 + (at - 0x400) as u32 + 21),
        );
        put(
            &mut b,
            raw + 0x900 + i * 4,
            (13.25 + i as f32 * 0.75).to_bits(),
        );
    }
    let at = 0x640;
    b[at..at + 2].copy_from_slice(&[0xd9, 0x05]);
    put(&mut b, at + 2, address(0x960));
    b[at + 6..at + 10].copy_from_slice(&[0x8d, 0x42, 0x24, 0xbb]);
    put(&mut b, at + 10, 13);
    b[at + 14..at + 23].copy_from_slice(&[0xd8, 0x00, 0x83, 0xc0, 4, 0x4b, 0x75, 0xf8, 0xc3]);
    put(&mut b, raw + 0x960, (-19.375f32).to_bits());
    for (offset, label) in [
        (0x980, b"authored clock label".as_slice()),
        (0x9a0, b"authored winner"),
    ] {
        b[raw + offset..raw + offset + label.len()].copy_from_slice(label);
        b[raw + offset + label.len()] = 0;
    }
    let at = 0x680;
    for (offset, label) in [(0, 0x9a0), (24, 0x980)] {
        b[at + offset..at + offset + 2].copy_from_slice(&[0x81, 0xc6]);
        put(&mut b, at + offset + 2, 0x630);
        b[at + offset + 6] = 0x68;
        put(&mut b, at + offset + 7, address(label));
        b[at + offset + 11..at + offset + 13].copy_from_slice(&[0x56, 0xe8]);
        put(
            &mut b,
            at + offset + 13,
            (base + 0x1020).wrapping_sub(base + 0x1000 + (at + offset - 0x400) as u32 + 17),
        );
    }
    b[at + 17..at + 24].copy_from_slice(&[0x83, 0xc4, 20, 0x5e, 0xc2, 20, 0]);
    b
}
#[test]
fn moved_report_operands_preserve_bits_and_timer_label_roles() {
    for (base, rva, raw) in [(0x600000, 0x7000, 0x800), (0xb00000, 0x20000, 0xc00)] {
        let b = reports_fixture(base, rva, raw);
        let s = store(&b);
        assert_eq!(
            s.get(UTILITY_PROJECTIONS).unwrap().factors,
            [13.25, 14., 14.75]
        );
        assert_eq!(
            s.get(PROPERTY_REPORT).unwrap().initial.to_bits(),
            (-19.375f32).to_bits()
        );
        assert_eq!(
            s.get(AUCTION_TIMER_LABELS).unwrap().labels,
            [
                b"authored clock label".to_vec(),
                b"authored winner".to_vec()
            ]
        );
    }
}

use super::*;
use crate::{
    executable::world::testing::write_catalogs, game_data::cards::testing::seed_category_predicate,
};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
pub(in crate::executable::cards) fn fixture(
    table: usize,
    lower: i8,
    upper: i8,
    register: u8,
) -> (Vec<u8>, usize) {
    let mut bytes = vec![0; 0x6000];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x900000);
    for (at, value) in [
        (0x180, 0x5e00),
        (0x184, 0x3000),
        (0x188, 0x5e00),
        (0x18c, 0x200),
        (0x19c, 0x40000040),
    ] {
        put(&mut bytes, at, value);
    }
    write_catalogs(&mut bytes, table, 0x4000);
    // Preserve all district identities despite the varied source location.
    let code = seed_category_predicate(&mut bytes, table, lower, upper, register);
    (bytes, code)
}
#[test]
fn moved_predicate_reads_its_own_bounds_and_category_catalog() {
    for (table, lower, upper, register) in [
        (0x380, 2, 4, 0),
        (0x907, 4, 7, 1),
        (0x2100, -3, 5, 2),
        (0xa20, 6, 8, 3),
    ] {
        let (bytes, _) = fixture(table, lower, upper, register);
        let image = PeImage::parse(&bytes).unwrap();
        let product = image.game_data().unwrap().get(CATEGORY_SELECTION).unwrap();
        for (i, blocked) in product.blocked.iter().enumerate() {
            let district = i32::from(bytes[table + i * 88 + 4]);
            assert_eq!(
                *blocked,
                district == 0 || (district > i32::from(lower) && district <= i32::from(upper))
            );
        }
        assert_eq!(
            super::super::super::world::category_catalog(image.raw())
                .unwrap()
                .rows[0]
                .district,
            0
        );
    }
}
#[test]
fn ambiguous_predicates_and_wrong_catalog_references_are_unavailable() {
    let (mut bytes, at) = fixture(0x380, 2, 4, 1);
    let copy = bytes[at - 2..at + 27].to_vec();
    bytes[at + 64..at + 64 + copy.len()].copy_from_slice(&copy);
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(CATEGORY_SELECTION)
            .unwrap_err()
            .reason,
        Absence::Ambiguous
    );
    let (mut bytes, at) = fixture(0x380, 2, 4, 1);
    put(&mut bytes, at + 3, 0x903700);
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(CATEGORY_SELECTION)
            .unwrap_err()
            .reason,
        Absence::Missing
    );
}
#[test]
fn missing_predicate_keeps_city_available_with_one_notice() {
    let (mut bytes, at) = fixture(0x380, 2, 4, 1);
    bytes[at] = 0;
    let image = PeImage::parse(&bytes).unwrap();
    for _ in 0..3 {
        assert!(image.game_data().unwrap().get(CATEGORY_SELECTION).is_err());
    }
    let data = image.game_data().unwrap();
    assert!(data.require_city("invented_city").is_ok());
    assert_eq!(
        data.capabilities()
            .notices()
            .iter()
            .filter(|n| n.feature == "Event card targeting")
            .count(),
        1
    );
}
#[test]
fn damaged_branch_or_register_relationship_is_not_a_predicate() {
    for delta in [8, 10, 12, 15, 17, 20, 22, 24, 26] {
        let (mut bytes, at) = fixture(0x380, 2, 4, 1);
        bytes[at + delta] ^= 1;
        let image = PeImage::parse(&bytes).unwrap();
        assert!(
            image.game_data().unwrap().get(CATEGORY_SELECTION).is_err(),
            "operand {delta}"
        );
    }
}
#[test]
#[ignore = "requires supplied executable fixtures"]
fn supplied_predicate_matches_each_copys_own_category_and_instruction_operands() {
    for ((fixture, table), expected_at) in [
        ("EXE_10", 0x128548),
        ("EXE_12", 0x129568),
        ("EXE_13", 0x136598),
        ("EXE", 0x1385a0),
    ]
    .into_iter()
    .zip(POSITIONS)
    {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let catalog = super::super::super::world::category_catalog(image.raw()).unwrap();
        let (discovered, at) = discover(image.raw(), &catalog, false).unwrap();
        assert_eq!(at, expected_at, "{fixture} predicate source");
        let product = image.game_data().unwrap().get(CATEGORY_SELECTION).unwrap();
        assert_eq!(*product, discovered, "{fixture}");
        let lower = i32::from(bytes[at + 13] as i8);
        let upper = i32::from(bytes[at + 18] as i8);
        for (i, actual) in product.blocked.iter().enumerate() {
            let own_district = i32::from(bytes[table + i * 88 + 4]);
            assert_eq!(
                *actual,
                (own_district == 0 || (own_district > lower && own_district <= upper))
                    && bytes[at + 25] != 0,
                "{fixture} category {i}"
            );
        }
    }
}

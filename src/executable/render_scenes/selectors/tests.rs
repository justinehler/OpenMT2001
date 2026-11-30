use super::*;
use crate::executable::model_references::tests::Fixture;
fn loop_code(f: &mut Fixture, table: u32, count: u32) {
    // Authored register choice: EDI walks the table, EBP counts, EDX bounds.
    f.emit(&[0xbf]);
    f.emit(&table.to_le_bytes());
    let target = f.cursor;
    f.emit(&[0x8b, 0x1f, 0x90]);
    f.emit(&[0x8b, 0x15]);
    f.emit(&count.to_le_bytes());
    f.emit(&[0x45, 0x83, 0xc7, 4, 0x3b, 0xea, 0x72]);
    let displacement = (target as isize - f.cursor as isize - 1) as i8;
    f.emit(&[displacement as u8, 0xc3]);
}
fn fixture(shift: usize) -> (Fixture, StrategicSelectors) {
    let mut f = Fixture::new();
    f.cursor += shift;
    let base = 0x722000 + shift as u32;
    let business_order = std::array::from_fn(|i| (i as u32 * 11) % 45);
    let commodity_order = std::array::from_fn(|i| (i as u32 * 7) % 32);
    let default_colors = [0x12345678u32, 0x23456789, 0x3456789a, 0x456789ab];
    for (offset, values) in [
        (0x11200, &business_order[..]),
        (0x11300, &commodity_order[..]),
        (0x11400, &default_colors[..]),
        (0x11500, &[42u32, 31][..]),
    ] {
        for (i, value) in values.iter().enumerate() {
            let at = offset + shift + i * 4;
            f.bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    loop_code(&mut f, base, base + 0x300);
    loop_code(&mut f, base + 0x100, base + 0x304);
    for row in 0..4 {
        f.emit(&[0x8b, 0x1d]);
        f.emit(&(base + 0x200 + row * 4).to_le_bytes());
        f.emit(&[0x89, 0x9f]);
        f.emit(&(0x2d4u32 + row * 4).to_le_bytes());
    }
    f.emit(&[0xc3]);
    (
        f,
        StrategicSelectors {
            business_order,
            commodity_order,
            business_count: 42,
            commodity_count: 31,
            default_colors,
        },
    )
}
#[test]
fn moved_strategic_orders_keep_source_counts_and_colour_fields() {
    for shift in [0, 0x1000] {
        let (f, expected) = fixture(shift);
        assert_eq!(locate(&RawPe::parse(&f.bytes).unwrap()).unwrap(), expected);
    }
}
#[test]
fn competing_selector_loops_are_ambiguous() {
    let (mut f, _) = fixture(0);
    let (other, _) = fixture(0x1000);
    f.bytes[0x1200..other.cursor].copy_from_slice(&other.bytes[0x1200..other.cursor]);
    f.bytes[0x12200..0x12510].copy_from_slice(&other.bytes[0x12200..0x12510]);
    assert_eq!(
        locate(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
        Absence::Ambiguous
    );
}
#[test]
#[ignore = "requires supplied executable versions"]
fn original_selectors_equal_each_builds_own_fields() {
    for (key, business, commodity, business_count, commodity_count, palette) in [
        ("EXE_10", 0x12be54, 0x12c2a8, 0x11ac18, 0x11ac3c, 0x125944),
        ("EXE_12", 0x12ccec, 0x12d140, 0x11bc18, 0x11bc3c, 0x126920),
        ("EXE_13", 0x139d1c, 0x13a170, 0x123c20, 0x123c44, 0x133920),
        ("EXE", 0x13bdc4, 0x13c218, 0x125c30, 0x125c54, 0x135920),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let actual = locate(&raw).unwrap();
        for (row, value) in actual.business_order.into_iter().enumerate() {
            assert!(
                value == word(&bytes, business + row * 4).unwrap(),
                "build {key}, business order {row}"
            );
        }
        for (row, value) in actual.commodity_order.into_iter().enumerate() {
            assert!(
                value == word(&bytes, commodity + row * 4).unwrap(),
                "build {key}, commodity order {row}"
            );
        }
        for (row, value) in actual.default_colors.into_iter().enumerate() {
            assert!(
                value == word(&bytes, palette + row * 4).unwrap(),
                "build {key}, palette {row}"
            );
        }
        assert!(
            actual.business_count == word(&bytes, business_count).unwrap(),
            "build {key}, business count"
        );
        assert!(
            actual.commodity_count == word(&bytes, commodity_count).unwrap(),
            "build {key}, commodity count"
        );
    }
}

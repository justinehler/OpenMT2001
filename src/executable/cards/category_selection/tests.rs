use super::*;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

pub(in crate::executable::cards) fn minimal_pe() -> Vec<u8> {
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
    bytes
}

#[test]
fn store_holds_module_category_selection() {
    let bytes = minimal_pe();
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        *image.game_data().unwrap().get(CATEGORY_SELECTION).unwrap(),
        gameplay_values::cards::CATEGORY_SELECTION
    );
}

#[test]
#[ignore = "requires supplied executable fixtures"]
fn module_category_selection_matches_supplied_executables() {
    for ((fixture, table), at) in [
        ("EXE_10", 0x128548),
        ("EXE_12", 0x129568),
        ("EXE_13", 0x136598),
        ("EXE", 0x1385a0),
    ]
    .into_iter()
    .zip([0x75b7c, 0x75c3c, 0x764cc, 0x768fc])
    {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let product = image.game_data().unwrap().get(CATEGORY_SELECTION).unwrap();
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

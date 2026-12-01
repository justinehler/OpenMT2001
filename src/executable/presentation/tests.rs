use super::*;
use crate::{
    executable::notice::Report,
    game_data::{Availability, GameDataStore},
    pe::PeImage,
};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
// Entirely invented data and PE metadata; the source section and base move.
fn fixture(base: u32, data_rva: u32, offset: usize, copies: usize) -> Vec<u8> {
    let mut bytes = vec![0xa5; offset + copies * 0x3000];
    bytes[..0x400].fill(0);
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, base);
    for (i, (rva, start, len, flags)) in [
        (0x1000, 0x400, 0x100, 0x60000020),
        (data_rva, offset, copies * 0x3000, 0xc0000040),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 0x178 + i * 40;
        put(&mut bytes, at + 8, len as u32);
        put(&mut bytes, at + 12, rva);
        put(&mut bytes, at + 16, len as u32);
        put(&mut bytes, at + 20, start as u32);
        put(&mut bytes, at + 36, flags);
    }
    let mut operand = 0x400;
    for copy in 0..copies {
        let start = offset + copy * 0x3000;
        let material = start + 0x200;
        for i in 0..45 {
            bytes[material + i] = u8::from(i % 3 != 0);
        }
        let appearance = start + 0x300;
        for i in 0..44 {
            put(&mut bytes, appearance + i * 4, (i * 3 + 2) as u32);
        }
        for at in [
            material,
            appearance,
            appearance + 44,
            appearance + 88,
            appearance + 132,
        ] {
            if at == material {
                bytes[operand..operand + 2].copy_from_slice(&[0x38, 0x99]);
                operand += 2;
            }
            put(&mut bytes, operand, base + data_rva + (at - offset) as u32);
            operand += 4;
        }
    }
    bytes
}
fn store(bytes: &[u8]) -> GameDataStore {
    let image = PeImage::parse(bytes).unwrap();
    let mut builder = StoreBuilder::new(Report::default());
    extract(image.raw(), &mut builder).unwrap();
    builder.finish().unwrap()
}
#[test]
fn moved_layouts_and_base_produce_identical_named_products() {
    let a = fixture(0x600000, 0x4000, 0x800, 1);
    let b = fixture(0xa00000, 0x9000, 0xc00, 1);
    let (a, b) = (store(&a), store(&b));
    assert_eq!(a.get(MATERIALS).unwrap(), b.get(MATERIALS).unwrap());
    assert_eq!(
        a.get(APPEARANCE_MATERIALS).unwrap(),
        b.get(APPEARANCE_MATERIALS).unwrap()
    );
}
fn a_fixture() -> Vec<u8> {
    fixture(0x600000, 0x4000, 0x800, 1)
}
#[test]
fn duplicate_candidates_are_ambiguous_even_when_equal() {
    let bytes = fixture(0x600000, 0x4000, 0x800, 2);
    let data = store(&bytes);
    for id in [MATERIALS.id(), APPEARANCE_MATERIALS.id()] {
        assert_eq!(
            data.info(&id).unwrap().availability,
            Availability::Unavailable(Absence::Ambiguous)
        );
    }
    assert!(data.require_city("invented city").is_ok());
}
#[test]
fn references_must_agree_and_not_cross_sections() {
    let mut bytes = a_fixture();
    put(&mut bytes, 0x402, 0);
    assert!(store(&bytes).get(MATERIALS).is_err());
    let mut bytes = a_fixture();
    put(&mut bytes, 0x406, 0x604000 + 0x3000 - 4);
    assert!(store(&bytes).get(APPEARANCE_MATERIALS).is_err());
}
fn verify_original(key: &str) {
    let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let source = Source::new(image.raw());
    let offsets = source
        .known
        .expect("oracle requires privately verified offset metadata");
    let data = image.game_data().unwrap();
    let at = |offset, len| &bytes[offset..offset + len];
    assert!(
        data.get(APPEARANCE_MATERIALS).unwrap() == &decode_appearance(at(offsets[1], 176)).unwrap()
    );
    if offsets[0] != 0 {
        assert!(data.get(MATERIALS).unwrap() == &decode_materials(at(offsets[0], 45)).unwrap());
    }
    // Also exercise discovery without whole-file identity fast paths.
    let mut discover = source;
    discover.known = None;
    assert!(
        discover.locate(0, 45, &[0], decode_materials).unwrap().0 == *data.get(MATERIALS).unwrap()
    );
    assert!(
        discover
            .locate(1, 176, &[0, 44, 88, 132], decode_appearance)
            .unwrap()
            .0
            == *data.get(APPEARANCE_MATERIALS).unwrap()
    );
}

#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn v14_products_equal_own_source() {
    verify_original("EXE");
}
#[test]
#[ignore = "requires supplied original 1.3 executable"]
fn v13_products_equal_own_source() {
    verify_original("EXE_13");
}
#[test]
#[ignore = "requires supplied original 1.2 executable"]
fn v12_products_equal_own_source() {
    verify_original("EXE_12");
}
#[test]
#[ignore = "requires supplied original 1.0 executable"]
fn v10_products_equal_own_source() {
    verify_original("EXE_10");
}

/// The supplied 1.4 executable and the file offset of its tree palette.
fn original_14() -> (Vec<u8>, usize) {
    (
        std::fs::read(crate::fixtures::path("EXE")).unwrap(),
        0x1455f0,
    )
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_pulse_lights_equal_the_supplied_executable() {
    let (bytes, trees) = original_14();
    // The rows precede the tree palette.
    let start = trees - 104;
    let lights = crate::gameplay_values::render::PULSE_LIGHTS;
    for (i, row) in lights.rows.iter().enumerate() {
        let own = &bytes[start + i * 24..start + (i + 1) * 24];
        assert!(
            [row.counter, row.period, row.level as u32]
                == [word(own), word(&own[4..]), word(&own[8..])]
                && row.rising == (own[12] != 0)
                && [row.color, row.size] == [word(&own[16..]), word(&own[20..])],
            "row {i}"
        );
    }
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_trees_and_halos_equal_the_supplied_executable() {
    let (bytes, start) = original_14();
    let own = |at: usize| word(&bytes[start + at..]);
    let trees = crate::gameplay_values::render::TREES;
    for (i, color) in trees.colors.into_iter().enumerate() {
        assert!(color == own(i * 4), "colour {i}");
    }
    for (i, angle) in trees.angles.iter().enumerate() {
        assert!(angle.to_bits() == own(36 + i * 4), "angle {i}");
    }
    for (i, multiplier) in trees.multipliers.iter().enumerate() {
        assert!(multiplier.to_bits() == own(68 + i * 4), "multiplier {i}");
    }
    let halos = crate::gameplay_values::render::LIGHT_HALOS;
    assert!(halos.thresholds.as_slice() == &bytes[start - 136..start - 120]);
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_stars_equal_the_supplied_executable() {
    let (bytes, _) = original_14();
    let stars = crate::gameplay_values::render::STARS;
    for (i, value) in stars.records.as_flattened().iter().enumerate() {
        assert!(
            value.to_bits() == word(&bytes[0x14cda8 + i * 4..]),
            "entry {i}"
        );
    }
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_light_points_equal_the_supplied_executable() {
    let (bytes, _) = original_14();
    let number = |at: usize| word(&bytes[at..]);
    // The constant coordinates 004b5760 stores for its third and fourth lights.
    let flashing = crate::gameplay_values::render::FLASHING_LIGHTS;
    let routine = 0xb57ed;
    for (value, delta) in flashing
        .placed
        .as_flattened()
        .iter()
        .zip([0x04, 0x0c, 0x14, 0x32, 0x44, 0x4c])
    {
        assert!(value.to_bits() == number(routine + delta), "at {delta:#x}");
    }
    assert!(flashing.size.to_bits() == number(routine + 0x1be), "size");
    assert!(
        flashing.y_offset.to_bits() == number(routine + 0x1b9),
        "height"
    );
    // The arguments 004b5930 pushes for the landing lights: two single bytes,
    // sign extended, and two whole words.
    let landing = crate::gameplay_values::render::LANDING_LIGHTS;
    let byte = |at: usize| bytes[at] as i8 as u32;
    assert!(landing.color == byte(0xb5965), "colour");
    assert!(landing.size.to_bits() == number(0xb596c), "size");
    assert!(landing.y_offset.to_bits() == number(0xb5967), "height");
    assert!(landing.depth_offset.to_bits() == byte(0xb5962), "depth");
}

#[test]
fn byte_comparison_shape_wildcards_register_sib_and_displacement_operands() {
    for opcode in [0x38, 0x3a] {
        for register in 0_u32..8 {
            for base in 0_u32..8 {
                for address in [0x61827394_u32, 0xa3b4c5d6, 0x10293847] {
                    let mut bytes = vec![opcode, (0x80 | (register << 3) | base) as u8];
                    if base == 4 {
                        bytes.push((register * 37 + 19) as u8);
                    }
                    bytes.extend(address.to_le_bytes());
                    assert_eq!(byte_comparison_reference(&bytes), Some(address));
                    for end in 0..bytes.len() {
                        assert_eq!(byte_comparison_reference(&bytes[..end]), None);
                    }
                }
            }
        }
    }
    for register in 0..8 {
        let mut bytes = vec![0x38, (register << 3) | 5];
        bytes.extend(0x29486715_u32.to_le_bytes());
        assert_eq!(byte_comparison_reference(&bytes), Some(0x29486715));
    }
}

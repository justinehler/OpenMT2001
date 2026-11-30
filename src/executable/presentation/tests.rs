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
        let tree = start + 0x100;
        let pulse = tree - 104;
        for i in 0..4 {
            for (j, v) in [
                i as u32,
                (i + 3) as u32,
                0,
                i as u32 % 2,
                0x00030201 + i as u32,
                7 + i as u32,
            ]
            .into_iter()
            .enumerate()
            {
                put(&mut bytes, pulse + i * 24 + j * 4, v);
            }
        }
        for i in 0..16 {
            bytes[tree - 136 + i] = (i * 9 + 3) as u8;
        }
        for i in 0..9 {
            put(&mut bytes, tree + i * 4, 0xff010300 + i as u32);
        }
        for i in 0..8 {
            put(&mut bytes, tree + 36 + i * 4, (i as f32 * 0.23).to_bits());
            put(
                &mut bytes,
                tree + 68 + i * 4,
                (0.75 + i as f32 * 0.03).to_bits(),
            );
        }
        let material = start + 0x200;
        for i in 0..45 {
            bytes[material + i] = u8::from(i % 3 != 0);
        }
        let appearance = start + 0x300;
        for i in 0..44 {
            put(&mut bytes, appearance + i * 4, (i * 3 + 2) as u32);
        }
        let stars = start + 0x500;
        for i in 0..584 {
            let angle = i as f32 * 0.13;
            for (j, v) in [angle.cos() * 7., angle.sin() * 7., 0., i as f32 * 0.01]
                .into_iter()
                .enumerate()
            {
                put(&mut bytes, stars + i * 16 + j * 4, v.to_bits());
            }
        }
        for at in [
            tree,
            tree + 36,
            tree + 68,
            material,
            appearance,
            appearance + 44,
            appearance + 88,
            appearance + 132,
            stars,
            stars + 4,
            stars + 12,
            pulse + 8,
            pulse + 16,
            pulse + 64,
            pulse + 88,
            pulse + 92,
            tree - 136,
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
    assert_eq!(a.get(TREES).unwrap(), b.get(TREES).unwrap());
    assert_eq!(a.get(PULSE_LIGHTS).unwrap(), b.get(PULSE_LIGHTS).unwrap());
    assert_eq!(a.get(LIGHT_HALOS).unwrap(), b.get(LIGHT_HALOS).unwrap());
    assert_eq!(a.get(MATERIALS).unwrap(), b.get(MATERIALS).unwrap());
    assert_eq!(a.get(STARS).unwrap(), b.get(STARS).unwrap());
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
    for id in [
        TREES.id(),
        PULSE_LIGHTS.id(),
        LIGHT_HALOS.id(),
        MATERIALS.id(),
        STARS.id(),
        APPEARANCE_MATERIALS.id(),
    ] {
        assert_eq!(
            data.info(&id).unwrap().availability,
            Availability::Unavailable(Absence::Ambiguous)
        );
    }
    assert!(data.require_city("invented city").is_ok());
}
#[test]
fn nonfinite_tree_input_is_unavailable_and_does_not_select_a_guess() {
    let mut bytes = a_fixture();
    put(&mut bytes, 0x800 + 0x100 + 36, f32::NAN.to_bits());
    assert!(store(&bytes).get(TREES).is_err());
}
#[test]
fn invalid_pulse_initializer_disables_only_pulses() {
    let mut bytes = a_fixture();
    put(&mut bytes, 0x800 + 0x100 - 104 + 4, 0);
    let data = store(&bytes);
    assert!(data.get(TREES).is_ok());
    assert!(data.get(PULSE_LIGHTS).is_err());
    let image = PeImage::with_game_data(&bytes, &data).unwrap();
    let mut pulses = crate::pulse_lights::PulseLights::from_original(&image).unwrap();
    pulses.tick();
    assert_eq!(pulses.to_bytes(), [0; 96]);
    assert_eq!(
        crate::pulse_lights::PulseLights::from_bytes(&pulses.to_bytes()).unwrap(),
        pulses
    );
}
#[test]
fn references_must_agree_and_not_cross_sections() {
    let mut bytes = a_fixture();
    put(&mut bytes, 0x404, 0);
    assert!(store(&bytes).get(TREES).is_err());
    let mut bytes = a_fixture();
    put(&mut bytes, 0x400 + 8 * 4 + 2, 0x604000 + 0x3000 - 4);
    assert!(store(&bytes).get(STARS).is_err());
}
#[test]
fn light_tables_need_their_own_code_references_in_addition_to_adjacency() {
    let mut bytes = a_fixture();
    put(&mut bytes, 0x400 + 11 * 4 + 2, 0);
    let data = store(&bytes);
    assert!(data.get(TREES).is_ok());
    assert!(data.get(PULSE_LIGHTS).is_err());
    assert!(data.get(LIGHT_HALOS).is_ok());
    let mut bytes = a_fixture();
    put(&mut bytes, 0x400 + 16 * 4 + 2, 0);
    let data = store(&bytes);
    assert!(data.get(TREES).is_ok());
    assert!(data.get(PULSE_LIGHTS).is_ok());
    assert!(data.get(LIGHT_HALOS).is_err());
}
#[test]
fn retained_consumers_use_the_named_product() {
    let bytes = a_fixture();
    let data = store(&bytes);
    let image = PeImage::with_game_data(&bytes, &data).unwrap();
    let tables = crate::trees::Tables::from_v14(&image).unwrap();
    let slot = crate::trees::Slot {
        position: [0.; 3],
        scale: [1.; 3],
    };
    let variation = tables.variation(5, &slot).unwrap();
    assert_eq!(
        variation.scale[0].to_bits(),
        data.get(TREES).unwrap().multipliers[5].to_bits()
    );
    let lights = crate::pulse_lights::PulseLights::from_original(&image).unwrap();
    for (row, expected) in lights
        .rows()
        .iter()
        .zip(data.get(PULSE_LIGHTS).unwrap().rows)
    {
        assert_eq!(row.color(), expected.color);
        assert_eq!(row.size(), expected.size);
    }
    assert!(!crate::sky::stars(&image).unwrap().is_empty());
}
/// File offset of the first coordinate store in each build's 004b5760.
const FLASHING_ROUTINE_POINTS: [(&str, usize); 4] = [
    ("EXE", 0xb57ed),
    ("EXE_13", 0xb46ad),
    ("EXE_12", 0xb1edd),
    ("EXE_10", 0xb07ed),
];
fn verify_original(key: &str) {
    let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let source = Source::new(image.raw());
    let offsets = source
        .known
        .expect("oracle requires privately verified offset metadata");
    let data = image.game_data().unwrap();
    let at = |offset, len| &bytes[offset..offset + len];
    assert!(data.get(TREES).unwrap() == &decode_trees(at(offsets[0], 100)).unwrap());
    assert!(data.get(PULSE_LIGHTS).unwrap() == &decode_lights(at(offsets[0] - 104, 96)).unwrap());
    assert!(data.get(LIGHT_HALOS).unwrap().thresholds.as_slice() == at(offsets[0] - 136, 16));
    // Independent read of the flashing lights' constants where each identified
    // build stores them, against the shape search.
    let routine = FLASHING_ROUTINE_POINTS
        .iter()
        .find(|(exe, _)| *exe == key)
        .unwrap()
        .1;
    let number = |delta| float(at(routine + delta, 4));
    let flashing = data.get(FLASHING_LIGHTS).unwrap();
    let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(
        bits(flashing.placed.as_flattened()),
        bits(&[0x04, 0x0c, 0x14, 0x32, 0x44, 0x4c].map(number))
    );
    assert_eq!(
        bits(&[flashing.size, flashing.y_offset]),
        bits(&[0x1be, 0x1b9].map(number))
    );
    // The landing-light draw is found by instruction shape in every build.
    let landing = data.get(LANDING_LIGHTS).unwrap();
    assert!(landing.size > 0. && landing.color >> 24 != 0);
    assert!(data.get(STARS).unwrap() == &decode_stars(at(offsets[2], 584 * 16)).unwrap());
    assert!(
        data.get(APPEARANCE_MATERIALS).unwrap() == &decode_appearance(at(offsets[3], 176)).unwrap()
    );
    if offsets[1] != 0 {
        assert!(data.get(MATERIALS).unwrap() == &decode_materials(at(offsets[1], 45)).unwrap());
    }
    // Also exercise discovery without whole-file identity fast paths.
    let mut discover = source;
    discover.known = None;
    assert!(discover.trees().unwrap().0 == *data.get(TREES).unwrap());
    let trees = discover.trees();
    assert!(discover.lights(&trees).unwrap() == *data.get(PULSE_LIGHTS).unwrap());
    assert!(discover.halos(&trees).unwrap() == *data.get(LIGHT_HALOS).unwrap());
    assert!(
        discover.locate(1, 45, &[0], decode_materials).unwrap().0 == *data.get(MATERIALS).unwrap()
    );
    assert!(
        discover
            .locate(2, 584 * 16, &[0, 4, 12], decode_stars)
            .unwrap()
            .0
            == *data.get(STARS).unwrap()
    );
    assert!(
        discover
            .locate(3, 176, &[0, 44, 88, 132], decode_appearance)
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

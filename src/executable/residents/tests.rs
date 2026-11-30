use super::*;
use crate::{executable::notice::Report, gameplay_values::residents as values, pe::PeImage};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn fixture(base: u32) -> Vec<u8> {
    let mut b = vec![0; 0x3000];
    b[..2].copy_from_slice(b"MZ");
    put(&mut b, 0x3c, 0x80);
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x84..0x86].copy_from_slice(&0x14c_u16.to_le_bytes());
    b[0x86..0x88].copy_from_slice(&2_u16.to_le_bytes());
    b[0x94..0x96].copy_from_slice(&224_u16.to_le_bytes());
    b[0x98..0x9a].copy_from_slice(&0x10b_u16.to_le_bytes());
    put(&mut b, 0xb4, base);
    for (n, rva, offset, len, flags) in [
        (0, 0x9000, 0x400, 0xc00, 0x60000020),
        (1, 0x17000, 0x1000, 0x2000, 0xc0000040),
    ] {
        let at = 0x178 + n * 40;
        put(&mut b, at + 8, len);
        put(&mut b, at + 12, rva);
        put(&mut b, at + 16, len);
        put(&mut b, at + 20, offset);
        put(&mut b, at + 36, flags);
    }
    add_family(&mut b, base, 0x400, 0x1000);
    b
}
// Invented payloads and authored instruction grammars. No original bytes.
fn add_family(b: &mut [u8], base: u32, code: usize, data: usize) {
    let va = base + 0x17000 + (data - 0x1000) as u32;
    crate::executable::resident_testing::write_code(
        b,
        code,
        [va, va + 0x400, va + 0x600, va + 0x800],
        17,
    );
    for pair in 0..56 {
        let at = data + 0x400 + pair * 4;
        b[at..at + 2].copy_from_slice(&(pair as u16 + 400).to_le_bytes());
        b[at + 2..at + 4].copy_from_slice(&(pair as u16 + 403).to_le_bytes());
    }
    put(b, data + 0x600, 317);
    put(b, data + 0x800, 83.25_f32.to_bits());
}
#[test]
fn moved_layout_products_and_consumers_preserve_fields() {
    for base in [0x680000, 0x730000] {
        let mut b = fixture(base);
        if base == 0x730000 {
            b[0x400..].fill(0);
            add_family(&mut b, base, 0x440, 0x1400);
        }
        let image = PeImage::parse(&b).unwrap();
        let data = image.game_data().unwrap();
        assert_eq!(data.get(MOVEMENT_BOUNDARY).unwrap().distance, 317);
        assert_eq!(data.get(ANIMATION_RANGES).unwrap().by_age[0][0], [442, 445]);
        assert_eq!(
            data.get(ANIMATION_RANGES).unwrap().by_age[2],
            data.get(ANIMATION_RANGES).unwrap().by_age[4]
        );
        assert_eq!(data.get(HOUSING_AFFORDABILITY).unwrap().factor, 83.25);
        assert_eq!(
            crate::housing::Settings::from_parameters("", &image)
                .unwrap()
                .affordability_factor,
            83.25
        );
    }
}
#[test]
fn duplicate_families_are_ambiguous_and_animation_degrades() {
    let mut b = fixture(0x680000);
    // A second independent code/data section pair must not win by scan order.
    let first = b[0x400..0x1000].to_vec();
    b[0x1000..0x1c00].copy_from_slice(&first);
    // Mark its section executable for the deliberately competing grammar.
    put(&mut b, 0x178 + 40 + 36, 0x60000020);
    // Relocate every target to a distinct initialized extent.
    for i in 0x1000..0x1c00 - 4 {
        let x = word(&b[i..i + 4]);
        if (0x697000..0x697900).contains(&x) {
            put(&mut b, i, x + 0x1000);
        }
    }
    let image = PeImage::parse(&b).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        data.get(MOVEMENT_BOUNDARY).unwrap_err().reason,
        Absence::Ambiguous
    );
    assert_eq!(
        data.get(ANIMATION_RANGES).unwrap_err().reason,
        Absence::Ambiguous
    );
    assert_eq!(
        data.get(HOUSING_AFFORDABILITY).unwrap_err().reason,
        Absence::Ambiguous
    );
    assert!(
        crate::resident::ResidentAnimationSettings::from_image(&image)
            .unwrap()
            .ranges
            .is_empty()
    );
}
#[test]
fn resident_defaults_do_not_require_executable_tables() {
    let mut b = fixture(0x680000);
    b[0x400..].fill(0);
    let image = PeImage::parse(&b).unwrap();
    let defaults = crate::resident::ClassWeights::from_parameters("", &image).unwrap();
    let movement = crate::resident::MovementSettings::from_parameters("", &image).unwrap();
    assert_eq!(defaults.rows, values::CLASS_WEIGHTS.rows);
    assert_eq!(movement.speed_by_age, values::SPEED_DEFAULTS.by_age);
    assert_eq!(movement.variation, values::SPEED_DEFAULTS.variation);
    let mut builder = StoreBuilder::new(Report::default());
    extract(image.raw(), &mut builder).unwrap();
    assert!(builder.finish().unwrap().require_city("unrelated").is_ok());
}

#[test]
fn parameters_override_only_the_cells_they_name() {
    let image_bytes = fixture(0x680000);
    let image = PeImage::parse(&image_bytes).unwrap();
    let classes = crate::resident::ClassWeights::from_parameters(
        "ClassWeighting high quality 137\nClassWeighting high quality 139",
        &image,
    )
    .unwrap();
    let mut expected = values::CLASS_WEIGHTS.rows;
    expected[2][2] = 139.;
    assert_eq!(classes.rows, expected);
    let speeds =
        crate::resident::MovementSettings::from_parameters("PeopleSpeed adult 93", &image).unwrap();
    let mut expected = values::SPEED_DEFAULTS.by_age;
    expected[2] = 93.;
    assert_eq!(speeds.speed_by_age, expected);
}

#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_resident_defaults_equal_the_supplied_executable() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let own = |address| word(raw.at(UserVa(address), 4).unwrap());
    for (class, row) in values::CLASS_WEIGHTS.rows.iter().enumerate() {
        for (metric, offset) in [0, 8, 12, 4, 16].into_iter().enumerate() {
            assert!(
                row[metric].to_bits() == own(0x53a6d8 + class as u32 * 84 + offset),
                "class field {class}/{metric}"
            );
        }
    }
    let speeds = values::SPEED_DEFAULTS;
    for (index, value) in speeds
        .by_age
        .into_iter()
        .chain([speeds.variation])
        .enumerate()
    {
        assert!(
            value.to_bits() == own(0x53a5c0 + index as u32 * 4),
            "speed field {index}"
        );
    }
}

/// Oracle offsets are independently recorded metadata. Compare the supplied
/// file directly without embedding, hashing or printing any payload values.
#[test]
#[ignore = "requires the player's four executable fixtures"]
fn originals_match_each_copys_own_positions_and_structural_discovery() {
    for (fixture, [affordability, animation, boundary]) in [
        ("EXE_10", [0x12a5e0, 0x12a684, 0x12a8a4]),
        ("EXE_12", [0x12b478, 0x12b51c, 0x12b73c]),
        ("EXE_13", [0x1384a8, 0x13854c, 0x13876c]),
        ("EXE", [0x13a54c, 0x13a5f4, 0x13a814]),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        // Force discovery even for known copies, then verify the fast path too.
        for source in [
            Source {
                raw: &raw,
                known: None,
                reference: false,
            },
            Source::new(&raw),
        ] {
            let ranges = source.animation().unwrap();
            for (age, offset) in [168, 56, 0, 112, 0].into_iter().enumerate() {
                for action in 0..14 {
                    let at = animation + offset + action * 4;
                    for endpoint in 0..2 {
                        let at = at + endpoint * 2;
                        assert!(
                            ranges.by_age[age][action][endpoint]
                                == u16::from_le_bytes([bytes[at], bytes[at + 1]]),
                            "animation field {fixture}/{age}/{action}/{endpoint}"
                        );
                    }
                }
            }
            assert!(
                source.boundary().unwrap().distance as u32 == word(&bytes[boundary..boundary + 4]),
                "boundary {fixture}"
            );
            assert!(
                source.affordability().unwrap().factor.to_bits()
                    == word(&bytes[affordability..affordability + 4]),
                "affordability {fixture}"
            );
        }
        let commodity_at = match fixture {
            "EXE_10" => 0x12bf28,
            "EXE_12" => 0x12cdc0,
            "EXE_13" => 0x139df0,
            _ => 0x13be98,
        };
        for source in [
            Source {
                raw: &raw,
                known: None,
                reference: false,
            },
            Source::new(&raw),
        ] {
            let defaults = source.commodities().unwrap();
            for (i, row) in defaults.rows.iter().enumerate() {
                let at = commodity_at + i * 28;
                assert!(
                    row.ordinal == word(&bytes[at..at + 4]),
                    "commodity ordinal {fixture}/{i}"
                );
                assert!(
                    row.reserved == bytes[at + 12..at + 16],
                    "commodity reserved field {fixture}/{i}"
                );
                assert!(
                    row.active == bytes[at + 16..at + 20],
                    "commodity active field {fixture}/{i}"
                );
                assert!(
                    row.value.to_bits() == word(&bytes[at + 20..at + 24]),
                    "commodity value field {fixture}/{i}"
                );
                assert!(
                    row.markup.to_bits() == word(&bytes[at + 24..at + 28]),
                    "commodity markup field {fixture}/{i}"
                );
            }
        }
        let image = PeImage::parse(&bytes).unwrap();
        assert!(
            image.game_data().unwrap().get(MOVEMENT_BOUNDARY).is_ok(),
            "named boundary {fixture}"
        );
        assert!(
            image.game_data().unwrap().get(ANIMATION_RANGES).is_ok(),
            "named animation {fixture}"
        );
        assert!(
            image
                .game_data()
                .unwrap()
                .get(HOUSING_AFFORDABILITY)
                .is_ok(),
            "named housing {fixture}"
        );
    }
}

#[test]
fn commodity_defaults_keep_fields_and_reject_duplicate_tables() {
    let mut b = fixture(0x680000);
    for i in 0..32 {
        put(&mut b, 0x1a00 + i * 28, i as u32);
        put(&mut b, 0x1a00 + i * 28 + 12, 0xa5b60000 + i as u32);
        put(&mut b, 0x1a00 + i * 28 + 16, 0xa1b20001);
        put(&mut b, 0x1a00 + i * 28 + 20, (73. + i as f32).to_bits());
        put(&mut b, 0x1a00 + i * 28 + 24, (97. + i as f32).to_bits());
    }
    let image = PeImage::parse(&b).unwrap();
    let rows = &image
        .game_data()
        .unwrap()
        .get(COMMODITY_DEFAULTS)
        .unwrap()
        .rows;
    assert_eq!(rows[9].ordinal, 9);
    assert_eq!(rows[9].reserved, 0xa5b60009_u32.to_le_bytes());
    assert_eq!(rows[9].active, 0xa1b20001_u32.to_le_bytes());
    assert_eq!((rows[9].value, rows[9].markup), (82., 106.));
    let table = b[0x1a00..0x1a00 + 32 * 28].to_vec();
    b[0x2200..0x2200 + 32 * 28].copy_from_slice(&table);
    let image = PeImage::parse(&b).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(COMMODITY_DEFAULTS)
            .unwrap_err()
            .reason,
        Absence::Ambiguous
    );
}

#[test]
fn every_instruction_operand_is_wildcarded() {
    use crate::executable::resident_testing::memory_instruction;
    use instructions::*;
    for (mask, opcode, extension) in [
        (LEA, &[0x8d][..], None),
        (WORD_LOAD, &[0x66, 0x8b][..], None),
        (FLOAT_LOAD, &[0xd9][..], Some(0)),
        (INTEGER_LOAD, &[0xdb][..], Some(0)),
        (FLOAT_MULTIPLY, &[0xd8][..], Some(1)),
        (REGISTER_LOAD, &[0x8b][..], None),
    ] {
        for variant in 0..96 {
            for address in [0x715c_b263, 0x39e2_47a6] {
                let mut bytes = [0; 24];
                let (len, register) =
                    memory_instruction(&mut bytes, 0, opcode, extension, address, variant);
                let decoded = memory(&bytes[..len], mask).unwrap();
                assert_eq!(
                    (decoded.address, decoded.len, decoded.register),
                    (address, len, register)
                );
                // Every ModRM operand bit is ignored by the mask itself;
                // only opcode-extension bits may constrain the instruction.
                let at = mask.len() - 1;
                for value in 0..=255 {
                    let mut changed = bytes;
                    changed[at] = value;
                    assert_eq!(matches(&changed, mask), value & mask[at].1 == mask[at].0);
                }
            }
        }
    }
    for register in 0..8 {
        let bytes = [0xf7, (3 << 6) | (3 << 3) | register];
        assert_eq!(negate(&bytes), Some(register));
    }
    for address in [0x72b3_1684_u32, 0x3c6a_2de7] {
        let mut bytes = vec![0xa1];
        bytes.extend_from_slice(&address.to_le_bytes());
        let load = register_load(&bytes).unwrap();
        assert_eq!((load.address, load.register), (address, 0));
    }
}

#[test]
fn operand_variation_does_not_change_named_products() {
    for variant in 0..24 {
        let mut bytes = fixture(0x680000);
        bytes[0x400..0x1000].fill(0);
        crate::executable::resident_testing::write_code(
            &mut bytes,
            0x400,
            [0x697000, 0x697400, 0x697600, 0x697800],
            variant,
        );
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        assert_eq!(data.get(MOVEMENT_BOUNDARY).unwrap().distance, 317);
        assert_eq!(data.get(ANIMATION_RANGES).unwrap().by_age[0][0], [442, 445]);
        assert_eq!(data.get(HOUSING_AFFORDABILITY).unwrap().factor, 83.25);
    }
}

#[test]
fn city_fixture_code_uses_relocated_authored_data() {
    let mut bytes = fixture(0x520000);
    bytes.resize(0x11000, 0);
    bytes[0x400..0x1000].fill(0);
    put(&mut bytes, 0x178 + 40 + 8, 0x10000);
    put(&mut bytes, 0x178 + 40 + 16, 0x10000);
    let raw = RawPe::parse(&bytes).unwrap();
    let commodity = raw
        .file_offset(super::super::schema::UserVa(0x53be98), 32 * 28)
        .unwrap()
        .0;
    // Main's economy/label fixture already supplies this shared catalogue.
    for row in 0..32 {
        put(&mut bytes, commodity + row * 28, row as u32);
    }
    crate::executable::resident_testing::add_inputs(&mut bytes);
    let raw = RawPe::parse(&bytes).unwrap();
    let source = Source::new(&raw);
    let authored = raw.base().0 + raw.sections().last().unwrap().rva;
    assert_eq!(source.class_base().unwrap(), authored + 0x80);
    assert!(source.animation().is_ok());
    assert!(source.boundary().is_ok());
    assert!(source.affordability().is_ok());
    assert!(source.commodities().is_ok());
}

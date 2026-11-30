use super::*;
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn va(offset: usize) -> u32 {
    0x710000 + offset as u32 - 0x200
}
fn absolute_instruction(bytes: &mut Vec<u8>, opcode: u8, operation: u8, at: usize) {
    bytes.extend([opcode, operation * 8 + 5]);
    bytes.extend(va(at).to_le_bytes());
}
fn call(bytes: &mut Vec<u8>, offset: usize, target: u32) {
    bytes.push(0xe8);
    bytes.extend(
        target
            .wrapping_sub(va(offset + bytes.len()) + 4)
            .to_le_bytes(),
    );
}
fn frame(bytes: &mut Vec<u8>, opcode: u8, extension: u8, sib: u8, displacement: u8) {
    bytes.push(opcode);
    bytes.push((1 << 6) | (extension << 3) | 4); // memory/SIB/disp8 form
    bytes.push(sib);
    bytes.push(displacement);
}
fn move_immediate(bytes: &mut Vec<u8>, register: u8, value: u32) {
    bytes.push(0xb8 | register);
    bytes.extend(value.to_le_bytes());
}
fn push_register(bytes: &mut Vec<u8>, register: u8) {
    bytes.push(0x50 | register);
}
fn fixture() -> Vec<u8> {
    fixture_with(0x35)
}
fn fixture_with(seed: u8) -> Vec<u8> {
    let mut bytes = vec![0; 0x7000];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x700000);
    put(&mut bytes, 0x180, 0x1e00);
    put(&mut bytes, 0x184, 0x10000);
    put(&mut bytes, 0x188, 0x1e00);
    put(&mut bytes, 0x18c, 0x200);
    put(&mut bytes, 0x19c, 0x60000020);
    put(&mut bytes, 0x1a8, 0x5000);
    put(&mut bytes, 0x1ac, 0x11e00);
    put(&mut bytes, 0x1b0, 0x5000);
    put(&mut bytes, 0x1b4, 0x2000);
    put(&mut bytes, 0x1c4, 0x40000040);
    for (offset, value) in [
        (0x2200, 0.375f32),
        (0x2210, 2.75),
        (0x2220, 17.25),
        (0x2230, 0.625),
        (0x2250, 4.25),
        (0x2260, 0.875),
        (0x2270, 47.),
    ] {
        put(&mut bytes, offset, value.to_bits());
    }
    bytes[0x2240..0x2248].copy_from_slice(&0.1875f64.to_le_bytes());
    // Authored operands intentionally differ from the supplied executables.
    let sib = seed ^ 0x5a;
    let displacement = seed | 1;
    let register = seed & 7;
    let mut factor = Vec::new();
    frame(&mut factor, 0xd9, 0, sib, seed.wrapping_add(0x13));
    absolute_instruction(&mut factor, 0xd8, 1, 0x2200);
    absolute_instruction(&mut factor, 0xd8, 0, 0x2210);
    factor.push(0xc3);
    bytes[0x300..0x300 + factor.len()].copy_from_slice(&factor);
    let mut valuation = Vec::new();
    call(&mut valuation, 0x407, va(0x300));
    absolute_instruction(&mut valuation, 0xd8, 1, 0x2220);
    absolute_instruction(&mut valuation, 0xd8, 1, 0x2230);
    absolute_instruction(&mut valuation, 0xdc, 0, 0x2240);
    call(&mut valuation, 0x407, va(0x1800));
    frame(&mut valuation, 0x89, register, sib, displacement);
    frame(&mut valuation, 0xdb, 0, sib, displacement);
    absolute_instruction(&mut valuation, 0xd8, 1, 0x2250);
    bytes[0x407..0x407 + valuation.len()].copy_from_slice(&valuation);
    for start in [0x610, 0x680, 0x6f0] {
        let mut geometry = Vec::new();
        absolute_instruction(&mut geometry, 0xd8, 0, 0x2260);
        geometry.extend([0xde, 0xd9]); // FCOMPP, no encoded operands
        geometry.extend([0xdf, 0xe0]); // FNSTSW AX, implicit destination
        geometry.extend([0x90; 8]);
        absolute_instruction(&mut geometry, 0xd8, 3, 0x2270);
        geometry.extend([0xdf, 0xe0]);
        geometry.push(0xf6);
        geometry.push(0xc0 | register);
        geometry.push(seed.wrapping_mul(3) | 1);
        bytes[start..start + geometry.len()].copy_from_slice(&geometry);
    }
    for (at, text) in [
        (0x2300, b"InventedHour".as_slice()),
        (0x2340, b"InventedDay"),
        (0x2380, b"InventedEra"),
    ] {
        bytes[at..at + text.len()].copy_from_slice(text);
    }
    let manager = 0x7a0000u32 + u32::from(seed) * 0x200;
    let target = va(0x1810 + usize::from(seed));
    let mut hour = vec![0xa1];
    hour.extend((0x7b0000u32 + u32::from(seed) * 0x100).to_le_bytes());
    move_immediate(&mut hour, register, manager);
    push_register(&mut hour, register);
    hour.push(0x68);
    hour.extend(va(0x2300).to_le_bytes());
    call(&mut hour, 0x900, target);
    bytes[0x900..0x900 + hour.len()].copy_from_slice(&hour);
    let mut day = vec![0x6a];
    day.push(seed.wrapping_add(0x17));
    day.push(0x68);
    day.extend(va(0x2340).to_le_bytes());
    move_immediate(&mut day, register, manager);
    call(&mut day, 0x950, target);
    bytes[0x950..0x950 + day.len()].copy_from_slice(&day);
    let mut era = vec![0x8b];
    era.push((register << 3) | 5); // absolute-memory ModRM form
    era.extend((0x7b0010u32 + u32::from(seed) * 0x100).to_le_bytes());
    push_register(&mut era, register);
    era.push(0x68);
    era.extend(va(0x2380).to_le_bytes());
    move_immediate(&mut era, register, manager);
    call(&mut era, 0x990, target);
    bytes[0x990..0x990 + era.len()].copy_from_slice(&era);
    super::super::world::testing::write_catalogs(&mut bytes, 0x3007, 0x440b);
    for i in 0..12 {
        for j in 0..4 {
            put(
                &mut bytes,
                0x440b + i * 60 + 0x2c + j * 4,
                (i * 4 + j) as u32,
            );
        }
    }
    bytes
}
#[test]
fn instruction_masks_ignore_every_encoded_operand_bit() {
    for pattern in [
        CALL,
        FRAME_STORE,
        FRAME_INTEGER,
        FRAME_FLOAT,
        COMPARE_POP,
        STATUS,
        TEST_REGISTER,
        LOAD_ACCUMULATOR,
        LOAD_REGISTER,
        MOVE_IMMEDIATE,
        PUSH_REGISTER,
        PUSH_BYTE,
        PUSH_WORD,
        RETURN,
    ] {
        let input: Vec<_> = pattern
            .iter()
            .map(|(value, mask)| value | (!mask & 0x6d))
            .collect();
        assert!(shape(&input, 0, pattern));
        for (index, (_, mask)) in pattern.iter().enumerate() {
            for bit in 0..8 {
                if mask & (1 << bit) == 0 {
                    let mut changed = input.clone();
                    changed[index] ^= 1 << bit;
                    assert!(shape(&changed, 0, pattern));
                }
            }
        }
    }
    for address in [0x794b6d13u32, 0xa67352c9] {
        let mut bytes = vec![0xd8, 0x0d];
        bytes.extend(address.to_le_bytes());
        assert_eq!(absolute(&bytes, 0, 0xd8, 1), Some(address));
    }
}
#[test]
fn authored_operand_variations_preserve_discovered_products() {
    let baseline = fixture();
    let reference = PeImage::parse(&baseline).unwrap();
    for seed in [0x79, 0xa6] {
        let bytes = fixture_with(seed);
        let raw = RawPe::parse(&bytes).unwrap();
        assert_eq!(offer_valuation(&raw), offer_valuation(reference.raw()));
        assert_eq!(
            neighbor_parameters(&raw),
            neighbor_parameters(reference.raw())
        );
        assert_eq!(script_callbacks(&raw), script_callbacks(reference.raw()));
    }
}
#[test]
fn moved_named_products_preserve_source_values_and_roles() {
    let bytes = fixture();
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    let parameters = data.get(OFFER_VALUATION).unwrap();
    assert_eq!(parameters.prestige_scale.to_bits(), 0.375f32.to_bits());
    assert_eq!(parameters.rounding_offset.to_bits(), 0.1875f64.to_bits());
    assert_eq!(
        data.get(NEIGHBOR_PARAMETERS).unwrap().padding.to_bits(),
        0.875f32.to_bits()
    );
    assert_eq!(
        data.get(SCRIPT_CALLBACKS)
            .unwrap()
            .name(HourlyCallback::Era),
        "InventedEra"
    );
    assert_eq!(
        crate::ai_strategy_queries::group(&image, 7).unwrap(),
        [28, 29, 30, 31]
    );
    assert!(crate::ai_strategy_queries::group(&image, 12).is_err());
    assert!(crate::ai_strategy_queries::utility_or_transport(&image, 10).unwrap());
    assert!(crate::ai_strategy_queries::utility_or_transport(&image, u32::MAX - 1).is_err());
    assert!(crate::ai_strategy_queries::utility_or_transport(&image, 52).is_err());
    let mut category = [0; 380];
    put(&mut category, 0x84, 6.25f32.to_bits());
    let mut expected = crate::x87::Sum::from_f32(6.25).unwrap();
    expected.mul_f32(0.375).unwrap();
    expected.add_f32(2.75).unwrap();
    expected.mul_f32(17.25).unwrap();
    expected.mul_f32(0.625).unwrap();
    expected.add(crate::x87::Sum::from_f64(0.1875).unwrap());
    let mut expected = crate::x87::Sum::from_i32(expected.ftol_low_word());
    expected.mul_f32(4.25).unwrap();
    assert_eq!(
        crate::ai_messages::offers::execution::category_value(&category, &image)
            .unwrap()
            .to_f32()
            .to_bits(),
        expected.to_f32().to_bits()
    );
}
#[test]
fn duplicate_valuation_is_ambiguous_even_with_identical_values() {
    let mut bytes = fixture();
    bytes.copy_within(0x407..0x407 + 42, 0x1407);
    // Relocate both calls along with the function.
    for at in [0x1408, 0x141f] {
        let displacement = word(&bytes, at).unwrap().wrapping_sub(0x1000);
        put(&mut bytes, at, displacement);
    }
    assert_eq!(
        offer_valuation(&RawPe::parse(&bytes).unwrap()),
        Err(Absence::Ambiguous)
    );
}
#[test]
fn malformed_value_and_missing_callback_do_not_invent_defaults() {
    let mut bytes = fixture();
    put(&mut bytes, 0x2200, f32::NAN.to_bits());
    bytes[0x950] = 0x90;
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        data.get(OFFER_VALUATION).unwrap_err().reason,
        Absence::Malformed
    );
    assert_eq!(
        data.get(SCRIPT_CALLBACKS).unwrap_err().reason,
        Absence::Missing
    );
    assert!(data.require_city("synthetic").is_ok());
}
#[test]
fn duplicate_callbacks_and_neighbor_operands_are_not_first_match() {
    let mut nearby = fixture();
    nearby.copy_within(0x950..0x961, 0x9d0);
    let displacement = word(&nearby, 0x9dd).unwrap().wrapping_sub(0x80);
    put(&mut nearby, 0x9dd, displacement);
    assert_eq!(
        script_callbacks(&RawPe::parse(&nearby).unwrap()),
        Err(Absence::Ambiguous)
    );
    let mut bytes = fixture();
    bytes.copy_within(0x900..0xa00, 0x1500);
    assert_eq!(
        script_callbacks(&RawPe::parse(&bytes).unwrap()),
        Err(Absence::Ambiguous)
    );
    for (source, destination) in [(0x610, 0x1000), (0x680, 0x1080), (0x6f0, 0x1100)] {
        bytes.copy_within(source..source + 29, destination);
        put(&mut bytes, destination + 2, va(0x2400));
        put(&mut bytes, destination + 20, va(0x2410));
    }
    assert_eq!(
        neighbor_parameters(&RawPe::parse(&bytes).unwrap()),
        Err(Absence::Ambiguous)
    );
}
#[test]
fn unavailable_catalog_keeps_optional_caches_inert() {
    let mut bytes = fixture();
    put(&mut bytes, 0x440b + 0x2c, 52);
    let image = PeImage::parse(&bytes).unwrap();
    assert!(
        image
            .game_data()
            .unwrap()
            .get(crate::game_data::world::GROUP_MEMBERSHIP)
            .is_err()
    );
    let mut cache = crate::ai_neighbors::Cache::default();
    let before = cache.rows;
    cache
        .refresh_owned(
            &[],
            &[[0; 380]; 52],
            &crate::economy::ResidentAccounts {
                active_count: 0,
                nodes: vec![],
                accounts: vec![],
            },
            &image,
        )
        .unwrap();
    assert_eq!(cache.rows, before);
}
#[test]
fn retained_named_products_do_not_reopen_source() {
    let bytes = fixture();
    let source = PeImage::parse(&bytes).unwrap();
    let store =
        super::super::game_data::extract(&source, super::super::notice::Report::default()).unwrap();
    let mut replacement = bytes.clone();
    replacement[0x200..].fill(0);
    // Keep valid section bounds in the header, but remove every source product.
    let image = PeImage::with_game_data(&replacement, &store).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(SCRIPT_CALLBACKS)
            .unwrap()
            .name(HourlyCallback::Hour),
        "InventedHour"
    );
    assert_eq!(
        crate::ai_strategy_queries::group(&image, 7).unwrap(),
        [28, 29, 30, 31]
    );
}
fn valuation_bits(value: &OfferValuation) -> [u64; 6] {
    [
        u64::from(value.prestige_scale.to_bits()),
        u64::from(value.prestige_offset.to_bits()),
        u64::from(value.property_scale.to_bits()),
        u64::from(value.value_scale.to_bits()),
        value.rounding_offset.to_bits(),
        u64::from(value.integer_scale.to_bits()),
    ]
}
#[test]
#[ignore = "requires player's executable copies; compares own-file offsets without printing payload"]
fn original_ai_items_match_own_copy_oracles() {
    use crate::game_data::world::*;
    for (fixture, scalars, maximum, categories, districts, callbacks) in [
        ("EXE", 0x125000, 0x125d70, 0x1385a0, 0x139780, 0x1414e4),
        ("EXE_13", 0x123000, 0x123d60, 0x136598, 0x137778, 0x13f43c),
        ("EXE_12", 0x11b000, 0x11bd58, 0x129568, 0x12a748, 0x13240c),
        ("EXE_10", 0x11a000, 0x11ad54, 0x128548, 0x129728, 0x131574),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        assert_eq!(
            valuation_bits(data.get(OFFER_VALUATION).unwrap()),
            valuation_bits(&offer_valuation(image.raw()).unwrap()),
            "{fixture} forced structural valuation"
        );
        assert_eq!(
            *data.get(NEIGHBOR_PARAMETERS).unwrap(),
            neighbor_parameters(image.raw()).unwrap(),
            "{fixture} forced structural neighbors"
        );
        assert_eq!(
            *data.get(SCRIPT_CALLBACKS).unwrap(),
            script_callbacks(image.raw()).unwrap(),
            "{fixture} forced structural callbacks"
        );
        let float = |offset| f32::from_bits(word(&bytes, scalars + offset).unwrap());
        let expected = OfferValuation {
            prestige_scale: float(0x2c),
            prestige_offset: float(0x34),
            property_scale: float(0xb20),
            value_scale: float(0xb1c),
            rounding_offset: f64::from_le_bytes(
                bytes[scalars + 0xe8..scalars + 0xf0].try_into().unwrap(),
            ),
            integer_scale: float(0x248),
        };
        assert_eq!(
            valuation_bits(data.get(OFFER_VALUATION).unwrap()),
            valuation_bits(&expected),
            "{fixture}"
        );
        assert_eq!(
            data.get(NEIGHBOR_PARAMETERS).unwrap().padding.to_bits(),
            float(0x1c0).to_bits(),
            "{fixture}"
        );
        assert_eq!(
            data.get(NEIGHBOR_PARAMETERS)
                .unwrap()
                .maximum_category
                .to_bits(),
            word(&bytes, maximum).unwrap(),
            "{fixture}"
        );
        assert_eq!(
            data.get(CATEGORY_CATALOG).unwrap().sentinel_is_utility,
            Some(matches!(bytes[categories - 84], 10 | 11))
        );
        for i in 0..52 {
            assert_eq!(
                data.get(CATEGORY_CATALOG).unwrap().rows[i].district,
                bytes[categories + i * 88 + 4]
            );
        }
        for i in 0..12 {
            for j in 0..4 {
                assert_eq!(
                    data.get(GROUP_MEMBERSHIP).unwrap().categories[i][j],
                    word(&bytes, districts + i * 60 + 0x2c + j * 4).unwrap() as i32
                );
            }
        }
        for (role, at) in [
            (HourlyCallback::Hour, callbacks + 24),
            (HourlyCallback::Day, callbacks + 12),
            (HourlyCallback::Era, callbacks),
        ] {
            assert_eq!(
                data.get(SCRIPT_CALLBACKS).unwrap().name(role).as_bytes(),
                bytes[at..].split(|b| *b == 0).next().unwrap()
            );
        }
    }
}

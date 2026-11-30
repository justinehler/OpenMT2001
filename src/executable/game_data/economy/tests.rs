use super::*;

mod code {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/economy_code.rs"
    ));
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn fixture(shift: u32) -> Vec<u8> {
    let mut bytes = vec![0; 0x1d200];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    for (at, value) in [
        (0x180, 0x1d000),
        (0x184, 0x125000 + shift),
        (0x188, 0x1d000),
        (0x18c, 0x200),
    ] {
        put(&mut bytes, at, value);
    }
    for (index, address) in [
        0x52502c, 0x525034, 0x525098, 0x5250a0, 0x525b10, 0x5251e8, 0x525084, 0x525214, 0x52524c,
        0x52508c, 0x525b60, 0x525210, 0x52aef0, 0x525020, 0x525088, 0x525080, 0x52507c, 0x525048,
        0x525c50, 0x5250e0, 0x525af4, 0x525040, 0x525058,
    ]
    .into_iter()
    .enumerate()
    {
        put(
            &mut bytes,
            0x200 + (address - 0x525000) as usize,
            (index as f32 + 17.125).to_bits(),
        );
    }
    for (index, address) in [0x525b00, 0x525b08, 0x525c40, 0x525c38, 0x5267e0, 0x5250e8]
        .into_iter()
        .enumerate()
    {
        let at = 0x200 + (address - 0x525000) as usize;
        bytes[at..at + 8].copy_from_slice(&(index as f64 + 23.0625).to_le_bytes());
    }
    for (index, name) in [b"CEDAR".as_slice(), b"BIRCH", b"WILLOW"]
        .into_iter()
        .enumerate()
    {
        let at = 0x200 + 0x115d0 + index * 46;
        bytes[at..at + name.len()].copy_from_slice(name);
        for column in 0..3 {
            bytes[at + 32 + column * 2..at + 34 + column * 2]
                .copy_from_slice(&(71 + index as u16 * 5 + column as u16).to_le_bytes());
        }
    }
    for row in 0..45 {
        let at = 0x200 + 0x15960 + row * 116;
        bytes[at..at + 116].fill(row as u8 + 7);
    }
    put(&mut bytes, 0x200 + 0x1cc7c, 311);
    bytes[0x200 + 0x19db8..0x200 + 0x19db8 + 6].copy_from_slice(b"MAPLE\0");
    bytes[0x200 + 0x1aa18..0x200 + 0x1aa18 + 264].fill(0x39);
    bytes[0x200 + 0x1b570..0x200 + 0x1b570 + 264].fill(0x63);
    crate::executable::world::testing::write_catalogs(&mut bytes, 0x200 + 0x135a0, 0x200 + 0x14780);
    // Authored groups contain two members; all unused slots stay explicit.
    for group in 0..12 {
        for slot in 0..4 {
            put(
                &mut bytes,
                0x200 + 0x14780 + group * 60 + 0x2c + slot * 4,
                u32::MAX,
            );
        }
        put(
            &mut bytes,
            0x200 + 0x14780 + group * 60 + 0x2c,
            group as u32,
        );
        put(
            &mut bytes,
            0x200 + 0x14780 + group * 60 + 0x30,
            group as u32 + 12,
        );
    }
    code::append(&mut bytes, true, true);
    let raw = 0x1d200;
    // Move only data, leaving code at an unrelated native location.
    let end = bytes.len();
    for at in raw..end.saturating_sub(3) {
        let value = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        if (0x525000..0x544000).contains(&value) {
            put(&mut bytes, at, value + shift);
        }
    }
    bytes
}
#[test]
fn moved_layout_preserves_named_scalars_tables_and_rows() {
    for shift in [0x38000, 0x1c0000] {
        let bytes = fixture(shift);
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let p = data.get(CONSTRUCTION_PARAMETERS).unwrap();
        assert_eq!(p.volume_scale.to_bits(), 24.0625f64.to_bits());
        assert_eq!(p.category_scale.to_bits(), 17.125f32.to_bits());
        assert_eq!(
            p.quality.map(f32::to_bits),
            [
                18.125f32.to_bits(),
                21.125f32.to_bits(),
                22.125f32.to_bits()
            ]
        );
        assert_eq!(p.rent_unit.to_bits(), 25.0625f64.to_bits());
        assert_eq!(
            data.get(BUSINESS_INITIALIZATION)
                .unwrap()
                .price_bias
                .to_bits(),
            26.0625f64.to_bits()
        );
        assert_eq!(
            data.get(BUSINESS_CONVERSION)
                .unwrap()
                .percentage_scale
                .to_bits(),
            27.0625f64.to_bits()
        );
        assert_eq!(data.get(CONSTRUCTION_ALLOWANCE).unwrap().amount, 311);
        assert_eq!(
            data.get(DEMOLITION_PARAMETERS)
                .unwrap()
                .point_size
                .to_bits(),
            28.125f32.to_bits()
        );
        let defaults = data.get(BUILDING_DEFAULTS).unwrap();
        assert_eq!(defaults.names[1], b"BIRCH");
        assert_eq!(defaults.rows[2], [81, 82, 83]);
        assert_eq!(
            data.get(PLACEMENT_PARAMETERS)
                .unwrap()
                .origin_shift
                .to_bits(),
            19.125f32.to_bits()
        );
        let mut expected = [51; 116];
        expected[4..12].fill(0);
        assert_eq!(data.get(BUSINESS_DEFINITIONS).unwrap().rows[44], expected);
    }
}
#[test]
fn conflicting_sources_are_ambiguous_even_when_values_equal() {
    let mut bytes = fixture(0x38000);
    // A second complete default table has equal content but a different identity.
    let original = bytes[0x117d0..0x117d0 + 138].to_vec();
    bytes[0x800..0x800 + 138].copy_from_slice(&original);
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(BUILDING_DEFAULTS)
            .unwrap_err()
            .reason,
        Absence::Ambiguous
    );
}
#[test]
fn absent_optional_dust_keeps_an_empty_effect_pool_usable() {
    let report = crate::executable::notice::Report::default();
    let _scope = report.enter();
    let mut bytes = fixture(0x38000);
    let code = 0x1d200;
    bytes[code..].fill(0x90);
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        data.get(CONSTRUCTION_PARAMETERS).unwrap_err().reason,
        Absence::Missing
    );
    assert!(data.require_city("unrelated city").is_ok());
    let mut pool = crate::demolition_effect::Manager::new(91);
    for _ in 0..32 {
        let slot = pool.create_with_data([0, 0, 0, 0, 0, 7], &image).unwrap();
        assert_eq!(slot, u32::MAX);
        pool.release(slot).unwrap();
    }
    assert_eq!(pool.count, 0);
    assert!(!pool.allocated());
    pool.advance(&image).unwrap();
    assert!(pool.points(&image).unwrap().is_empty());
    pool.advance(&image).unwrap();
    assert_eq!(
        report
            .notices()
            .iter()
            .filter(|n| n.feature == "demolition dust")
            .count(),
        1
    );
}
#[test]
fn source_float_bits_survive_without_numeric_defaults() {
    let mut bytes = fixture(0x38000);
    put(&mut bytes, 0x22c, f32::NAN.to_bits());
    let image = PeImage::parse(&bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(CONSTRUCTION_PARAMETERS)
            .unwrap()
            .category_scale
            .to_bits(),
        f32::NAN.to_bits()
    );
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(DEMOLITION_PARAMETERS)
            .unwrap_err()
            .reason,
        Absence::Malformed
    );
    let mut pool = crate::demolition_effect::Manager::new(91);
    assert_eq!(pool.create_with_data([0; 6], &image).unwrap(), u32::MAX);
    pool.advance(&image).unwrap();
    assert!(pool.points(&image).unwrap().is_empty());
}

fn oracle<'a>(bytes: &'a [u8], raw: &RawPe<'_>, older: bool, address: u32, len: usize) -> &'a [u8] {
    if !older {
        let at = raw.file_offset(UserVa(address), len).unwrap().0;
        return &bytes[at..at + len];
    }
    if address == 0x5365d0 {
        return &bytes[0x1345c8..0x1345c8 + len];
    }
    for family in known::V13.families {
        let start = family.schema.span.start.0;
        if address >= start
            && address as u64 + len as u64 <= start as u64 + u64::from(family.schema.span.len)
        {
            let at = family.source.offset.0 + (address - start) as usize;
            return &bytes[at..at + len];
        }
    }
    panic!("missing independent metadata for {address:x}/{len}");
}
#[test]
#[ignore = "requires supplied 1.4 and genuine 1.3 executables; compares their own source cells"]
fn original_economy_products_equal_each_executables_own_data() {
    for (fixture, older) in [("EXE", false), ("EXE_13", true)] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let f = |address| {
            f32::from_le_bytes(oracle(&bytes, &raw, older, address, 4).try_into().unwrap())
                .to_bits()
        };
        let d = |address| {
            f64::from_le_bytes(oracle(&bytes, &raw, older, address, 8).try_into().unwrap())
                .to_bits()
        };
        let p = data.get(CONSTRUCTION_PARAMETERS).unwrap();
        assert!(p.volume_scale.to_bits() == d(0x525b08));
        assert!(p.volume_bias.to_bits() == d(0x525b00));
        assert!(p.category_scale.to_bits() == f(0x52502c));
        assert!(p.category_bias.to_bits() == f(0x525034));
        for (value, address) in p.quality.iter().zip([0x525034, 0x525b10, 0x5251e8]) {
            assert!(value.to_bits() == f(address));
        }
        assert!(p.rent_unit.to_bits() == d(0x525c40));
        let p = data.get(PLACEMENT_PARAMETERS).unwrap();
        for (value, address) in [
            (p.origin_shift, 0x525098),
            (p.grid_scale, 0x5250a0),
            (p.midpoint_scale, 0x52502c),
        ] {
            assert!(value.to_bits() == f(address));
        }
        let p = data.get(BUSINESS_INITIALIZATION).unwrap();
        for (value, address) in [
            (p.rent_multiplier, 0x525214),
            (p.special_rent_multiplier, 0x525084),
            (p.price_scale, 0x5250a0),
            (p.price_inverse_scale, 0x52524c),
        ] {
            assert!(value.to_bits() == f(address));
        }
        assert!(p.price_bias.to_bits() == d(0x525c38));
        assert!(
            data.get(BUSINESS_CONVERSION)
                .unwrap()
                .percentage_scale
                .to_bits()
                == d(0x5267e0)
        );
        let p = data.get(CONSTRUCTION_ALLOWANCE).unwrap();
        assert!(p.discount.to_bits() == f(0x53be78));
        assert!(p.amount.to_le_bytes() == oracle(&bytes, &raw, older, 0x541c7c, 4));
        let p = data.get(DEMOLITION_PARAMETERS).unwrap();
        for (value, address) in [
            (p.random_scale, 0x52aef0),
            (p.velocity_center, 0x52502c),
            (p.drift, 0x52508c),
            (p.rise, 0x525b60),
            (p.point_size, 0x525210),
        ] {
            assert!(value.to_bits() == f(address));
        }
        let expected = oracle(&bytes, &raw, older, 0x5365d0, 138);
        let p = data.get(BUILDING_DEFAULTS).unwrap();
        for (index, row) in expected.as_chunks::<46>().0.iter().enumerate() {
            let end = row[..32].iter().position(|b| *b == 0).unwrap();
            assert!(p.names[index] == row[..end]);
            for column in 0..3 {
                assert!(
                    p.rows[index][column].to_le_bytes() == row[32 + column * 2..34 + column * 2]
                );
            }
        }
        let p = data.get(BUSINESS_DEFINITIONS).unwrap();
        for (actual, expected) in p.rows.iter().zip(
            oracle(&bytes, &raw, older, 0x53a960, 5220)
                .as_chunks::<116>()
                .0,
        ) {
            let mut mechanics = *expected;
            mechanics[4..12].fill(0);
            assert!(actual == &mechanics);
        }
    }
}

#[test]
#[ignore = "requires supplied 1.4 and genuine 1.3 executables; disables whole-file fast paths"]
fn structural_economy_discovery_matches_known_products() {
    for fixture in ["EXE", "EXE_13"] {
        let original = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let reference = PeImage::parse(&original).unwrap();
        let mut unknown = original.clone();
        unknown.push(0x27); // An irrelevant overlay changes the file identity.
        let image = PeImage::parse(&unknown).unwrap();
        let expected = reference.game_data().unwrap();
        let actual = image.game_data().unwrap();
        macro_rules! equal {
            ($key:ident) => {
                assert!(
                    actual.get($key).unwrap() == expected.get($key).unwrap(),
                    "{} {fixture}",
                    $key.id()
                );
            };
        }
        equal!(CONSTRUCTION_PARAMETERS);
        equal!(BUILDING_DEFAULTS);
        equal!(PLACEMENT_PARAMETERS);
        equal!(BUSINESS_INITIALIZATION);
        equal!(BUSINESS_CONVERSION);
        equal!(BUSINESS_DEFINITIONS);
        equal!(CONSTRUCTION_ALLOWANCE);
        equal!(DEMOLITION_PARAMETERS);
        equal!(BUSINESS_VALUATION);
        equal!(REPORT_GRAPH_PARAMETERS);
        equal!(PROPERTY_VOLUME);
        assert!(
            actual
                .get(crate::game_data::player::AI_RESET_TEMPLATES)
                .unwrap()
                == expected
                    .get(crate::game_data::player::AI_RESET_TEMPLATES)
                    .unwrap()
        );
    }
}

#[test]
fn moved_report_valuation_and_reset_products_reach_consumers() {
    for shift in [0x38000, 0x1c0000] {
        let bytes = fixture(shift);
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let p = data.get(BUSINESS_VALUATION).unwrap();
        assert_eq!(p.profit_factor, 28.0625);
        assert_eq!(p.sale_scale, 35.125);
        let graph = data.get(REPORT_GRAPH_PARAMETERS).unwrap();
        assert_eq!(graph.left, 30.125);
        assert_eq!(graph.top, 31.125);
        assert_eq!(graph.padding, 34.125);
        let result =
            crate::business_report::graph(&[0; 544], [0, 0], [10., 20., 400., 300.], &image)
                .unwrap();
        assert_eq!(result.rect[..3], [40., 51., 366.]);
        let mut business = [0; 544];
        business[0x20..0x24].copy_from_slice(&2f32.to_le_bytes());
        let base = crate::ai_actions::liquidation_score::business_base_value(
            &business,
            &[[0; 916]],
            &image,
        )
        .unwrap();
        assert_eq!(base.to_f64(), 56.125);
        let reset = data
            .get(crate::game_data::player::AI_RESET_TEMPLATES)
            .unwrap();
        assert_eq!(reset.name, b"MAPLE\0");
        assert_eq!(reset.strategy, [0x39; 264]);
        assert_eq!(reset.finance, [0x63; 264]);
        assert_eq!(crate::ai_ownership::group_mapping(&image).unwrap()[17], 5);
        assert_eq!(
            crate::build_panel::special_residential_group(&image, 17).unwrap(),
            [5, 17, -1, -1]
        );
        let mut state = crate::ai_ownership::State::from_v14(&image).unwrap();
        state.groups[5][7] = 0x31;
        state.reset_from_v14(&image).unwrap();
        assert_eq!(state.groups[5][..7], [0, 5, 17, 255, 255, 2, 2]);
        assert_eq!(state.groups[5][7], 0x31);
        let mut player = crate::player_manager::Player {
            reference: 0x11000000,
            bytes: vec![0x5a; 0x1e50],
            auxiliaries: vec![],
        };
        player.reset_ai(&image, &mut 1, &mut |_| Ok(())).unwrap();
        assert_eq!(&player.bytes[0xe3c..0xe42], b"MAPLE\0");
        assert_eq!(player.bytes[0xe42], 0x5a);
        assert_eq!(&player.bytes[0xf40..0x1048], &[0x39; 264]);
        assert_eq!(&player.bytes[0x1048..0x1150], &[0x63; 264]);
    }
}
#[test]
#[ignore = "requires supplied 1.4 and genuine 1.3 executables; compares their own source cells"]
fn original_residual_products_equal_each_executables_own_data() {
    for (fixture, older) in [("EXE", false), ("EXE_13", true)] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let data = image.game_data().unwrap();
        let f = |at| u32::from_le_bytes(oracle(&bytes, &raw, older, at, 4).try_into().unwrap());
        let p = data.get(BUSINESS_VALUATION).unwrap();
        assert!(p.profit_factor.to_le_bytes() == oracle(&bytes, &raw, older, 0x5250e8, 8));
        for (value, at) in [
            (p.sale_scale, 0x525c50),
            (p.prestige_scale, 0x52502c),
            (p.prestige_offset, 0x525034),
            (p.age_scale, 0x5250e0),
            (p.monopoly_scale, 0x525af4),
            (p.empty_value, 0x525040),
            (p.liquidation_cash_goal, 0x525058),
        ] {
            assert!(value.to_bits() == f(at), "valuation field {at:x} {fixture}");
        }
        let p = data.get(REPORT_GRAPH_PARAMETERS).unwrap();
        for (value, at) in [
            (p.left, 0x525020),
            (p.top, 0x525088),
            (p.width_inset, 0x525084),
            (p.plot_left, 0x525080),
            (p.plot_inset, 0x52507c),
            (p.padding, 0x525048),
        ] {
            assert!(value.to_bits() == f(at), "graph field {at:x} {fixture}");
        }
        assert!(data.get(PROPERTY_VOLUME).unwrap().scale.to_bits() == f(0x52508c));
        let p = data
            .get(crate::game_data::player::AI_RESET_TEMPLATES)
            .unwrap();
        let name = oracle(&bytes, &raw, older, 0x53edb8, 260);
        let end = name.iter().position(|b| *b == 0).unwrap();
        assert!(p.name == name[..=end]);
        assert!(p.strategy == oracle(&bytes, &raw, older, 0x53fa18, 264));
        assert!(p.finance == oracle(&bytes, &raw, older, 0x540570, 264));
        let mapping = crate::ai_ownership::group_mapping(&image).unwrap();
        for (i, value) in mapping.into_iter().enumerate() {
            assert!(value == oracle(&bytes, &raw, older, 0x5385a4 + i as u32 * 88, 1)[0]);
        }
        for group in 0..12 {
            let actual = crate::ai_strategy_queries::group(&image, group).unwrap();
            for (slot, value) in actual.into_iter().enumerate() {
                assert!(
                    value.to_le_bytes()
                        == oracle(
                            &bytes,
                            &raw,
                            older,
                            0x5397ac + group * 60 + slot as u32 * 4,
                            4
                        )
                );
            }
        }
    }
}

#[test]
fn ambiguous_valuation_disables_only_its_named_feature() {
    let shift = 0x38000;
    let mut bytes = fixture(shift);
    // Add a second authored capital-value site with a different source cell.
    let code_start = 0x1d200;
    let at = (code_start..bytes.len() - 18)
        .find(|&at| bytes[at..at + 3] == [0xd9, 0x42, 0x20])
        .unwrap();
    let mut duplicate = bytes[at..at + 18].to_vec();
    put(&mut duplicate, 5, 0x5250f0 + shift);
    bytes.extend(duplicate);
    let length = (bytes.len() - code_start) as u32;
    put(&mut bytes, 0x1a8, length);
    put(&mut bytes, 0x1b0, length);
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        data.get(BUSINESS_VALUATION).unwrap_err().reason,
        Absence::Ambiguous
    );
    assert!(data.get(REPORT_GRAPH_PARAMETERS).is_ok());
    assert!(data.get(PROPERTY_VOLUME).is_ok());
    assert!(data.require_city("unrelated city").is_ok());
}

#[test]
fn missing_reset_template_reports_once_without_inventing_a_record() {
    let mut bytes = fixture(0x38000);
    let at = (0x1d200..bytes.len() - 12)
        .find(|&at| bytes[at] == 0xbf && bytes[at + 10..at + 12] == [0xf2, 0xae])
        .unwrap();
    bytes[at] = 0x90;
    let report = crate::executable::notice::Report::default();
    let _scope = report.enter();
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    for _ in 0..3 {
        assert_eq!(
            data.get(crate::game_data::player::AI_RESET_TEMPLATES)
                .unwrap_err()
                .reason,
            Absence::Missing
        );
    }
    assert_eq!(
        report
            .notices()
            .iter()
            .filter(|n| n.feature == "AI player reset")
            .count(),
        1
    );
    assert!(data.get(BUSINESS_VALUATION).is_ok());
}

#[test]
fn malformed_graph_input_reports_once_without_hiding_other_products() {
    let mut bytes = fixture(0x38000);
    put(&mut bytes, 0x200 + 0x48, f32::NAN.to_bits());
    let report = crate::executable::notice::Report::default();
    let _scope = report.enter();
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    for _ in 0..3 {
        assert_eq!(
            data.get(REPORT_GRAPH_PARAMETERS).unwrap_err().reason,
            Absence::Malformed
        );
    }
    assert_eq!(
        report
            .notices()
            .iter()
            .filter(|n| n.feature == "business report graph")
            .count(),
        1
    );
    assert!(data.get(BUSINESS_VALUATION).is_ok());
    assert!(data.get(PROPERTY_VOLUME).is_ok());
}

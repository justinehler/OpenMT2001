use super::*;
use crate::executable::{
    ExecutableData, registrations::names::LanguageBinding, resolver::Resolution,
};

fn languages(f: &mut Fixture, reverse: bool) -> Vec<usize> {
    language_count(f, reverse, 97)
}

fn language_count(f: &mut Fixture, reverse: bool, count: u32) -> Vec<usize> {
    let callback = f.call("invented_callback", 1, RECEIVER, CODE + 0x3800);
    put32(&mut f.bytes, callback + 6, CODE + 0x3700);
    let ids: Vec<_> = if reverse {
        (0..count).rev().collect()
    } else {
        (0..count).collect()
    };
    let rows = ids
        .into_iter()
        .map(|id| {
            let row = f.call(&format!("label_{id}"), 700 + id * 3, RECEIVER, BINDER);
            if count != 97 {
                f.byte(0x90);
            }
            row
        })
        .collect();
    f.byte(0xc3);
    rows
}

fn commodities(f: &mut Fixture, table: usize, count: usize) -> Vec<usize> {
    let mut stubs = vec![0; count];
    // Physical function ordering is unrelated to commodity IDs.
    for id in (0..count).rev() {
        let name = format!("goods_{id}");
        let pointer = DATA + (f.name - 0x4300) as u32;
        f.bytes[f.name..f.name + name.len()].copy_from_slice(name.as_bytes());
        f.name += name.len() + 1;
        stubs[id] = f.code;
        put32(&mut f.bytes, table + id * 4, CODE + (f.code - 0x300) as u32);
        f.byte(0xb8);
        f.word(pointer);
        f.byte(0xc3);
    }
    stubs
}

fn check_clients(image: &PeImage<'_>) {
    let names = image.demand_names().unwrap();
    assert_eq!(names.len(), 33);
    let resident = crate::resident::commodity_names(image).unwrap();
    assert_eq!(resident.len(), 32);
    let mut demand = crate::ai_demand::State {
        rows: [[0xa5; 264]; 33],
        ready: 0,
    };
    demand.initialize(image).unwrap();
    for (id, name) in names.iter().enumerate() {
        assert_eq!(name, format!("goods_{id}").as_bytes());
        assert_eq!(crate::player_manager::word(&demand.rows[id], 0), id as u32);
        assert_eq!(crate::player_manager::word(&demand.rows[id], 4), 0);
        assert_eq!(&demand.rows[id][8..8 + name.len()], name);
        assert_eq!(demand.rows[id][8 + name.len()], 0);
        assert!(demand.rows[id][9 + name.len()..].iter().all(|&b| b == 0xa5));
        if id < 32 {
            assert_eq!(resident[std::str::from_utf8(name).unwrap()], id as u8);
        }
    }
    #[cfg(feature = "lua4")]
    {
        let mut runtime = crate::lua4::Runtime::new().unwrap();
        crate::level_catalog::script::register_language(&mut runtime, image).unwrap();
        assert_eq!(runtime.number("label_43").unwrap(), Some(829.));
    }
}

#[test]
fn moved_name_families_reach_raw_and_resolved_clients() {
    for reverse in [false, true] {
        let mut f = Fixture::new();
        f.family("noise_", 8, true);
        languages(&mut f, reverse);
        commodities(&mut f, 0x3300, 33);
        let image = PeImage::parse(&f.bytes).unwrap();
        let bindings = image.language_bindings().unwrap();
        assert_eq!(bindings.len(), 97);
        assert_eq!(
            bindings
                .iter()
                .find(|b| b.name == b"label_43")
                .unwrap()
                .native_id,
            829
        );
        check_clients(&image);
        let owner =
            ExecutableData::resolve(f.bytes.clone(), Resolution::new(vec![], vec![]).unwrap())
                .unwrap();
        check_clients(&owner.view());
    }
}

#[test]
fn language_family_length_and_layout_are_supplied_not_version_gated() {
    for count in [7, 91, 95, 97, 113] {
        for reverse in [false, true] {
            let mut f = Fixture::new();
            // A terminal constant family with the same binders is a decoy:
            // repeated numbers do not describe distinct language rows.
            let callback = f.call("decoy_callback", 1, RECEIVER, CODE + 0x3800);
            put32(&mut f.bytes, callback + 6, CODE + 0x3700);
            for id in 0..14 {
                f.call(&format!("flag_{id}"), id % 3, RECEIVER, BINDER);
            }
            f.byte(0xc3);
            let rows = language_count(&mut f, reverse, count);
            assert_eq!(rows.len(), count as usize);
            let image = PeImage::parse(&f.bytes).unwrap();
            let bindings = image.language_bindings().unwrap();
            assert_eq!(bindings.len(), count as usize);
            for id in 0..count {
                assert!(
                    bindings
                        .iter()
                        .any(|entry| entry.name == format!("label_{id}").as_bytes()
                            && entry.native_id == 700 + id * 3)
                );
            }
        }
    }
}

#[test]
fn language_requires_the_function_to_numeric_terminal_relationship() {
    for mutation in 0..5 {
        let mut f = Fixture::new();
        let rows = language_count(&mut f, false, 19);
        match mutation {
            0 => f.bytes[0x300] = 0xc3,                // No function predecessor.
            1 => put32(&mut f.bytes, 0x300 + 6, DATA), // Not a callback.
            2 => put32(&mut f.bytes, 0x300 + 11, RECEIVER + 4),
            3 => f.bytes[f.code - 1] = 0x90, // Unterminated run.
            4 => put32(&mut f.bytes, rows[3] + 6, (700f32).to_bits()),
            _ => unreachable!(),
        }
        assert!(
            PeImage::parse(&f.bytes)
                .unwrap()
                .language_bindings()
                .is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn language_conflicts_and_malformed_roles_fail_before_vm_registration() {
    for mutation in 0..7 {
        let mut f = Fixture::new();
        let rows = languages(&mut f, false);
        match mutation {
            0 => {
                // Identical name, conflicting value.
                let pointer =
                    u32::from_le_bytes(f.bytes[rows[0] + 1..rows[0] + 5].try_into().unwrap());
                put32(&mut f.bytes, rows[1] + 1, pointer);
            }
            1 => put32(&mut f.bytes, rows[17] + 6, f32::NAN.to_bits()),
            2 => put32(&mut f.bytes, rows[17] + 6, 7.5f32.to_bits()),
            3 => put32(&mut f.bytes, rows[17] + 11, RECEIVER + 4),
            4 => {
                f.bytes[0x4200] = 0xc3;
            }
            5 => {
                languages(&mut f, true);
            }
            6 => {
                f.bytes[rows[17] + 15] = 0x90;
            }
            _ => unreachable!(),
        }
        let image = PeImage::parse(&f.bytes).unwrap();
        assert!(image.language_bindings().is_err(), "mutation {mutation}");
        // Missing optional language symbols do not poison another family.
        commodities(&mut f, 0x3300, 33);
        assert!(PeImage::parse(&f.bytes).unwrap().demand_names().is_ok());
    }
}

#[test]
fn commodity_conflicts_ambiguity_and_malformed_stubs_fail() {
    for mutation in 0..6 {
        let mut f = Fixture::new();
        let stubs = commodities(&mut f, 0x3300, if mutation == 4 { 34 } else { 33 });
        match mutation {
            0 => {
                let pointer = u32::from_le_bytes(f.bytes[0x3300..0x3304].try_into().unwrap());
                put32(&mut f.bytes, 0x3304, pointer);
            }
            1 => {
                f.bytes[stubs[17] + 5] = 0x90;
            }
            2 => put32(&mut f.bytes, 0x3300, DATA),
            3 => {
                let table = f.bytes[0x3300..0x3300 + 33 * 4].to_vec();
                f.bytes[0x3500..0x3500 + table.len()].copy_from_slice(&table);
            }
            4 => {} // A 33-entry slice of a longer family is not complete.
            5 => put32(&mut f.bytes, stubs[17] + 1, BASE + 0x8fff),
            _ => unreachable!(),
        }
        assert!(
            PeImage::parse(&f.bytes).unwrap().demand_names().is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn commodity_names_end_at_section_boundary_without_padding() {
    let mut f = Fixture::new();
    let stubs = commodities(&mut f, 0x3300, 33);
    put32(&mut f.bytes, stubs[32] + 1, DATA + 0xffe);
    f.bytes[0x52fe] = b'z';
    f.bytes[0x52ff] = 0;
    assert_eq!(
        PeImage::parse(&f.bytes).unwrap().demand_names().unwrap()[32],
        b"z"
    );
    f.bytes[0x52ff] = b'z';
    assert!(PeImage::parse(&f.bytes).unwrap().demand_names().is_err());
}

#[test]
fn demand_names_fit_the_copy_buffer_and_retain_opaque_tails() {
    for length in [255, 256] {
        let mut f = Fixture::new();
        let stubs = commodities(&mut f, 0x3300, 33);
        put32(&mut f.bytes, stubs[32] + 1, DATA + 0xe00);
        f.bytes[0x5100..0x5100 + length].fill(b'q');
        let image = PeImage::parse(&f.bytes).unwrap();
        if length == 255 {
            let mut demand = crate::ai_demand::State::default();
            demand.initialize(&image).unwrap();
            assert!(demand.rows[32][8..263].iter().all(|&b| b == b'q'));
            assert_eq!(demand.rows[32][263], 0);
        } else {
            assert!(image.demand_names().is_err());
        }
    }
}

#[test]
#[ignore = "requires supplied executables for all four builds"]
fn original_language_families_match_independent_oracles_on_all_four_builds() {
    for (fixture, start, count) in [
        ("EXE_10", 0x4d6935, 91),
        ("EXE_12", 0x4d84d5, 95),
        ("EXE_13", 0x4db555, 97),
        ("EXE", 0x4dc6f5, 97),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(fixture)).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let expected = legacy_language(&image, start, count);
        let structural =
            crate::executable::registrations::names::discover_languages_structural(&raw).unwrap();
        // Do not print original names, row values or short-region digests.
        assert!(
            structural == expected,
            "{fixture}: structural oracle mismatch"
        );
        assert!(
            image.language_bindings().unwrap() == expected,
            "{fixture}: known-path oracle mismatch"
        );
        let owner =
            ExecutableData::resolve(bytes.clone(), Resolution::new(vec![], vec![]).unwrap())
                .unwrap();
        assert!(
            owner.view().language_bindings().unwrap() == expected,
            "{fixture}: owned oracle mismatch"
        );
        let mut unknown = bytes.clone();
        unknown.extend_from_slice(b"invented unknown-build overlay");
        assert!(
            PeImage::parse(&unknown)
                .unwrap()
                .language_bindings()
                .unwrap()
                == expected,
            "{fixture}: unknown identity mismatch"
        );
        assert_eq!(expected.len(), count as usize);
        println!("{fixture}: known, structural, owned and unknown-identity discovery agree");
    }
}

fn legacy_language(image: &PeImage<'_>, start: u32, count: u32) -> Vec<LanguageBinding> {
    (0..count)
        .map(|index| {
            let code = image.at(start + index * 20, 20).unwrap();
            let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
            let value = f32::from_bits(word(&code[6..10]));
            assert!(value.is_finite() && value.fract() == 0. && value >= 0.);
            let pointer = word(&code[1..5]);
            let mut name = Vec::new();
            for offset in 0..256 {
                let byte = image.at(pointer + offset, 1).unwrap()[0];
                if byte == 0 {
                    return LanguageBinding {
                        name,
                        native_id: value as u32,
                    };
                }
                name.push(byte);
            }
            panic!("unterminated oracle name");
        })
        .collect()
}

// Independent pre-adapter oracle: original names/values are read privately,
// never embedded, hashed individually, or printed by a failing assertion.
fn legacy_names(image: &PeImage<'_>) -> (Vec<LanguageBinding>, Vec<Vec<u8>>) {
    let name = |pointer| {
        let mut bytes = Vec::new();
        for i in 0..256 {
            let byte = image.at(pointer + i, 1).unwrap()[0];
            if byte == 0 {
                return bytes;
            }
            bytes.push(byte);
        }
        panic!("unterminated reference name");
    };
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
    let languages = (0..97)
        .map(|i| {
            let code = image.at(0x4dc6f5 + i * 20, 20).unwrap();
            let value = f32::from_bits(word(&code[6..10]));
            assert!(value.is_finite() && value.fract() == 0. && value >= 0.);
            LanguageBinding {
                name: name(word(&code[1..5])),
                native_id: value as u32,
            }
        })
        .collect();
    let commodities = (0..33)
        .map(|i| {
            let stub = image
                .at(word(image.at(0x4706e0 + i * 4, 4).unwrap()), 6)
                .unwrap();
            assert!(stub[0] == 0xb8 && stub[5] == 0xc3);
            name(word(&stub[1..5]))
        })
        .collect();
    (languages, commodities)
}

#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_names_match_legacy_v14_and_reconstructed_v13() {
    let v14 = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let v13 = std::fs::read(crate::fixtures::path("EXE_13")).unwrap();
    let reference = PeImage::parse(&v14).unwrap();
    let (languages, commodities) = legacy_names(&reference);
    for bytes in [&v14, &v13] {
        let image = PeImage::parse(bytes).unwrap();
        let owner =
            ExecutableData::resolve(bytes.to_vec(), Resolution::new(vec![], vec![]).unwrap())
                .unwrap();
        for image in [&image, &owner.view()] {
            assert!(image.language_bindings().unwrap() == languages);
            assert!(image.demand_names().unwrap() == commodities);
            let resident = crate::resident::commodity_names(image).unwrap();
            let mut demand = crate::ai_demand::State::default();
            demand.initialize(image).unwrap();
            for (id, name) in commodities.iter().enumerate() {
                assert!(crate::player_manager::word(&demand.rows[id], 0) == id as u32);
                assert!(&demand.rows[id][8..8 + name.len()] == name);
                assert!(demand.rows[id][8 + name.len()] == 0);
                if id < 32 {
                    assert!(resident[std::str::from_utf8(name).unwrap()] == id as u8);
                }
            }
            #[cfg(feature = "lua4")]
            {
                let mut runtime = crate::lua4::Runtime::new().unwrap();
                crate::level_catalog::script::register_language(&mut runtime, image).unwrap();
                for binding in &languages {
                    assert!(
                        runtime
                            .number(std::str::from_utf8(&binding.name).unwrap())
                            .unwrap()
                            == Some(f64::from(binding.native_id))
                    );
                }
            }
        }
    }
}

#[test]
#[cfg(feature = "lua4")]
fn named_language_ids_translate_without_rewriting_callback_numbers() {
    use crate::executable::text::{NativeTextRow, TextKey, TextNamespace};
    let mut f = Fixture::new();
    languages(&mut f, false);
    let mut namespace = TextNamespace::unresolved(110, &[0; 2048], &[]);
    for id in 0..97 {
        namespace
            .bind(TextKey(10 + id), NativeTextRow(700 + id * 3))
            .unwrap();
    }
    let image = PeImage::parse(&f.bytes)
        .unwrap()
        .with_text_namespace(namespace);
    let mut runtime = crate::lua4::Runtime::new().unwrap();
    crate::level_catalog::script::register_language(&mut runtime, &image).unwrap();
    runtime.register("capture", 8123).unwrap();
    let mut calls = Vec::new();
    runtime
        .execute(
            "invented numeric arguments",
            b"capture(829,label_43,700,3)",
            &mut |id, args| {
                calls.push((id, args.to_vec()));
                Ok(None)
            },
        )
        .unwrap();
    assert_eq!(
        calls,
        vec![(
            8123,
            vec![
                crate::lua4::Value::Number(829.),
                crate::lua4::Value::Number(53.),
                crate::lua4::Value::Number(700.),
                crate::lua4::Value::Number(3.)
            ]
        )]
    );
    let catalog = crate::level_catalog::script::load(
        &image,
        b"Frontend.RegisterLevel_Id(500001,'invented',label_43,label_44)",
        false,
        |_| Ok(Some(123)),
    )
    .unwrap();
    assert!(matches!(
        catalog.levels[0].labels(),
        crate::level_catalog::Labels::Localized {
            title: 53,
            description: 54
        }
    ));
}

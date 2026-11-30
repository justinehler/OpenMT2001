use super::*;
use crate::game_data::{residents::COMMODITY_DEFAULTS, scripts::*};

fn bindings(f: &mut Fixture, symbols: &[&str], seed: u32) -> Vec<f32> {
    let mut values = vec![0.; symbols.len()];
    for (index, name) in symbols.iter().enumerate().rev() {
        let value = seed + index as u32;
        f.call(name, value, RECEIVER, BINDER);
        values[index] = value as f32;
        f.byte(0x90);
    }
    values
}

#[test]
fn moved_script_operands_reach_the_named_store_and_vm() {
    for padding in [0, 137] {
        let mut f = Fixture::new();
        f.code += padding;
        let cameras = bindings(&mut f, CAMERA_SYMBOLS, 1200);
        let tutorial = bindings(&mut f, TUTORIAL_SYMBOLS, 2300);
        let objectives = bindings(&mut f, OBJECTIVE_SYMBOLS, 3400);
        let image = PeImage::parse(&f.bytes).unwrap();
        let data = image.game_data().unwrap();
        for (key, expected) in [
            (CAMERA, cameras),
            (TUTORIAL, tutorial),
            (OBJECTIVES, objectives),
        ] {
            assert_eq!(data.get(key).unwrap().values, expected);
        }
        #[cfg(feature = "lua4")]
        {
            let mut vm = crate::lua4::Runtime::new().unwrap();
            crate::level_script::objective_selection::register_constants(&mut vm, &image).unwrap();
            for (index, symbol) in OBJECTIVE_SYMBOLS.iter().enumerate() {
                assert_eq!(vm.number(symbol).unwrap(), Some(3400. + index as f64));
            }
        }
    }
}

#[test]
fn source_float_bits_are_retained_without_integer_conversion() {
    let mut f = Fixture::new();
    let first = f.call(CAMERA_SYMBOLS[0], 1, RECEIVER, BINDER);
    let second = f.call(CAMERA_SYMBOLS[1], 2, RECEIVER, BINDER);
    let expected = [(-13.75_f32).to_bits(), (-0.0_f32).to_bits()];
    put32(&mut f.bytes, first + 6, expected[0]);
    put32(&mut f.bytes, second + 6, expected[1]);
    let image = PeImage::parse(&f.bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(CAMERA)
            .unwrap()
            .values
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn duplicate_script_operand_is_ambiguous_even_when_values_agree() {
    let mut f = Fixture::new();
    bindings(&mut f, CAMERA_SYMBOLS, 1200);
    f.call(CAMERA_SYMBOLS[0], 1200, RECEIVER, BINDER);
    let image = PeImage::parse(&f.bytes).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        data.get(CAMERA).unwrap_err().reason,
        crate::game_data::Absence::Ambiguous
    );
}

#[test]
fn missing_script_family_degrades_independently_once() {
    let mut f = Fixture::new();
    bindings(&mut f, CAMERA_SYMBOLS, 1200);
    let image = PeImage::parse(&f.bytes).unwrap();
    let data = image.game_data().unwrap();
    assert!(data.get(CAMERA).is_ok());
    for _ in 0..3 {
        assert!(data.get(TUTORIAL).is_err());
    }
    assert!(data.require_city("invented-city").is_ok());
    let entries = data.capabilities().snapshot();
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry.feature == "Tutorial numeric bindings")
            .count(),
        1
    );
}

#[test]
fn unrelated_receivers_cannot_supply_one_binding_family() {
    let mut f = Fixture::new();
    f.call(CAMERA_SYMBOLS[0], 1200, RECEIVER, BINDER);
    f.call(CAMERA_SYMBOLS[1], 1201, RECEIVER + 4, BINDER);
    let image = PeImage::parse(&f.bytes).unwrap();
    assert_eq!(
        image.game_data().unwrap().get(CAMERA).unwrap_err().reason,
        crate::game_data::Absence::Ambiguous
    );
}

#[test]
fn script_operand_requires_a_valid_numeric_binder() {
    let mut f = Fixture::new();
    bindings(&mut f, CAMERA_SYMBOLS, 1200);
    f.bytes[0x4200] = 0xc3;
    let image = PeImage::parse(&f.bytes).unwrap();
    assert_eq!(
        image.game_data().unwrap().get(CAMERA).unwrap_err().reason,
        crate::game_data::Absence::Malformed
    );
}

#[test]
#[ignore = "requires supplied original executable"]
fn source_numeric_bindings_equal_each_copys_operands() {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    // Whole-file identities select independent test-oracle positions only.
    // Production discovery never uses these shifts or executable versions.
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let shift = match hash.as_str() {
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95" => 0x5dc0,
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d" => 0x4220,
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928" => 0x11a0,
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b" => 0,
        _ => panic!("no independent operand oracle for supplied file"),
    };
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    for (key, operands) in [
        (CAMERA, &[0x4da076, 0x4da0c6][..]),
        (
            TUTORIAL,
            &[
                0x4dbe57, 0x4dbcef, 0x4dbc8b, 0x4dbcb3, 0x4dbc9f, 0x4dbcc7, 0x4dbcdb, 0x4dbd03,
                0x4dbd17, 0x4dbd2b, 0x4dbd3f, 0x4dbd53, 0x4dc14c, 0x4dc160, 0x4dc174, 0x4dc188,
                0x4dc19c, 0x4dc1b0, 0x4dc110, 0x4dc23c, 0x4dc250, 0x4dc264, 0x4dc278, 0x4dc28c,
                0x4dc2c8, 0x4dc2b4, 0x4dc2a0, 0x4dc1d8, 0x4dc1ec, 0x4dc0fc, 0x4dc124, 0x4dc138,
                0x4dbd7b, 0x4dbd8f, 0x4dbda3, 0x4dbdb7, 0x4dbdcb, 0x4dbddf, 0x4dbdf3, 0x4dbe07,
                0x4dbe1b, 0x4dbfa8, 0x4dbfbc, 0x4dbfd0, 0x4dbfe4, 0x4dbff8, 0x4dc00c, 0x4dc020,
                0x4dc034, 0x4dc048, 0x4dc05c, 0x4dc070, 0x4dc084, 0x4dc098, 0x4dc0ac, 0x4dc0c0,
                0x4dc0d4, 0x4dc200, 0x4dc214, 0x4dc228, 0x4dc2dc, 0x4dc2f0, 0x4dc304, 0x4dc318,
                0x4dc3cc,
            ][..],
        ),
        (
            OBJECTIVES,
            &[0x4db13f, 0x4db153, 0x4db167, 0x4db17b, 0x4db18f, 0x4db1a3][..],
        ),
    ] {
        let values = &data.get(key).unwrap().values;
        assert_eq!(values.len(), operands.len());
        for (value, address) in values.iter().zip(operands) {
            let source_address = if shift == 0x5dc0 {
                match *address {
                    0x4da076 => 0x4d4346,
                    0x4da0c6 => 0x4d4396,
                    0x4db13f => 0x4d539f,
                    0x4db153 => 0x4d53b3,
                    0x4db167 => 0x4d53c7,
                    0x4db17b => 0x4d53db,
                    0x4db18f => 0x4d53ef,
                    0x4db1a3 => 0x4d5403,
                    _ => address - shift,
                }
            } else {
                address - shift
            };
            let source = image.raw().at(UserVa(source_address), 4).unwrap();
            assert_eq!(
                value.to_bits(),
                u32::from_le_bytes(source.try_into().unwrap()),
                "{} operand {address:x}",
                key.id()
            );
        }
    }
}

fn commodity_rows(f: &mut Fixture, at: usize) -> [[u8; 28]; 32] {
    let rows = std::array::from_fn(|index| {
        let mut row = [0x5a; 28];
        for (offset, value) in [
            (0, index as u32),
            (4, 120 + index as u32),
            (8, 220 + index as u32),
            (12, 7100 + index as u32),
            (20, (index as f32 + 1.25).to_bits()),
            (24, (index as f32 + 0.75).to_bits()),
        ] {
            row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        row
    });
    for (index, row) in rows.iter().enumerate() {
        f.bytes[at + index * 28..at + (index + 1) * 28].copy_from_slice(row);
    }
    rows
}

fn assert_commodity_fields(
    definitions: &crate::game_data::residents::CommodityDefaults,
    rows: &[[u8; 28]; 32],
) {
    for (row, bytes) in definitions.rows.iter().zip(rows) {
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(row.ordinal, word(0));
        assert_eq!(row.reserved, bytes[12..16]);
        assert_eq!(row.active, bytes[16..20]);
        assert_eq!(row.value.to_bits(), word(20));
        assert_eq!(row.markup.to_bits(), word(24));
    }
}

#[test]
fn moved_commodity_defaults_retain_fields_padding_and_memberships() {
    for at in [0x4700, 0x4804] {
        let mut f = Fixture::new();
        let rows = commodity_rows(&mut f, at);
        let image = PeImage::parse(&f.bytes).unwrap();
        let definitions = image.game_data().unwrap().get(COMMODITY_DEFAULTS).unwrap();
        assert_commodity_fields(definitions, &rows);
        #[cfg(feature = "lua4")]
        {
            let state = crate::commodity_script::State::from_v14(&image, [7; 5]).unwrap();
            assert_eq!(state.rows, rows);
            assert_eq!(state.memberships, [7; 5]);
        }
    }
}

#[test]
fn duplicate_or_incomplete_commodity_defaults_are_unavailable() {
    let mut f = Fixture::new();
    commodity_rows(&mut f, 0x4700);
    commodity_rows(&mut f, 0x4b00);
    let image = PeImage::parse(&f.bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(COMMODITY_DEFAULTS)
            .unwrap_err()
            .reason,
        crate::game_data::Absence::Ambiguous
    );
    put32(&mut f.bytes, 0x4700 + 31 * 28, 99);
    put32(&mut f.bytes, 0x4b00 + 31 * 28, 99);
    let image = PeImage::parse(&f.bytes).unwrap();
    assert_eq!(
        image
            .game_data()
            .unwrap()
            .get(COMMODITY_DEFAULTS)
            .unwrap_err()
            .reason,
        crate::game_data::Absence::Missing
    );
}

#[test]
#[ignore = "requires supplied original executable"]
fn source_commodity_defaults_equal_own_rows_with_forced_discovery() {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let offset = match hash.as_str() {
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95" => 0x12bf28,
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d" => 0x12cdc0,
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928" => 0x139df0,
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b" => 0x13be98,
        _ => panic!("no independent commodity oracle for supplied file"),
    };
    let mut moved_identity = bytes.clone();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    moved_identity[pe + 8] ^= 0x80; // COFF timestamp only, no source data changed.
    for supplied in [&bytes, &moved_identity] {
        let image = PeImage::parse(supplied).unwrap();
        let definitions = image.game_data().unwrap().get(COMMODITY_DEFAULTS).unwrap();
        let mut expected = std::array::from_fn(|i| {
            bytes[offset + i * 28..offset + (i + 1) * 28]
                .try_into()
                .unwrap()
        });
        assert_commodity_fields(definitions, &expected);
        for row in &mut expected {
            for at in [4, 8] {
                let native = u32::from_le_bytes(row[at..at + 4].try_into().unwrap());
                row[at..at + 4].copy_from_slice(&image.canonical_text_id(native).to_le_bytes());
            }
        }
        #[cfg(feature = "lua4")]
        assert_eq!(
            crate::commodity_script::State::from_v14(&image, [0; 5])
                .unwrap()
                .rows,
            expected
        );
    }
}

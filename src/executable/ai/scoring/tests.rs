use super::*;
use crate::{game_data::ai::*, gameplay_values, pe::PeImage};

const BASE: u32 = 0x700000;
const CODE: usize = 0x200;
const DATA: usize = CODE + 2 * WINDOW + 0x200;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn fixture() -> Vec<u8> {
    let data_length = 0x4000;
    let mut bytes = vec![0x90; DATA + data_length];
    bytes[..CODE].fill(0);
    bytes[DATA..].fill(0);
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, BASE);
    for (header, offset, length, flags) in [
        (0x180, CODE, DATA - CODE, 0x6000_0020),
        (0x1a8, DATA, data_length, 0x4000_0040),
    ] {
        put(&mut bytes, header, length as u32);
        put(&mut bytes, header + 4, offset as u32 + 0x1000);
        put(&mut bytes, header + 8, length as u32);
        put(&mut bytes, header + 12, offset as u32);
        put(&mut bytes, header + 28, flags);
    }
    let rows = DATA + 0x40;
    let rows_address = BASE + 0x1000 + rows as u32;
    for (index, byte) in bytes[rows..rows + 7 * 788].iter_mut().enumerate() {
        *byte = (index % 251) as u8;
    }
    let mut at = CODE;
    for (step, (fixed, length)) in STAGE_SHAPE.iter().enumerate() {
        bytes[at..at + length].fill(0x11 + step as u8);
        bytes[at..at + fixed.len()].copy_from_slice(fixed);
        at += length;
    }
    at += 16;
    bytes[at..at + SCALED_ROW.len()].copy_from_slice(SCALED_ROW);
    put(&mut bytes, at + SCALED_ROW.len(), rows_address);
    bytes
}

#[test]
fn store_holds_module_scoring_parameters_and_extracted_templates() {
    let bytes = fixture();
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    assert_eq!(
        *data.get(VALUATION_CLASSES).unwrap(),
        gameplay_values::ai::VALUATION_CLASSES
    );
    assert_eq!(
        *data.get(VALUATION_LIMITS).unwrap(),
        gameplay_values::ai::VALUATION_LIMITS
    );
    assert_eq!(
        *data.get(VALUATION_SCORES).unwrap(),
        gameplay_values::ai::VALUATION_SCORES
    );
    assert_eq!(
        *data.get(TARGET_PARAMETERS).unwrap(),
        gameplay_values::ai::TARGET_PARAMETERS
    );
    assert_eq!(
        *data.get(CANDIDATE_PARAMETERS).unwrap(),
        gameplay_values::ai::CANDIDATE_PARAMETERS
    );
    assert_eq!(
        data.get(STRATEGY_TEMPLATES).unwrap().rows[1][0],
        (788 % 251) as u8
    );
}

#[test]
fn absent_or_repeated_stage_routine_is_not_guessed() {
    let clean = fixture();

    let mut absent = clean.clone();
    absent[CODE] = 0x90;
    assert_eq!(
        templates(PeImage::parse(&absent).unwrap().raw()),
        Err(Absence::Missing)
    );

    let mut repeated = clean;
    repeated.copy_within(CODE..CODE + 32, CODE + WINDOW);
    assert_eq!(
        templates(PeImage::parse(&repeated).unwrap().raw()),
        Err(Absence::Ambiguous)
    );
}

/// The older reads named fixed positions of the 1.4 executable; the store must
/// give those inputs bit for bit.
#[test]
#[ignore = "requires the original 1.4 executable"]
fn original_inputs_match_the_1_4_positions() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let data = image.game_data().unwrap();
    let legacy = crate::game_data::testing::authored_ai(&bytes).unwrap();
    fn same<T: crate::game_data::GameItem + std::fmt::Debug>(
        actual: &crate::game_data::GameDataStore,
        legacy: &crate::game_data::GameDataStore,
        key: crate::game_data::ItemKey<T>,
    ) {
        // Debug text distinguishes every finite float's bits, signed zero too.
        assert_eq!(
            format!("{:?}", actual.get(key).unwrap()),
            format!("{:?}", legacy.get(key).unwrap())
        );
    }
    same(data, &legacy, VALUATION_CLASSES);
    same(data, &legacy, VALUATION_LIMITS);
    same(data, &legacy, VALUATION_SCORES);
    same(data, &legacy, TARGET_PARAMETERS);
    same(data, &legacy, CANDIDATE_PARAMETERS);
    same(data, &legacy, STRATEGY_TEMPLATES);
}

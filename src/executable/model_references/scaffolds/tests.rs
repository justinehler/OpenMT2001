use super::super::tests::Fixture;
use super::*;
use crate::executable::schema::UserVa;

const BASE: u32 = 0x710000;
const CODE: u32 = BASE + 0x1000;
const NAMES: u32 = BASE + 0x11000;
const HANDLES: u32 = BASE + 0x18000;
const LOADER: u32 = CODE + 0x8000;

/// Authored loads: `names[slot]` is the model number each slot asks for.
fn authored(names: &[usize], copies: usize) -> Vec<u8> {
    let mut bytes = Fixture::new().bytes;
    let mut at = 0x200;
    for name in 0..16 {
        let text = format!("invented\\scaffold_{name}.mesh\0");
        let start = 0x10200 + name * 64;
        bytes[start..start + text.len()].copy_from_slice(text.as_bytes());
    }
    let mut emit = |bytes: &mut Vec<u8>, code: &[u8]| {
        bytes[at..at + code.len()].copy_from_slice(code);
        at += code.len();
        CODE + (at - 0x200) as u32
    };
    for _ in 0..copies {
        for (slot, &name) in names.iter().enumerate() {
            emit(&mut bytes, &[0x6a, 0, 0x68]);
            emit(&mut bytes, &(HANDLES + slot as u32 * HANDLE).to_le_bytes());
            emit(&mut bytes, &[0x68]);
            let end = emit(&mut bytes, &(NAMES + name as u32 * 64).to_le_bytes());
            let end = if slot == 0 {
                emit(&mut bytes, &[0xc7, 0x80, 1, 2, 0, 0, 3, 0, 0, 0])
            } else {
                end
            };
            emit(&mut bytes, &[0xe8]);
            emit(&mut bytes, &LOADER.wrapping_sub(end + 5).to_le_bytes());
            if slot == 5 {
                emit(&mut bytes, &[0x83, 0xc4, 72]);
            }
        }
        emit(&mut bytes, &[0xc3]);
    }
    bytes
}
const SHAPES: [usize; 12] = [0, 1, 2, 3, 4, 5, 0, 7, 8, 9, 4, 11];

fn paths(bytes: &[u8]) -> Result<[String; 12], Absence> {
    find(&RawPe::parse(bytes).unwrap())
}

#[test]
fn twelve_loads_give_their_names_in_slot_order() {
    let found = paths(&authored(&SHAPES, 1)).unwrap();
    for (path, name) in found.iter().zip(SHAPES) {
        assert_eq!(path, &format!("invented\\scaffold_{name}.mesh"));
    }
}

#[test]
fn another_family_or_a_second_candidate_is_not_taken() {
    let mut distinct = SHAPES;
    distinct[6] = 12;
    assert_eq!(paths(&authored(&distinct, 1)), Err(Absence::Missing));
    assert_eq!(paths(&authored(&SHAPES[..11], 1)), Err(Absence::Missing));
    assert_eq!(paths(&authored(&SHAPES, 2)), Err(Absence::Ambiguous));
}

/// Each version's loads give the names at that version's own positions, and
/// they are the names 1.4 asks for.
fn original(name: &str, positions: [u32; 10]) {
    let latest = [
        0x547be8, 0x547ba4, 0x547b60, 0x547b28, 0x547af0, 0x547aac, 0x547a68, 0x547a2c, 0x5479f0,
        0x5479b4,
    ];
    let expected = |key: &str, positions: [u32; 10]| {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        // Ten names fill twelve slots; two of them are used twice.
        [0, 1, 2, 3, 4, 5, 0, 6, 7, 8, 4, 9].map(|index: usize| {
            let text = raw.at(UserVa(positions[index]), 260).unwrap();
            let end = text.iter().position(|&b| b == 0).unwrap();
            String::from_utf8(text[..end].to_vec()).unwrap()
        })
    };
    let own = expected(name, positions);
    assert!(own == expected("EXE", latest));
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let store = crate::executable::game_data::extract(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
        Default::default(),
    )
    .unwrap();
    assert!(store.get(SCAFFOLD_MODELS).unwrap().paths == own);
}
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_scaffold_models() {
    original(
        "EXE",
        [
            0x547be8, 0x547ba4, 0x547b60, 0x547b28, 0x547af0, 0x547aac, 0x547a68, 0x547a2c,
            0x5479f0, 0x5479b4,
        ],
    );
}
#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_v13_scaffold_models() {
    original(
        "EXE_13",
        [
            0x5459f4, 0x5459b0, 0x54596c, 0x545934, 0x5458fc, 0x5458b8, 0x545874, 0x545838,
            0x5457fc, 0x5457c0,
        ],
    );
}
#[test]
#[ignore = "requires supplied 1.0 and 1.4 executables"]
fn original_v10_scaffold_models() {
    original(
        "EXE_10",
        [
            0x537824, 0x5377e0, 0x53779c, 0x537764, 0x53772c, 0x5376e8, 0x5376a4, 0x537668,
            0x53762c, 0x5375f0,
        ],
    );
}
#[test]
#[ignore = "requires supplied 1.2 and 1.4 executables"]
fn original_v12_scaffold_models() {
    original(
        "EXE_12",
        [
            0x538700, 0x5386bc, 0x538678, 0x538640, 0x538608, 0x5385c4, 0x538580, 0x538544,
            0x538508, 0x5384cc,
        ],
    );
}

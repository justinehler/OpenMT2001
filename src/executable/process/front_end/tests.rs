use super::*;
use crate::executable::process;

fn put(bytes: &mut [u8], address: u32, value: &[u8]) {
    let offset = RawPe::parse(bytes)
        .unwrap()
        .file_offset(UserVa(address), value.len())
        .unwrap()
        .0;
    bytes[offset..offset + value.len()].copy_from_slice(value);
}
fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}
fn colors() -> [u32; 18] {
    std::array::from_fn(|i| 0x0102_0300 + i as u32)
}
/// Authored rows; kind zero is the optional last row.
fn option_row(kind: u32) -> Vec<u8> {
    words(&[kind, 40 + kind, kind, kind * 9, 2, kind * 3])
}

struct Fixture {
    bytes: Vec<u8>,
    anchors: Vec<Anchor>,
    positions: Vec<u32>,
}

fn fixture(moved: bool) -> Fixture {
    let (mut bytes, mut anchors, fields) = process::tests::fixture_fields(moved, false, FIELDS);
    let data_offset = bytes.len() - 64;
    bytes.resize(data_offset + 0x30000, 0);
    bytes[0x178 + 40 + 16..0x178 + 40 + 20].copy_from_slice(&0x30000u32.to_le_bytes());
    let positions: Vec<u32> = fields.iter().map(|binding| binding.native.0).collect();
    put(&mut bytes, positions[PALETTE], &words(&colors()));
    for (index, kind) in [3, 6, 4, 5, 1, 2, 0].into_iter().enumerate() {
        let address = positions[OPTIONS] + (index * OPTION_ROW) as u32;
        put(&mut bytes, address, &option_row(kind));
    }
    put(&mut bytes, positions[CAMERA], &2.5f32.to_le_bytes());
    for (index, text) in [
        (MISSING_TITLE, "authored heading\0"),
        (MISSING_BODY, "authored %d\nsecond line\0"),
        (INCOMPATIBLE_TITLE, "other heading\0"),
        (INCOMPATIBLE_BODY, "other body\0"),
    ] {
        put(&mut bytes, positions[index], text.as_bytes());
    }
    // Alternatives need each authored context to identify its role on its own.
    for anchor in &anchors {
        let start = anchor.operand - process::PREFIX;
        put(&mut bytes, start + 4, &[0x10 + anchor.root as u8]);
    }
    let raw = RawPe::parse(&bytes).unwrap();
    let mut references: Vec<_> = raw.relocations().iter().map(|r| r.address.0).collect();
    references.sort_unstable();
    for anchor in &mut anchors {
        anchor.digest = process::context(&raw, &references, anchor.operand).unwrap();
    }
    Fixture {
        bytes,
        anchors,
        positions,
    }
}

type Products = (Result<Notice, Absence>, Result<Notice, Absence>);

fn discover(bytes: &[u8], anchors: &[Anchor]) -> Products {
    let raw = RawPe::parse(bytes).unwrap();
    let fields = locate::<7>(&raw, FIELDS, anchors, None).unwrap();
    let at = |index: usize| single(&fields[index]);
    (
        notice(&raw, at(MISSING_TITLE), at(MISSING_BODY)),
        notice(&raw, at(INCOMPATIBLE_TITLE), at(INCOMPATIBLE_BODY)),
    )
}

#[test]
fn moved_fields_are_read_where_the_code_points() {
    let original = fixture(false);
    let moved = fixture(true);
    let products = discover(&moved.bytes, &original.anchors);
    assert_eq!(products, discover(&original.bytes, &original.anchors));
    let (missing, incompatible) = products;
    assert_eq!(missing.unwrap().body, b"authored %d\nsecond line");
    assert_eq!(incompatible.unwrap().title, b"other heading");
    let store = crate::executable::game_data::extract(
        &PeImage::parse(&original.bytes).unwrap(),
        Default::default(),
    )
    .unwrap();
    assert_eq!(
        store.get(PANEL_COLORS).unwrap(),
        &gameplay_values::process::PANEL_COLORS
    );
    assert_eq!(
        store.get(OBJECTIVE_OPTIONS).unwrap().rows,
        gameplay_values::process::OBJECTIVE_OPTIONS
    );
    assert_eq!(
        store.get(STRATEGIC_CAMERA).unwrap(),
        &gameplay_values::process::STRATEGIC_CAMERA
    );
    assert_eq!(
        store.get(CHARACTER_RECORDS).unwrap(),
        &gameplay_values::process::CHARACTER_RECORDS
    );
}

#[test]
fn a_missing_reference_leaves_only_its_own_product_unavailable() {
    let Fixture {
        mut bytes, anchors, ..
    } = fixture(false);
    for anchor in anchors.iter().filter(|anchor| anchor.root == MISSING_BODY) {
        put(&mut bytes, anchor.operand, &[0; 4]);
    }
    let (missing, incompatible) = discover(&bytes, &anchors);
    assert!(incompatible.is_ok());
    assert_eq!(missing, Err(Absence::Missing));
}

#[test]
fn a_resource_name_is_a_whole_string_on_a_pool_boundary() {
    let Fixture {
        mut bytes,
        positions,
        ..
    } = fixture(false);
    let at = positions[PALETTE] + 0x100;
    put(&mut bytes, at, b"first.wav\0\0\0xx/second.wav\0");
    let wanted: [&[u8]; 4] = [b"first.wav", b"second.wav", b"first", b"xx/second.wav"];
    let wanted = wanted.into_iter().collect();
    // A tail of a longer string, and a prefix of one, are other names.
    let found = names::present(&RawPe::parse(&bytes).unwrap(), &wanted).unwrap();
    assert!(found.into_iter().eq([&b"first.wav"[..], b"xx/second.wav"]));
}

/// Every product of one supplied version equals the values at that copy's own
/// positions, and the code contexts alone reach the same positions.
fn original(name: &str, build: usize) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let positions = KNOWN[build].1;
    let found = locate::<7>(&raw, FIELDS, ANCHORS, None).unwrap();
    for (index, &position) in positions.iter().enumerate() {
        match position {
            0 => assert!(found[index].is_empty(), "field {index}"),
            _ => assert_eq!(single(&found[index]), Ok(position), "field {index}"),
        }
    }
    let image = PeImage::parse(&bytes).unwrap();
    let store = crate::executable::game_data::extract(&image, Default::default()).unwrap();
    assert_eq!(
        store.get(PANEL_COLORS).unwrap(),
        &gameplay_values::process::PANEL_COLORS
    );
    assert_eq!(
        store.get(STRATEGIC_CAMERA).unwrap(),
        &gameplay_values::process::STRATEGIC_CAMERA
    );
    assert_eq!(
        store.get(OBJECTIVE_OPTIONS).unwrap().rows,
        gameplay_values::process::OBJECTIVE_OPTIONS
    );
    assert_eq!(
        store.get(CHARACTER_RECORDS).unwrap(),
        &gameplay_values::process::CHARACTER_RECORDS
    );
    let text = |address| {
        let mut bytes = Vec::new();
        for offset in 0.. {
            match raw.at(UserVa(address + offset), 1).unwrap()[0] {
                0 => break,
                byte => bytes.push(byte),
            }
        }
        bytes
    };
    for (key, title, body) in [
        (
            INCOMPATIBLE_SAVE_NOTICE,
            INCOMPATIBLE_TITLE,
            INCOMPATIBLE_BODY,
        ),
        (MISSING_LEVEL_NOTICE, MISSING_TITLE, MISSING_BODY),
    ] {
        if positions[body] == 0 {
            assert!(store.get(key).is_err());
        } else {
            let notice = store.get(key).unwrap();
            assert_eq!(notice.title, text(positions[title]));
            assert_eq!(notice.body, text(positions[body]));
        }
    }

    // The products agree with 1.4's wherever this version has them.
    let latest = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let latest = crate::executable::game_data::extract(
        &PeImage::parse(&latest).unwrap(),
        Default::default(),
    )
    .unwrap();
    for key in [
        AUCTION_EFFECT_NAMES,
        ERA_MUSIC_NAMES,
        RESULT_MUSIC_NAMES,
        TRANSPORT_EFFECT_NAMES,
        GAMEPLAY_EFFECT_NAMES,
    ] {
        assert_eq!(store.get(key).unwrap(), latest.get(key).unwrap());
    }
    assert_eq!(
        store.get(INCOMPATIBLE_SAVE_NOTICE).unwrap(),
        latest.get(INCOMPATIBLE_SAVE_NOTICE).unwrap()
    );
}
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_front_end_inputs() {
    original("EXE", 0);
}
#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_v13_front_end_inputs() {
    original("EXE_13", 1);
}
#[test]
#[ignore = "requires supplied 1.0 and 1.4 executables"]
fn original_v10_front_end_inputs() {
    original("EXE_10", 2);
}
#[test]
#[ignore = "requires supplied 1.2 and 1.4 executables"]
fn original_v12_front_end_inputs() {
    original("EXE_12", 3);
}

use super::*;
use crate::executable::process;
use crate::executable::schema::UserVa;

/// Invented code whose nine authored contexts each refer to one invented string.
fn fixture(moved: bool, duplicate: bool) -> (Vec<u8>, Vec<Anchor>) {
    let (mut bytes, mut anchors, fields) = process::tests::fixture_fields(moved, duplicate, FIELDS);
    let data_offset = bytes.len() - 64;
    bytes.resize(data_offset + 0x30000, 0);
    bytes[0x178 + 40 + 16..0x178 + 40 + 20].copy_from_slice(&0x30000u32.to_le_bytes());
    for (index, binding) in fields.iter().enumerate() {
        for copy in 0..if duplicate { 2 } else { 1 } {
            let target = binding.native.0 + copy * 0x10000;
            let offset = RawPe::parse(&bytes)
                .unwrap()
                .file_offset(UserVa(target), 1)
                .unwrap()
                .0;
            let string = format!("Invented warning {index}\0");
            bytes[offset..offset + string.len()].copy_from_slice(string.as_bytes());
        }
    }
    for anchor in &anchors {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(anchor.operand - process::PREFIX), process::WINDOW)
            .unwrap()
            .0;
        for copy in 0..if duplicate { 2 } else { 1 } {
            bytes[offset + copy * FIELDS.len() * 512 + 4] = 0x10 + anchor.root as u8;
        }
    }
    let raw = RawPe::parse(&bytes).unwrap();
    let mut references: Vec<_> = raw.relocations().iter().map(|r| r.address.0).collect();
    references.sort_unstable();
    for anchor in &mut anchors {
        anchor.digest = process::context(&raw, &references, anchor.operand).unwrap();
    }
    (bytes, anchors)
}

fn discover(bytes: &[u8], anchors: &[Anchor]) -> Result<MultiplayerWarnings, Absence> {
    let raw = RawPe::parse(bytes).unwrap();
    read(&raw, &locate::<9>(&raw, FIELDS, anchors, None)?)
}

#[test]
fn warnings_follow_their_references_and_are_named_by_meaning() {
    let (bytes, anchors) = fixture(false, false);
    let (moved, moved_anchors) = fixture(true, false);
    let found = discover(&bytes, &anchors).unwrap();
    assert_eq!(discover(&moved, &moved_anchors).unwrap(), found);
    assert_eq!(found.differences[0], b"Invented warning 0");
    assert_eq!(found.differences[6], b"Invented warning 6");
    assert_eq!(found.title, b"Invented warning 7");
    assert_eq!(found.late_command, b"Invented warning 8");
}

#[test]
fn a_second_or_missing_reference_leaves_the_warnings_unavailable() {
    let (bytes, anchors) = fixture(false, true);
    assert_eq!(discover(&bytes, &anchors), Err(Absence::Ambiguous));
    let (bytes, anchors) = fixture(false, false);
    let others: Vec<_> = anchors
        .into_iter()
        .filter(|anchor| anchor.root != 0)
        .collect();
    assert_eq!(discover(&bytes, &others), Err(Absence::Missing));
}

/// Every release words the warnings as 1.4 does, at its own positions.
fn original(name: &str, row: usize) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let store = crate::executable::game_data::extract(&image, Default::default()).unwrap();
    let found = store.get(MULTIPLAYER_WARNINGS).unwrap();

    let reference = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let reference = RawPe::parse(&reference).unwrap();
    let expected: Vec<_> = KNOWN[0]
        .1
        .iter()
        .map(|&address| ntbs(&reference, address).unwrap())
        .collect();
    let named: Vec<_> = found
        .differences
        .iter()
        .chain([&found.title, &found.late_command])
        .cloned()
        .collect();
    assert_eq!(named, expected, "{name}");

    let raw = RawPe::parse(&bytes).unwrap();
    let positions: Vec<_> = locate::<9>(&raw, FIELDS, ANCHORS, None)
        .unwrap()
        .iter()
        .map(|field| single(field).unwrap())
        .collect();
    assert_eq!(positions, KNOWN[row].1, "{name} found by its code alone");
}

#[test]
#[ignore = "requires supplied 1.0, 1.4 executables"]
fn original_v10_multiplayer_warnings_match_v14() {
    original("EXE_10", 2);
}
#[test]
#[ignore = "requires supplied 1.2, 1.4 executables"]
fn original_v12_multiplayer_warnings_match_v14() {
    original("EXE_12", 3);
}
#[test]
#[ignore = "requires supplied 1.3, 1.4 executables"]
fn original_v13_multiplayer_warnings_match_v14() {
    original("EXE_13", 1);
}
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_multiplayer_warnings_match_native_strings() {
    original("EXE", 0);
}

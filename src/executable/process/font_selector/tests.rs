use super::*;
use crate::{
    executable::process,
    game_data::process::{FONT_SELECTOR, STARTUP},
    pe::PeImage,
};

fn fixture(moved: bool, duplicate: bool) -> (Vec<u8>, Vec<Anchor>, Vec<ProcessBinding>) {
    let (mut bytes, anchors, fields) = process::tests::fixture_fields(moved, duplicate, FIELDS);
    // Invented payloads, with independent writable source positions. Values
    // deliberately differ from both one another and the original startup data.
    let data_offset = bytes.len() - 64;
    bytes.resize(data_offset + 0x10000, 0);
    let at = 0x178 + 40 + 16;
    bytes[at..at + 4].copy_from_slice(&0x10000u32.to_le_bytes());
    for (binding, value) in fields.iter().zip([71u32, 19, 43]) {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(binding.native, 4)
            .unwrap()
            .0;
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    (bytes, anchors, fields)
}

#[test]
fn independent_moved_fields_keep_values_without_section_copies() {
    let (bytes, anchors, _) = fixture(false, false);
    let (moved, _, _) = fixture(true, false);
    let expected = FontSelector {
        cached: 71,
        pending: [19, 43],
    };
    assert_eq!(
        discover(&RawPe::parse(&bytes).unwrap(), &anchors).unwrap(),
        expected
    );
    assert_eq!(
        discover(&RawPe::parse(&moved).unwrap(), &anchors).unwrap(),
        expected
    );
}

#[test]
fn ambiguous_missing_and_aliased_fields_are_unavailable() {
    let (duplicate, anchors, _) = fixture(false, true);
    assert_eq!(
        discover(&RawPe::parse(&duplicate).unwrap(), &anchors),
        Err(Absence::Ambiguous)
    );
    let (mut bytes, anchors, fields) = fixture(false, false);
    let target = fields[0].native.0;
    for anchor in &anchors {
        let at = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(anchor.operand), 4)
            .unwrap()
            .0;
        bytes[at..at + 4].copy_from_slice(&target.to_le_bytes());
    }
    assert_eq!(
        discover(&RawPe::parse(&bytes).unwrap(), &anchors),
        Err(Absence::Malformed)
    );
    bytes[0x400] ^= 1;
    assert_eq!(
        discover(&RawPe::parse(&bytes).unwrap(), &anchors),
        Err(Absence::Missing)
    );
}

#[test]
fn named_startup_outlives_executable_and_keeps_owner_lifetime() {
    let bytes = crate::process_runtime::synthetic_loader();
    let store = process_store(&bytes);
    drop(bytes);
    let (handle, mut activity) =
        crate::process_runtime::startup_from_data(&store, "-debugstuff").unwrap();
    let alias = handle.clone();
    handle.set_performance8b26cc(37).unwrap();
    assert_eq!(alias.performance8b26cc().unwrap(), 37);
    assert!(activity.take_frontend_startup().is_ok());
    assert!(activity.take_frontend_startup().is_err());
    assert!(store.get(STARTUP).is_ok());
    let before = store.capabilities().snapshot();
    for _ in 0..3 {
        assert_eq!(
            store.get(FONT_SELECTOR).unwrap_err().reason,
            Absence::Missing
        );
    }
    assert_eq!(store.capabilities().snapshot(), before);
    assert_eq!(
        before
            .iter()
            .filter(|row| row.feature == "Process startup" && row.degraded())
            .count(),
        1
    );
    assert_eq!(
        before
            .iter()
            .filter(|row| row.feature == "Font selector")
            .count(),
        1
    );
    assert!(store.require_city("unrelated_city").is_ok());
}

fn process_store(bytes: &[u8]) -> crate::game_data::GameDataStore {
    crate::executable::game_data::extract(&PeImage::parse(bytes).unwrap(), Default::default())
        .unwrap()
}

fn original(name: &str, positions: [u32; 3]) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let native = crate::process_image::Cells::process_allocation(&bytes).unwrap();
    let expected = FontSelector {
        cached: native.word(positions[0]).unwrap(),
        pending: [
            native.word(positions[1]).unwrap(),
            native.word(positions[2]).unwrap(),
        ],
    };
    assert_eq!(extract(&raw).unwrap(), expected);
    assert_eq!(discover(&raw, ANCHORS).unwrap(), expected);
    // Changing an unused DOS-header byte defeats only the whole-file fast
    // path. The normal extractor must still locate the supplied native fields.
    let mut unknown = bytes.clone();
    unknown[0x40] ^= 1;
    assert_eq!(extract(&RawPe::parse(&unknown).unwrap()).unwrap(), expected);
    let store = process_store(&bytes);
    assert_eq!(store.get(FONT_SELECTOR).unwrap(), &expected);
    assert_eq!(
        store.get(STARTUP).unwrap(),
        &process::startup_loader(&raw).unwrap()
    );
    assert!(crate::process_runtime::startup_from_data(&store, "").is_ok());
}

#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_named_process_and_font() {
    original("EXE", [0x6aad08, 0x6aad00, 0x6aad0c]);
}
#[test]
#[ignore = "requires supplied 1.3 executable"]
fn original_v13_named_process_and_font() {
    original("EXE_13", [0x6a82f8, 0x6a82f0, 0x6a82fc]);
}
#[test]
#[ignore = "requires supplied 1.2 executable"]
fn original_v12_named_process_and_font() {
    original("EXE_12", [0x69a560, 0x69a558, 0x69a564]);
}
#[test]
#[ignore = "requires supplied 1.0 executable"]
fn original_v10_named_process_and_font() {
    original("EXE_10", [0x695598, 0x695590, 0x69559c]);
}

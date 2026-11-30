use super::*;
use crate::executable::process;
fn fixture(
    moved: bool,
    duplicate: bool,
) -> (Vec<u8>, Vec<Anchor>, Vec<super::super::ProcessBinding>) {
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
            let string = format!("demo/field-{index}.resource\0");
            bytes[offset..offset + string.len()].copy_from_slice(string.as_bytes());
        }
    }
    // The shared startup fixture uses two intersecting references per role.
    // Alternatives need each authored context to identify its role on its own.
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
    (bytes, anchors, fields)
}
#[test]
fn moved_strings_are_named_and_stop_at_each_actual_terminator() {
    let (bytes, anchors, _) = fixture(false, false);
    let (moved, _, _) = fixture(true, false);
    let expected = discover(&RawPe::parse(&bytes).unwrap(), &anchors).unwrap();
    let actual = discover(&RawPe::parse(&moved).unwrap(), &anchors).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(actual.collections[0], b"demo/field-0.resource");
    assert_eq!(actual.table_stems[5], b"demo/field-9.resource");
}
#[test]
fn duplicate_sources_are_ambiguous_and_unterminated_paths_are_malformed() {
    let (bytes, anchors, _) = fixture(false, true);
    assert_eq!(
        discover(&RawPe::parse(&bytes).unwrap(), &anchors),
        Err(Absence::Ambiguous)
    );
    let (mut bytes, anchors, fields) = fixture(false, false);
    let offset = RawPe::parse(&bytes)
        .unwrap()
        .file_offset(fields[0].native, 260)
        .unwrap()
        .0;
    bytes[offset..offset + 260].fill(b'Q');
    assert_eq!(
        discover(&RawPe::parse(&bytes).unwrap(), &anchors),
        Err(Absence::Malformed)
    );
    for anchor in anchors.iter().filter(|anchor| anchor.root == 0) {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(anchor.operand), 4)
            .unwrap()
            .0;
        bytes[offset..offset + 4].fill(0);
    }
    assert_eq!(
        discover(&RawPe::parse(&bytes).unwrap(), &anchors),
        Err(Absence::Missing)
    );
}
fn original(name: &str, positions: &[u32]) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let native = positions[..10]
        .iter()
        .map(|&address| {
            let bytes = raw.at(UserVa(address), 260).unwrap();
            bytes[..bytes.iter().position(|&b| b == 0).unwrap()].to_vec()
        })
        .collect::<Vec<_>>();
    let expected = FontPaths {
        collections: [native[0].clone(), native[1].clone(), native[2].clone()],
        language_format: native[3].clone(),
        table_stems: std::array::from_fn(|i| native[4 + i].clone()),
    };
    assert_eq!(extract(&raw).unwrap(), expected);
    assert_eq!(discover(&raw, ANCHORS).unwrap(), expected);
    let mut stripped = bytes.clone();
    let pe = u32::from_le_bytes(stripped[0x3c..0x40].try_into().unwrap()) as usize;
    stripped[pe + 22] |= 1;
    let directory = pe + 24 + 96 + 5 * 8;
    stripped[directory..directory + 8].fill(0);
    assert_eq!(
        extract(&RawPe::parse(&stripped).unwrap()).unwrap(),
        expected
    );
    let mut unknown = bytes.clone();
    unknown[0x40] ^= 1;
    assert_eq!(extract(&RawPe::parse(&unknown).unwrap()).unwrap(), expected);
    let store = crate::executable::game_data::extract(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
        Default::default(),
    )
    .unwrap();
    assert_eq!(store.get(FONT_PATHS).unwrap(), &expected);
    let bytes = raw.at(UserVa(positions[10]), 260).unwrap();
    let expected = &bytes[..bytes.iter().position(|&b| b == 0).unwrap()];
    assert_eq!(store.get(BOARD_FONT_PATH).unwrap().format, expected);
    assert_eq!(
        ntbs(
            &raw,
            single(&locate::<11>(&raw, FIELDS, ANCHORS, None).unwrap()[10]).unwrap()
        )
        .unwrap(),
        expected
    );
    // Every release names the board font exactly as 1.4 does.
    let reference = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let reference = ntbs(&RawPe::parse(&reference).unwrap(), KNOWN[0].1[10]).unwrap();
    assert_eq!(expected, reference);
}
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_font_paths_match_native_strings_and_forced_discovery() {
    original("EXE", &KNOWN[0].1);
}
#[test]
#[ignore = "requires supplied 1.3 executable"]
fn original_v13_font_paths_match_native_strings_and_forced_discovery() {
    original("EXE_13", &KNOWN[1].1);
}

#[test]
#[ignore = "requires supplied 1.0 executable"]
fn original_v10_font_paths_match_native_strings_and_forced_discovery() {
    original("EXE_10", &KNOWN[2].1);
}
#[test]
#[ignore = "requires supplied 1.2 executable"]
fn original_v12_font_paths_match_native_strings_and_forced_discovery() {
    original("EXE_12", &KNOWN[3].1);
}

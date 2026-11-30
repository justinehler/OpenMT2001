use super::*;
use crate::executable::{process, schema::UserVa};

const COLORS: [u32; 4] = [0x1011_1213, 0x2021_2223, 0x3031_3233, 0x4041_4243];

fn fixture(moved: bool) -> (Vec<u8>, Vec<Anchor>) {
    let (mut bytes, mut anchors, fields) = process::tests::fixture_fields(moved, false, FIELDS);
    let data_offset = bytes.len() - 64;
    bytes.resize(data_offset + 0x30000, 0);
    bytes[0x178 + 40 + 16..0x178 + 40 + 20].copy_from_slice(&0x30000u32.to_le_bytes());
    for (index, binding) in fields.iter().enumerate() {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(binding.native.0), 1)
            .unwrap()
            .0;
        let value = if index == 2 {
            COLORS.iter().flat_map(|word| word.to_le_bytes()).collect()
        } else {
            format!("authored value {index}\0").into_bytes()
        };
        bytes[offset..offset + value.len()].copy_from_slice(&value);
    }
    // Alternatives need each authored context to identify its role on its own.
    for anchor in &anchors {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(anchor.operand - process::PREFIX), process::WINDOW)
            .unwrap()
            .0;
        bytes[offset + 4] = 0x10 + anchor.root as u8;
    }
    let raw = RawPe::parse(&bytes).unwrap();
    let mut references: Vec<_> = raw.relocations().iter().map(|r| r.address.0).collect();
    references.sort_unstable();
    for anchor in &mut anchors {
        anchor.digest = process::context(&raw, &references, anchor.operand).unwrap();
    }
    (bytes, anchors)
}

fn discover(bytes: &[u8], anchors: &[Anchor]) -> Result<(TextLiterals, ImageCollection), Absence> {
    let raw = RawPe::parse(bytes).unwrap();
    let fields = locate::<4>(&raw, FIELDS, anchors, None)?;
    Ok((
        text_literals(&raw, &fields)?,
        image_collection(&raw, &fields)?,
    ))
}

#[test]
fn moved_literals_and_collection_name_are_read_where_the_code_points() {
    let (bytes, anchors) = fixture(false);
    let (moved, _) = fixture(true);
    let (text, images) = discover(&moved, &anchors).unwrap();
    assert_eq!(
        (text.clone(), images.clone()),
        discover(&bytes, &anchors).unwrap()
    );
    assert_eq!(text.version, b"authored value 0");
    assert_eq!(text.space, b"authored value 1");
    assert_eq!(text.colors, COLORS);
    assert_eq!(images.path, b"authored value 3");
}

#[test]
fn a_file_without_the_references_has_no_literals() {
    let (mut bytes, anchors) = fixture(false);
    for anchor in &anchors {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(anchor.operand), 4)
            .unwrap()
            .0;
        bytes[offset..offset + 4].fill(0);
    }
    assert_eq!(discover(&bytes, &anchors), Err(Absence::Missing));
}

#[test]
fn an_unreadable_version_label_keeps_the_rest_of_the_item() {
    let (bytes, anchors) = fixture(false);
    let raw = RawPe::parse(&bytes).unwrap();
    let mut fields = locate::<4>(&raw, FIELDS, &anchors, None).unwrap();
    fields[0].clear();
    let text = text_literals(&raw, &fields).unwrap();
    assert!(text.version.is_empty());
    assert_eq!(text.space, b"authored value 1");
    assert_eq!(text.colors, COLORS);
}

/// Each supplied version resolves to its own strings at its reviewed positions,
/// both by identity and by the code contexts alone.
fn original(name: &str, positions: [u32; 4]) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let terminated = |address| {
        let bytes = raw.at(UserVa(address), 260).unwrap();
        bytes[..bytes.iter().position(|&b| b == 0).unwrap()].to_vec()
    };
    let words = raw.at(UserVa(positions[2]), 16).unwrap();
    let expected = (
        TextLiterals {
            version: terminated(positions[0]),
            space: terminated(positions[1]),
            colors: std::array::from_fn(|i| {
                u32::from_le_bytes(words[i * 4..i * 4 + 4].try_into().unwrap())
            }),
        },
        ImageCollection {
            path: terminated(positions[3]),
        },
    );
    assert_eq!(discover(&bytes, ANCHORS).unwrap(), expected);
    let store = crate::executable::game_data::extract(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
        Default::default(),
    )
    .unwrap();
    assert_eq!(store.get(TEXT_LITERALS).unwrap(), &expected.0);
    assert_eq!(store.get(IMAGE_COLLECTION).unwrap(), &expected.1);
    // The same product on every version, as read from the 1.4 file.
    let latest = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let latest = discover(&latest, ANCHORS).unwrap();
    assert_eq!(expected, latest);
}
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_interface_literals() {
    original("EXE", KNOWN[0].1);
}
#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_v13_interface_literals() {
    original("EXE_13", KNOWN[1].1);
}
#[test]
#[ignore = "requires supplied 1.0 and 1.4 executables"]
fn original_v10_interface_literals() {
    original("EXE_10", KNOWN[2].1);
}
#[test]
#[ignore = "requires supplied 1.2 and 1.4 executables"]
fn original_v12_interface_literals() {
    original("EXE_12", KNOWN[3].1);
}

use super::*;
use crate::executable::process;

/// Authored lines and curves behind moved references.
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
        let value = if index < 4 {
            format!("authored line {index}\0").into_bytes()
        } else {
            (0..256).map(|i| (i * 3 + index) as u8).collect()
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

type Found = (
    Result<MapTransferNotices, Absence>,
    Result<FireworkFades, Absence>,
);
fn discover(bytes: &[u8], anchors: &[Anchor]) -> Found {
    let raw = RawPe::parse(bytes).unwrap();
    let fields = locate::<6>(&raw, FIELDS, anchors, None).unwrap();
    (notices(&raw, &fields), fades(&raw, &fields))
}

#[test]
fn moved_lines_and_curves_are_read_where_the_code_points() {
    let (bytes, anchors) = fixture(false);
    let (moved, _) = fixture(true);
    let (lines, curves) = discover(&moved, &anchors);
    assert_eq!((lines.clone(), curves.clone()), discover(&bytes, &anchors));
    let lines = lines.unwrap();
    assert_eq!(lines.downloading, b"authored line 0");
    assert_eq!(lines.write_failed, b"authored line 3");
    let curves = curves.unwrap().tables;
    assert!((0..256).all(|i| curves[0][256 + i] == (i * 3 + 4) as u8));
    assert!((0..256).all(|i| curves[1][256 + i] == (i * 3 + 5) as u8));
}

#[test]
fn a_copy_without_the_line_references_still_has_the_curves() {
    let (mut bytes, anchors) = fixture(false);
    for anchor in anchors.iter().filter(|anchor| anchor.root < 4) {
        let offset = RawPe::parse(&bytes)
            .unwrap()
            .file_offset(UserVa(anchor.operand), 4)
            .unwrap()
            .0;
        bytes[offset..offset + 4].fill(0);
    }
    let (lines, curves) = discover(&bytes, &anchors);
    assert_eq!(lines, Err(Absence::Missing));
    assert!(curves.is_ok());
}

/// Each supplied version resolves at its reviewed positions, both by identity
/// and by the code contexts alone; only 1.4 carries the transfer lines.
fn original(name: &str, positions: [u32; 6]) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let latest = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let latest = RawPe::parse(&latest).unwrap();
    let curve = |raw: &RawPe<'_>, at: u32| -> [u8; 512] {
        raw.at(UserVa(at - LEAD), 512).unwrap().try_into().unwrap()
    };
    let curves = FireworkFades {
        tables: [curve(&raw, positions[4]), curve(&raw, positions[5])],
    };
    // The curves themselves are those of 1.4; what precedes the first is the
    // version's own.
    for (table, at) in curves.tables.iter().zip([FIELDS[4].0, FIELDS[5].0]) {
        assert!(table[256..] == curve(&latest, at)[256..]);
    }
    let terminated = |address| {
        let bytes = raw.at(UserVa(address), 260).unwrap();
        bytes[..bytes.iter().position(|&b| b == 0).unwrap()].to_vec()
    };
    let lines = if positions[0] == 0 {
        Err(Absence::Missing)
    } else {
        Ok(MapTransferNotices {
            downloading: terminated(positions[0]),
            overwrite: terminated(positions[1]),
            missing: terminated(positions[2]),
            write_failed: terminated(positions[3]),
        })
    };
    let anchored = locate::<6>(&raw, FIELDS, ANCHORS, None).unwrap();
    assert!(notices(&raw, &anchored) == lines);
    assert!(fades(&raw, &anchored).as_ref() == Ok(&curves));
    let store = crate::executable::game_data::extract(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
        Default::default(),
    )
    .unwrap();
    assert!(store.get(FIREWORK_FADES).unwrap() == &curves);
    assert!(
        store
            .get(MAP_TRANSFER_NOTICES)
            .cloned()
            .map_err(|error| error.reason)
            == lines
    );
}
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_front_effects() {
    original("EXE", KNOWN[0].1);
}
#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_v13_front_effects() {
    original("EXE_13", KNOWN[1].1);
}
#[test]
#[ignore = "requires supplied 1.0 and 1.4 executables"]
fn original_v10_front_effects() {
    original("EXE_10", KNOWN[2].1);
}
#[test]
#[ignore = "requires supplied 1.2 and 1.4 executables"]
fn original_v12_front_effects() {
    original("EXE_12", KNOWN[3].1);
}

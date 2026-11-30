use super::*;
use crate::executable::model_references::tests::{CODE, Fixture};

/// Invented captions, in the order of the captioned kinds.
const AUTHORED: [&str; 5] = [
    "Paper lantern",
    "Quiet harbour",
    "Copper kettle shed",
    "Willow",
    "Tin whistle",
];

fn address(file: usize) -> u32 {
    CODE + (file - 0x200) as u32
}

fn put(f: &mut Fixture, file: usize, value: u32) {
    f.bytes[file..file + 4].copy_from_slice(&value.to_le_bytes());
}

/// An authored switch with its own registers, table and strings. Kinds that
/// carry no caption share one empty case.
fn caption_code(f: &mut Fixture, base: usize, captions: [&str; 5]) {
    let table = 0x11200 + base;
    // mov dx, [ebx + 0x28]; dec edx; cmp edx, 11; ja; jmp [edx * 4 + table]
    f.emit(&[0x66, 0x8b, 0x53, 0x28, 0x4a, 0x83, 0xfa, 11]);
    f.emit(&[0x0f, 0x87, 0x40, 1, 0, 0]); // ja
    f.emit(&[0xff, 0x24, 0x95]); // jmp [edx * 4 + table]
    f.emit(&address(table).to_le_bytes());
    let empty = address(f.cursor);
    f.emit(&[0xc3]);
    for kind in 0..CASES {
        put(f, table + kind * 4, empty);
    }
    for (row, (kind, caption)) in DescriptorCaptions::KINDS
        .into_iter()
        .zip(captions)
        .enumerate()
    {
        let string = table + 0x100 + row * 0x40;
        f.bytes[string..string + caption.len()].copy_from_slice(caption.as_bytes());
        put(f, table + (usize::from(kind) - 1) * 4, address(f.cursor));
        f.emit(&[0x68]); // push string
        f.emit(&address(string).to_le_bytes());
        f.emit(&[0x56]); // push esi
        f.call(CODE + 0xff00);
        f.emit(&[0x83, 0xc4, 8, 0xc3]); // add esp, 8; ret
    }
}

fn located(f: &Fixture) -> Result<DescriptorCaptions, Absence> {
    locate(&RawPe::parse(&f.bytes).unwrap())
}

fn owned(captions: [&str; 5]) -> [Vec<u8>; 5] {
    captions.map(|caption| caption.as_bytes().to_vec())
}

#[test]
fn moved_switch_yields_its_own_captions_by_kind() {
    for shift in [0, 0x1000] {
        let mut f = Fixture::new();
        f.cursor += shift;
        caption_code(&mut f, shift, AUTHORED);
        let captions = located(&f).unwrap();
        assert_eq!(captions.rows, owned(AUTHORED));
        assert_eq!(captions.get(6), Some(AUTHORED[2].as_bytes()));
        assert_eq!(captions.get(1), None);
        assert_eq!(captions.get(7), None);
    }
}

#[test]
fn missing_competing_and_unusable_captions_are_refused() {
    assert_eq!(located(&Fixture::new()).unwrap_err(), Absence::Missing);
    let mut two = Fixture::new();
    caption_code(&mut two, 0, AUTHORED);
    let mut other = AUTHORED;
    other.reverse();
    caption_code(&mut two, 0x1000, other);
    assert_eq!(located(&two).unwrap_err(), Absence::Ambiguous);
    for unusable in ["", "Paper %s", "Paper\tlantern"] {
        let mut captions = AUTHORED;
        captions[3] = unusable;
        let mut f = Fixture::new();
        caption_code(&mut f, 0, captions);
        assert_eq!(located(&f).unwrap_err(), Absence::Missing, "{unusable:?}");
    }
}

#[test]
fn unlocated_captions_leave_the_item_unavailable() {
    let mut builder = StoreBuilder::new(crate::executable::notice::Report::default());
    register(&RawPe::parse(&Fixture::new().bytes).unwrap(), &mut builder).unwrap();
    assert!(builder.finish().unwrap().get(DESCRIPTOR_CAPTIONS).is_err());
}

#[test]
#[ignore = "requires supplied executable versions"]
fn original_captions_equal_each_builds_own_strings() {
    // File offsets of the five captioned cases' string pushes.
    for (key, cases) in [
        ("EXE_10", [0x3d725, 0x3d76e, 0x3d786, 0x3d79e, 0x3d7b6]),
        ("EXE_12", [0x3ddd5, 0x3de1e, 0x3de36, 0x3de4e, 0x3de66]),
        ("EXE_13", [0x3e0b5, 0x3e0fe, 0x3e116, 0x3e12e, 0x3e146]),
        ("EXE", [0x3e155, 0x3e19e, 0x3e1b6, 0x3e1ce, 0x3e1e6]),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let mut builder = StoreBuilder::new(crate::executable::notice::Report::default());
        register(&raw, &mut builder).unwrap();
        let store = builder.finish().unwrap();
        let captions = store.get(DESCRIPTOR_CAPTIONS).unwrap();
        for (row, case) in captions.rows.iter().zip(cases) {
            let string = word(&bytes, case + 1).unwrap();
            let own = raw.at(UserVa(string), row.len() + 1).unwrap();
            assert!(
                !row.is_empty() && own[row.len()] == 0 && own[..row.len()] == row[..],
                "build {key}, case {case:#x}"
            );
        }
    }
}

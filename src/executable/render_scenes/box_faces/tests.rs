use super::*;
use crate::executable::model_references::tests::{CODE, Fixture};

/// Invented rows: a closed surface over eight corners, in no particular order.
const AUTHORED: [[usize; 4]; 6] = [
    [6, 1, 4, 3],
    [0, 7, 2, 5],
    [1, 6, 0, 7],
    [4, 3, 5, 2],
    [6, 4, 2, 0],
    [3, 1, 7, 5],
];

/// An authored loop, one instruction at a time, in registers of its own.
fn authored_loop(f: &mut Fixture, table: u32) {
    f.emit(&[0xbe]); // mov esi, table
    f.emit(&table.to_le_bytes());
    f.emit(&[0xc7, 0x45, 0xf0]); // mov dword [ebp-16], 0
    f.emit(&0u32.to_le_bytes());
    f.emit(&[0x8b, 0x0e]); // mov ecx, [esi]
    f.emit(&[0xc1, 0xe1, 4]); // shl ecx, 4
    f.emit(&[0x03, 0xca]); // add ecx, edx
    f.emit(&[0x90; 40]);
    f.emit(&[0x83, 0xc6, 16]); // add esi, 16
    f.emit(&[0x43]); // inc ebx
    f.emit(&[0x83, 0xfb, 6]); // cmp ebx, 6
    f.emit(&[0xc3]); // ret
}

fn fixture(shift: usize, rows: [[usize; 4]; 6]) -> Fixture {
    let mut f = Fixture::new();
    f.cursor += shift;
    for (i, corner) in rows.into_iter().flatten().enumerate() {
        let at = 0x11200 + shift + i * 4;
        f.bytes[at..at + 4].copy_from_slice(&(corner as u32).to_le_bytes());
    }
    authored_loop(&mut f, CODE + 0x11000 + shift as u32);
    f
}

fn located(f: &Fixture) -> Result<PickingBoxFaces, Absence> {
    locate(&RawPe::parse(&f.bytes).unwrap())
}

#[test]
fn moved_face_table_keeps_its_source_rows() {
    for shift in [0, 0x1000] {
        let faces = located(&fixture(shift, AUTHORED)).unwrap();
        assert_eq!(faces.rows(), &AUTHORED);
    }
}

#[test]
fn missing_competing_and_open_tables_are_refused() {
    assert_eq!(located(&Fixture::new()).unwrap_err(), Absence::Missing);
    let mut two = fixture(0, AUTHORED);
    authored_loop(&mut two, CODE + 0x12000);
    assert_eq!(located(&two).unwrap_err(), Absence::Ambiguous);
    for (face, corner, value) in [(0, 0, 8), (1, 1, 0), (2, 0, 2)] {
        let mut rows = AUTHORED;
        rows[face][corner] = value;
        assert_eq!(
            located(&fixture(0, rows)).unwrap_err(),
            Absence::Malformed,
            "face {face}, corner {corner}"
        );
    }
}

#[test]
#[ignore = "requires supplied executable versions"]
fn original_face_tables_equal_each_builds_own_fields() {
    for (key, table) in [
        ("EXE_10", 0x146fcc),
        ("EXE_12", 0x14bf7c),
        ("EXE_13", 0x159d0c),
        ("EXE", 0x15c724),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let faces = locate(&RawPe::parse(&bytes).unwrap()).unwrap();
        for (i, corner) in faces.rows().iter().flatten().enumerate() {
            assert!(
                *corner as u32 == word(&bytes, table + i * 4).unwrap(),
                "build {key}, entry {i}"
            );
        }
    }
}

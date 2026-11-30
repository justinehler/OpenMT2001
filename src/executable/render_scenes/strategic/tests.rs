use super::*;
use crate::executable::model_references::tests::{CODE, Fixture, HANDLES};
fn absolute(f: &mut Fixture, op: u8, modrm: u8, address: u32) {
    f.emit(&[op, modrm]);
    f.emit(&address.to_le_bytes());
}
fn fixture(shift: usize) -> (Fixture, StrategicGeometry) {
    let mut f = Fixture::new();
    f.cursor += shift;
    let base = 0x722000 + shift as u32;
    let expected = StrategicGeometry {
        positions: [[-7., 3., -9.], [8., 3., -9.], [8., 3., 10.], [-7., 3., 10.]],
        uvs: [[0.13, 0.27], [0.83, 0.21], [0.71, 0.93], [0.17, 0.87]],
        scale: 1.75,
        translation: [37.25, -12.5],
    };
    let mut values = expected
        .positions
        .into_iter()
        .flatten()
        .chain(expected.uvs.into_iter().flatten())
        .chain([
            expected.scale,
            expected.translation[0],
            expected.translation[1],
        ]);
    for row in 0..23 {
        let value = values.next().unwrap();
        let at = 0x11200 + shift + row * 4;
        f.bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for arg in [base + 80, base + 48, base + 48, base] {
        f.emit(&[0x68]);
        f.emit(&arg.to_le_bytes());
    }
    f.emit(&[0x6a, 4, 0x6a, 11]);
    f.call(CODE + 0xfd80);
    f.emit(&[0x89, 0x35]);
    f.emit(&(HANDLES + 0x100).to_le_bytes());
    f.emit(&[0xc7, 0x05]);
    f.emit(&(HANDLES + 0x10c).to_le_bytes());
    f.emit(&19u32.to_le_bytes());
    f.emit(&[0x5e, 0xc3]);
    let state = HANDLES + 0x200;
    absolute(&mut f, 0xd9, 5, state);
    absolute(&mut f, 0xd8, 13, base + 80);
    f.emit(&[0x68]);
    f.emit(&HANDLES.to_le_bytes());
    f.emit(&[0xb9]);
    f.emit(&(state - 28).to_le_bytes());
    absolute(&mut f, 0xd9, 29, state);
    for delta in [4, 8] {
        absolute(&mut f, 0xd9, 5, state + delta);
        absolute(&mut f, 0xd8, 13, base + 80);
        absolute(&mut f, 0xd9, 29, state + delta);
    }
    for (delta, source) in [(24, base + 84), (16, base + 88)] {
        absolute(&mut f, 0xd9, 5, state - delta);
        absolute(&mut f, 0xd8, 37, source);
        absolute(&mut f, 0xd9, 29, state - delta);
    }
    f.emit(&[0xc3]);
    (f, expected)
}
#[test]
fn moved_strategic_geometry_preserves_source_coordinates_and_transform() {
    for shift in [0, 0x1000] {
        let (f, expected) = fixture(shift);
        assert_eq!(
            geometry(&RawPe::parse(&f.bytes).unwrap()).unwrap(),
            expected
        );
    }
}
#[test]
fn competing_strategic_geometry_is_ambiguous() {
    let (mut f, _) = fixture(0);
    let (other, _) = fixture(0x1000);
    f.bytes[0x1200..other.cursor].copy_from_slice(&other.bytes[0x1200..other.cursor]);
    f.bytes[0x12200..0x12260].copy_from_slice(&other.bytes[0x12200..0x12260]);
    assert_eq!(
        geometry(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
        Absence::Ambiguous
    );
}
#[test]
#[ignore = "requires supplied executable versions"]
fn original_strategic_geometry_equals_each_builds_own_fields() {
    for (key, points, scale, x, z) in [
        ("EXE_10", 0x129a00, 0x11b568, 0x11b564, 0x11a094),
        ("EXE_12", 0x12aa20, 0x11c5b0, 0x11c5ac, 0x11b094),
        ("EXE_13", 0x137a50, 0x1245e8, 0x1245e4, 0x123094),
        ("EXE", 0x139a58, 0x126600, 0x1265fc, 0x125094),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let actual = geometry(&raw).unwrap();
        for row in 0..4 {
            for axis in 0..3 {
                assert!(
                    actual.positions[row][axis].to_bits()
                        == word(&bytes, points + row * 12 + axis * 4).unwrap(),
                    "build {key}, vertex {row}, axis {axis}"
                );
            }
            for axis in 0..2 {
                assert!(
                    actual.uvs[row][axis].to_bits()
                        == word(&bytes, points + 48 + row * 8 + axis * 4).unwrap(),
                    "build {key}, UV {row}, axis {axis}"
                );
            }
        }
        assert!(
            actual.scale.to_bits() == word(&bytes, scale).unwrap(),
            "build {key}, scale"
        );
        assert!(
            actual.translation[0].to_bits() == word(&bytes, x).unwrap(),
            "build {key}, X translation"
        );
        assert!(
            actual.translation[1].to_bits() == word(&bytes, z).unwrap(),
            "build {key}, Z translation"
        );
    }
}

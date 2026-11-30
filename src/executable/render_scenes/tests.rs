use super::*;
use crate::executable::model_references::tests::Fixture;

fn color_fixture(shift: usize) -> (Fixture, [u32; 10], [u32; 3]) {
    let mut f = Fixture::new();
    f.cursor += shift;
    let table = 0x722000 + shift as u32;
    let primary = std::array::from_fn(|i| 0xff000000 | ((31 + i as u32 * 17) << 8) | i as u32);
    for (row, color) in primary.into_iter().enumerate() {
        let at = 0x11200 + shift + row * 40;
        f.bytes[at..at + 4].copy_from_slice(&(300 + row as u32 * 7).to_le_bytes());
        f.bytes[at + 8..at + 12].copy_from_slice(&color.to_le_bytes());
        for (field, value) in [(12, 61 + row as u32 * 5), (16, 233 + row as u32 * 9)] {
            f.bytes[at + field..at + field + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    // Authored descriptor stride through LEA x5 and load scale 8.
    f.emit(&[0x8d, 0x0c, 0x9b, 0x8b, 0x34, 0xcd]);
    f.emit(&(table + 8).to_le_bytes());
    let states = [0x12345678u32, 0x91abcdef, 0x87654321];
    let palette = table + 0x400;
    for (row, color) in states.into_iter().enumerate() {
        let at = 0x11600 + shift + row * 4;
        f.bytes[at..at + 4].copy_from_slice(&color.to_le_bytes());
    }
    for row in [0, 2, 2, 1, 0, 1, 2] {
        f.emit(&[0x8b, 0x15]);
        f.emit(&(palette + row * 4).to_le_bytes());
        f.emit(&[0x89, 0x13]);
    }
    f.emit(&[0xc3]);
    (f, primary, states)
}
#[test]
fn moved_character_and_marker_palettes_keep_source_bits() {
    for shift in [0, 0x380] {
        let (f, primary, states) = color_fixture(shift);
        let raw = RawPe::parse(&f.bytes).unwrap();
        assert_eq!(colors::owners(&raw).unwrap().primary, primary);
        assert_eq!(colors::markers(&raw).unwrap().states, states);
    }
}
#[test]
fn unrelated_descriptor_or_sparse_colour_references_are_rejected() {
    let (mut f, _, _) = color_fixture(0);
    f.bytes[0x11200 + 8 + 3] = 0;
    assert_eq!(
        colors::owners(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
        Absence::Missing
    );
    f.bytes[0x20a..0x220].fill(0x90);
    assert_eq!(
        colors::markers(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
        Absence::Missing
    );
}
#[test]
#[ignore = "requires supplied executable versions"]
fn original_colours_equal_each_builds_own_words() {
    for (key, owner, marker) in [
        ("EXE_10", 0x131b88, 0x1236d0),
        ("EXE_12", 0x132a18, 0x1246b0),
        ("EXE_13", 0x13fa48, 0x1316b0),
        ("EXE", 0x141af0, 0x1336b0),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let primary = colors::owners(&raw).unwrap().primary;
        let states = colors::markers(&raw).unwrap().states;
        for (row, actual) in primary.into_iter().enumerate() {
            assert!(
                actual == word(&bytes, owner + row * 40).unwrap(),
                "build {key}, character colour {row}"
            );
        }
        for (row, actual) in states.into_iter().enumerate() {
            assert!(
                actual == word(&bytes, marker + row * 4).unwrap(),
                "build {key}, marker colour {row}"
            );
        }
    }
}

#[test]
fn moved_character_art_follows_each_record() {
    for shift in [0, 0x380] {
        let (f, _, _) = color_fixture(shift);
        let art = colors::art(&RawPe::parse(&f.bytes).unwrap()).unwrap();
        assert_eq!(art.badges, std::array::from_fn(|i| 61 + i as u32 * 5));
        assert_eq!(art.portraits, std::array::from_fn(|i| 233 + i as u32 * 9));
    }
}

/// Authored registers: ECX walks the curve and EDX counts it.
fn curve_setter(f: &mut Fixture, curve: u32) {
    f.emit(&[0xb9]);
    f.emit(&curve.to_le_bytes());
    f.emit(&[
        0x90, 0x90, 0xd9, 0x19, 0x42, 0x90, 0x83, 0xc1, 4, 0x83, 0xfa, 12, 0x7c, 0xf3, 0xc3,
    ]);
}

#[test]
fn moved_camera_setters_supply_adjacent_curves() {
    for shift in [0, 0x380] {
        let mut f = Fixture::new();
        f.cursor += shift;
        let curves = 0x722000 + shift as u32;
        let values: [u32; 24] = std::array::from_fn(|i| 0x4100_0000 + i as u32 * 0x3001);
        for (i, value) in values.iter().enumerate() {
            let at = 0x11200 + shift + i * 4;
            f.bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        curve_setter(&mut f, curves + 48);
        assert_eq!(
            camera::paths(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
            Absence::Missing
        );
        curve_setter(&mut f, curves);
        let paths = camera::paths(&RawPe::parse(&f.bytes).unwrap()).unwrap();
        assert_eq!(paths.position[..], values[..12]);
        assert_eq!(paths.lookat[..], values[12..]);
        curve_setter(&mut f, curves + 96);
        assert_eq!(
            camera::paths(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
            Absence::Ambiguous
        );
    }
}

#[test]
#[ignore = "requires supplied executable versions"]
fn original_character_art_and_camera_curves_equal_each_builds_own_words() {
    for (key, owner, curves) in [
        ("EXE_10", 0x131b88, 0x1419b0),
        ("EXE_12", 0x132a18, 0x1428a8),
        ("EXE_13", 0x13fa48, 0x14fbe8),
        ("EXE", 0x141af0, 0x151dc8),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let art = colors::art(&raw).unwrap();
        for row in 0..10 {
            assert!(
                art.badges[row] == word(&bytes, owner + row * 40 + 4).unwrap(),
                "build {key}, badge {row}"
            );
            assert!(
                art.portraits[row] == word(&bytes, owner + row * 40 + 8).unwrap(),
                "build {key}, portrait {row}"
            );
        }
        let paths = camera::paths(&raw).unwrap();
        for (i, value) in paths.position.iter().chain(&paths.lookat).enumerate() {
            assert!(
                *value == word(&bytes, curves + i * 4).unwrap(),
                "build {key}, curve word {i}"
            );
        }
    }
}

#[test]
fn module_picking_faces_close_a_box() {
    use crate::game_data::presentation::PickingBoxFaces;
    assert!(PickingBoxFaces::new(crate::gameplay_values::render::PICKING_BOX_FACES).is_some());
}

#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_picking_faces_equal_the_supplied_executable() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let faces = crate::gameplay_values::render::PICKING_BOX_FACES;
    for (i, corner) in faces.as_flattened().iter().enumerate() {
        assert!(
            *corner as u32 == word(&bytes, 0x15c724 + i * 4).unwrap(),
            "entry {i}"
        );
    }
}

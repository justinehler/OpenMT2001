use super::*;
use crate::executable::model_references::tests::Fixture;

fn art_fixture(shift: usize) -> Fixture {
    let mut f = Fixture::new();
    f.cursor += shift;
    let table = 0x722000 + shift as u32;
    for row in 0..10 {
        let at = 0x11200 + shift + row * 40;
        let color = 0xff000000 | ((31 + row as u32 * 17) << 8) | row as u32;
        for (field, value) in [
            (0, 300 + row as u32 * 7),
            (8, color),
            (12, 61 + row as u32 * 5),
            (16, 233 + row as u32 * 9),
        ] {
            f.bytes[at + field..at + field + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    // Authored descriptor stride through LEA x5 and load scale 8.
    f.emit(&[0x8d, 0x0c, 0x9b, 0x8b, 0x34, 0xcd]);
    f.emit(&(table + 8).to_le_bytes());
    f.emit(&[0xc3]);
    f
}
#[test]
fn moved_character_art_follows_each_record() {
    for shift in [0, 0x380] {
        let f = art_fixture(shift);
        let art = colors::art(&RawPe::parse(&f.bytes).unwrap()).unwrap();
        assert_eq!(art.badges, std::array::from_fn(|i| 61 + i as u32 * 5));
        assert_eq!(art.portraits, std::array::from_fn(|i| 233 + i as u32 * 9));
    }
}
#[test]
fn unrelated_descriptor_references_are_rejected() {
    let mut f = art_fixture(0);
    f.bytes[0x11200 + 8 + 3] = 0;
    assert_eq!(
        colors::art(&RawPe::parse(&f.bytes).unwrap()).unwrap_err(),
        Absence::Missing
    );
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_character_colours_equal_the_supplied_executable() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let primary = crate::gameplay_values::render::OWNER_COLORS.primary;
    for (row, color) in primary.into_iter().enumerate() {
        assert!(
            color == word(&bytes, 0x141af0 + row * 40).unwrap(),
            "character colour {row}"
        );
    }
    let states = crate::gameplay_values::render::MARKER_COLORS.states;
    for (row, color) in states.into_iter().enumerate() {
        assert!(
            color == word(&bytes, 0x1336b0 + row * 4).unwrap(),
            "marker colour {row}"
        );
    }
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_strategic_geometry_equals_the_supplied_executable() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let own = |at| word(&bytes, at).unwrap();
    let geometry = crate::gameplay_values::render::STRATEGIC_GEOMETRY;
    // Four points and their texture coordinates are adjacent.
    let points = geometry.positions.as_flattened();
    for (i, value) in points.iter().chain(geometry.uvs.as_flattened()).enumerate() {
        assert!(value.to_bits() == own(0x139a58 + i * 4), "quad entry {i}");
    }
    assert!(geometry.scale.to_bits() == own(0x126600), "scale");
    assert!(
        geometry.translation[0].to_bits() == own(0x1265fc),
        "X shift"
    );
    assert!(
        geometry.translation[1].to_bits() == own(0x125094),
        "Z shift"
    );
}
#[test]
#[ignore = "requires supplied original 1.4 executable"]
fn module_strategic_selectors_equal_the_supplied_executable() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let selectors = crate::gameplay_values::render::STRATEGIC_SELECTORS;
    for (values, start) in [
        (&selectors.business_order[..], 0x13bdc4),
        (&selectors.commodity_order[..], 0x13c218),
        (&[selectors.business_count][..], 0x125c30),
        (&[selectors.commodity_count][..], 0x125c54),
        (&selectors.default_colors[..], 0x135920),
    ] {
        for (i, value) in values.iter().enumerate() {
            assert!(
                *value == word(&bytes, start + i * 4).unwrap(),
                "entry {i} at {start:#x}"
            );
        }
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

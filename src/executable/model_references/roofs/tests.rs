use super::*;
use crate::executable::{
    model_references::{discover, matches_family, routine, tests::Fixture},
    notice::Report,
};
use crate::game_data::Availability;

fn store(bytes: &[u8], report: Report) -> crate::game_data::GameDataStore {
    let raw = RawPe::parse(bytes).unwrap();
    let mut builder = StoreBuilder::new(report);
    extract(&raw, &mut builder).unwrap();
    builder.finish().unwrap()
}

#[test]
fn moved_roof_registration_supplies_all_named_rows() {
    let mut fixture = Fixture::new();
    fixture.family(Family::Roofs);
    let data = store(&fixture.bytes, Report::default());
    let models = data.get(ROOF_MODELS).unwrap();
    for (row, path) in models.paths.iter().enumerate() {
        assert_eq!(path, &format!("invented\\object_{row}.mesh"));
    }
    let image = crate::pe::PeImage::with_game_data(&fixture.bytes, &data).unwrap();
    assert!(std::ptr::eq(image.game_data().unwrap(), &data));
}

#[test]
fn duplicate_roof_registrations_are_ambiguous_and_report_once() {
    let mut fixture = Fixture::new();
    fixture.family(Family::Roofs);
    fixture.family(Family::Roofs);
    let report = Report::default();
    let data = store(&fixture.bytes, report.clone());
    for _ in 0..3 {
        assert_eq!(
            data.get(ROOF_MODELS).unwrap_err().reason,
            Absence::Ambiguous
        );
    }
    assert_eq!(report.notices().len(), 1);
    assert!(data.require_city("invented-city").is_ok());
}

#[test]
fn malformed_roof_handle_stride_and_missing_family_degrade() {
    let mut fixture = Fixture::new();
    let data = store(&fixture.bytes, Report::default());
    assert_eq!(
        data.info(&ROOF_MODELS.id()).unwrap().availability,
        Availability::Unavailable(Absence::Missing)
    );
    fixture.family(Family::Roofs);
    // Authored PUSH handle operand for the second record: break the relation.
    fixture.bytes[0x200 + 39 + 20 + 3..0x200 + 39 + 20 + 7]
        .copy_from_slice(&0x728088u32.to_le_bytes());
    assert!(
        store(&fixture.bytes, Report::default())
            .get(ROOF_MODELS)
            .is_err()
    );
}

// Independent source-position oracle, not computed from the locator's output.
// Only offsets are embedded; every payload comes from that version's own file.
const OFFSETS: [[usize; 20]; 4] = [
    [
        0x137ba0, 0x137b74, 0x137b48, 0x137b1c, 0x137af0, 0x137ac4, 0x137a98, 0x137a6c, 0x137a40,
        0x137a14, 0x1379e8, 0x1379bc, 0x137990, 0x137964, 0x137938, 0x13790c, 0x1378e0, 0x1378b4,
        0x137888, 0x13785c,
    ],
    [
        0x138a7c, 0x138a50, 0x138a24, 0x1389f8, 0x1389cc, 0x1389a0, 0x138974, 0x138948, 0x13891c,
        0x1388f0, 0x1388c4, 0x138898, 0x13886c, 0x138840, 0x138814, 0x1387e8, 0x1387bc, 0x138790,
        0x138764, 0x138738,
    ],
    [
        0x145d70, 0x145d44, 0x145d18, 0x145cec, 0x145cc0, 0x145c94, 0x145c68, 0x145c3c, 0x145c10,
        0x145be4, 0x145bb8, 0x145b8c, 0x145b60, 0x145b34, 0x145b08, 0x145adc, 0x145ab0, 0x145a84,
        0x145a58, 0x145a2c,
    ],
    [
        0x147f64, 0x147f38, 0x147f0c, 0x147ee0, 0x147eb4, 0x147e88, 0x147e5c, 0x147e30, 0x147e04,
        0x147dd8, 0x147dac, 0x147d80, 0x147d54, 0x147d28, 0x147cfc, 0x147cd0, 0x147ca4, 0x147c78,
        0x147c4c, 0x147c20,
    ],
];

#[test]
#[ignore = "requires all four supplied executable versions"]
fn original_roof_models_equal_each_builds_own_source_rows() {
    for (build, key) in ["EXE_10", "EXE_12", "EXE_13", "EXE"]
        .into_iter()
        .enumerate()
    {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        assert!(super::super::source_sha256(&raw) == super::super::KNOWN_BUILDS[build]);
        assert!(matches_family(
            &routine(&raw, Family::Roofs.locations()[build]).unwrap(),
            Family::Roofs
        ));
        let discovered = discover(&raw, Family::Roofs).unwrap();
        let data = store(&bytes, Report::default());
        let models = data.get(ROOF_MODELS).unwrap();
        for row in 0..20 {
            let tail = &bytes[OFFSETS[build][row]..];
            let end = tail.iter().position(|&b| b == 0).unwrap();
            assert!(
                models.paths[row].as_bytes() == &tail[..end],
                "named roof build {build}, row {row}"
            );
            assert!(
                discovered[row].path.as_bytes() == &tail[..end],
                "discovered roof build {build}, row {row}"
            );
        }
    }
}

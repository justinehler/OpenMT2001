use super::*;
use crate::{
    executable::{model_references::tests::Fixture, notice::Report},
    game_data::GameDataStore,
};

fn store(bytes: &[u8], report: Report) -> GameDataStore {
    let raw = RawPe::parse(bytes).unwrap();
    let mut builder = StoreBuilder::new(report);
    extract(&raw, &mut builder).unwrap();
    builder.finish().unwrap()
}

// Authored names, handles, flags, addresses and mode values vary independently
// of the instruction forms and registration relationships.
fn fixture(shift: u32) -> Fixture {
    let mut f = Fixture::new();
    f.cursor += shift as usize;
    f.text += shift as usize;
    for family in 0..3 {
        let count = if family == 0 { 24 } else { 8 };
        let base = super::super::tests::HANDLES - 0x3000 + shift + family as u32 * 0x1000;
        let mut names = Vec::new();
        for row in 0..count {
            let source = if family == 0 && row == 6 {
                names[0]
            } else if family == 0 && row == 10 {
                names[4]
            } else {
                f.name(family * 100 + row)
            };
            names.push(source);
            let slot = match (family, row) {
                (0, 13 | 14) => 32,
                (0, 15..=18) => 40 + row - 15,
                (0, 21 | 22) => 60,
                (1, 7) => 30,
                (2, 1..=7) => row + 4,
                _ => row,
            };
            // The industrial group has its own loader, so its tail is never
            // mistaken for the single registration before the landscape group.
            let target = if family == 1 { 0xfd00 } else { 0xfe00 };
            f.args(
                1,
                base + slot as u32 * 16,
                source,
                super::super::tests::CODE + target,
            );
        }
        f.emit(&[0xc3]);
    }
    f
}

#[test]
fn moved_static_groups_preserve_every_descriptor_role() {
    for shift in [0, 0x120, 0x270] {
        let f = fixture(shift);
        let data = store(&f.bytes, Report::default());
        let actual = &data.get(STATIC_MODELS).unwrap().paths;
        let rows = [
            15, 16, 100, 101, 104, 105, 106, 102, 103, 200, 201, 202, 203, 204, 205, 206, 207,
        ];
        for (path, row) in actual.iter().zip(rows) {
            assert_eq!(path, &format!("invented\\object_{row}.mesh"));
        }
    }
}

#[test]
fn static_missing_and_ambiguous_groups_report_once_and_allow_city() {
    let missing = Fixture::new();
    let data = store(&missing.bytes, Report::default());
    assert_eq!(
        data.get(STATIC_MODELS).unwrap_err().reason,
        Absence::Missing
    );
    let mut f = fixture(0);
    // Duplicate a complete industrial group, changing one source referent.
    let start = f.cursor;
    for row in 0..8 {
        let source = f.name(900 + row);
        f.args(
            0,
            super::super::tests::HANDLES - 0x4000 + if row == 7 { 0x500 } else { row as u32 * 16 },
            source,
            super::super::tests::CODE + 0xfd00,
        );
    }
    f.emit(&[0xc3]);
    assert!(f.cursor > start);
    let report = Report::default();
    let data = store(&f.bytes, report.clone());
    for _ in 0..3 {
        assert_eq!(
            data.get(STATIC_MODELS).unwrap_err().reason,
            Absence::Ambiguous
        );
    }
    assert_eq!(
        report
            .notices()
            .iter()
            .filter(|n| n.feature == "Static city details")
            .count(),
        1
    );
    assert!(data.require_city("invented-city").is_ok());
}

// Independent file offsets, in descriptor order. No source contents are stored.
const OFFSETS: [[usize; 17]; 4] = [
    [
        0x137534, 0x137504, 0x135fc0, 0x135f88, 0x135ee8, 0x135eb0, 0x135e78, 0x135f54, 0x135f20,
        0x13627c, 0x136244, 0x13620c, 0x1361d0, 0x136194, 0x136158, 0x13611c, 0x1360e8,
    ],
    [
        0x138410, 0x1383e0, 0x136e9c, 0x136e64, 0x136dc4, 0x136d8c, 0x136d54, 0x136e30, 0x136dfc,
        0x137158, 0x137120, 0x1370e8, 0x1370ac, 0x137070, 0x137034, 0x136ff8, 0x136fc4,
    ],
    [
        0x145704, 0x1456d4, 0x144190, 0x144158, 0x1440b8, 0x144080, 0x144048, 0x144124, 0x1440f0,
        0x14444c, 0x144414, 0x1443dc, 0x1443a0, 0x144364, 0x144328, 0x1442ec, 0x1442b8,
    ],
    [
        0x1478f8, 0x1478c8, 0x146384, 0x14634c, 0x1462ac, 0x146274, 0x14623c, 0x146318, 0x1462e4,
        0x146640, 0x146608, 0x1465d0, 0x146594, 0x146558, 0x14651c, 0x1464e0, 0x1464ac,
    ],
];

#[test]
#[ignore = "requires the four supplied executable versions"]
fn original_static_models_equal_each_builds_own_source_rows() {
    for (build, key) in ["EXE_10", "EXE_12", "EXE_13", "EXE"]
        .into_iter()
        .enumerate()
    {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let data = store(&bytes, Report::default());
        let models = data.get(STATIC_MODELS).unwrap();
        for (row, offset) in OFFSETS[build].into_iter().enumerate() {
            let tail = &bytes[offset..];
            let end = tail.iter().position(|b| *b == 0).unwrap();
            assert!(
                models.paths[row].as_bytes() == &tail[..end],
                "build {build}, static row {row}"
            );
        }
    }
}
#[test]
fn moved_strategic_models_follow_the_inline_landscape_registration() {
    for shift in [0, 0x120] {
        let mut f = fixture(shift);
        let landscape = groups(&RawPe::parse(&f.bytes).unwrap()).unwrap()[2].clone();
        // Keep the second copy away from the first, as separate routines are.
        f.cursor += 0x100;
        let path = f.name(777);
        f.args(
            0,
            super::super::tests::HANDLES - 0x5000,
            path,
            super::super::tests::CODE + 0xfe00,
        );
        // A flags call separates map and inline landscape registrations.
        for value in 0..6 {
            f.emit(&[0x6a, value]);
        }
        f.call(super::super::tests::CODE + 0xfe80);
        for row in landscape {
            f.args(0, row.handle, row.source, row.target);
        }
        f.emit(&[0xc3]);
        let models = strategic_models(&RawPe::parse(&f.bytes).unwrap()).unwrap();
        assert_eq!(models.map, "invented\\object_777.mesh");
        assert_eq!(models.pavement, "invented\\object_20.mesh");
    }
}
#[test]
#[ignore = "requires supplied executable versions"]
fn original_strategic_models_equal_each_builds_own_paths() {
    for (key, map, pavement) in [
        ("EXE_10", 0x1362b4, 0x137480),
        ("EXE_12", 0x137190, 0x13835c),
        ("EXE_13", 0x144484, 0x145650),
        ("EXE", 0x146678, 0x147844),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let models = strategic_models(&raw).unwrap();
        for (role, path, offset) in [
            ("map", models.map, map),
            ("pavement", models.pavement, pavement),
        ] {
            let tail = &bytes[offset..];
            let end = tail.iter().position(|b| *b == 0).unwrap();
            assert!(
                path.as_bytes() == &tail[..end],
                "build {key}, strategic {role}"
            );
        }
    }
}

use super::*;
use crate::executable::{
    model_references::tests::{CODE, Fixture, HANDLES},
    notice::Report,
};

const LOADER: u32 = CODE + 0xfb40;

/// Append an authored string to the fixture's data and return its address.
fn text(f: &mut Fixture, value: &str) -> u32 {
    let va = 0x721000 + (f.text - 0x10200) as u32;
    f.bytes[f.text..f.text + value.len()].copy_from_slice(value.as_bytes());
    f.text += value.len() + 1;
    va
}
fn push(f: &mut Fixture, value: u32) {
    f.emit(&[0x68]);
    f.emit(&value.to_le_bytes());
}
fn raw(f: &Fixture) -> RawPe<'_> {
    RawPe::parse(&f.bytes).unwrap()
}

/// A registration routine header followed by `names` and a return.
fn registration_routine(f: &mut Fixture, names: &[u32], handles: u32) {
    let start = f.cursor;
    f.emit(&[0x8b, 0x0d]);
    f.emit(&HANDLES.to_le_bytes());
    let label = f.name(999);
    push(f, label);
    f.call(CODE + 0xff00);
    f.emit(&[0x8b, 0x0d]);
    f.emit(&HANDLES.to_le_bytes());
    for i in 0..6 {
        f.emit(&[0x6a, i]);
    }
    f.call(CODE + 0xff10);
    for (row, &name) in names.iter().enumerate() {
        f.args(0, handles + 16 * row as u32, name, LOADER);
    }
    f.emit(&[0xc3]);
    assert!(f.cursor > start);
}

#[test]
fn moved_three_row_routine_supplies_the_tutor_models() {
    for shift in [0, 0x1c0] {
        let mut f = Fixture::new();
        f.cursor += shift;
        let four = [200, 201, 202, 203].map(|n| f.name(n));
        registration_routine(&mut f, &four, HANDLES + 0x100);
        let three = [300, 301, 302].map(|n| f.name(n));
        registration_routine(&mut f, &three, HANDLES + 0x400);
        let found = tutor(&raw(&f), LOADER).unwrap();
        for (row, name) in found.iter().enumerate() {
            assert_eq!(name, &format!("invented\\object_{}.mesh", 300 + row));
        }
        let other = [310, 311, 312].map(|n| f.name(n));
        registration_routine(&mut f, &other, HANDLES + 0x600);
        assert_eq!(tutor(&raw(&f), LOADER).unwrap_err(), Absence::Ambiguous);
    }
}

#[test]
fn moved_tree_trunk_follows_the_industrial_group_before_any_return() {
    for shift in [0, 0x1c0] {
        let mut f = Fixture::new();
        f.cursor += shift;
        let industrial: Vec<u32> = (0..8).map(|n| f.name(400 + n)).collect();
        let call = |f: &mut Fixture, name: u32| {
            push(f, name);
            f.call(LOADER);
        };
        for &name in &industrial {
            call(&mut f, name);
        }
        // The out-of-line copy of the group returns before the next routine.
        f.emit(&[0xc3, 0x90]);
        let unrelated = f.name(499);
        call(&mut f, unrelated);
        f.cursor += 0x200;
        for &name in &industrial {
            call(&mut f, name);
        }
        let trunk = f.name(500);
        call(&mut f, trunk);
        let names: Vec<String> = (0..8)
            .map(|n| format!("invented\\object_{}.mesh", 400 + n))
            .collect();
        assert_eq!(
            tree_trunk(&raw(&f), LOADER, &names).unwrap(),
            "invented\\object_500.mesh"
        );
    }
}

#[test]
fn building_run_follows_the_last_map_registration_and_stops_at_a_gap() {
    for shift in [0, 0x2a0] {
        let mut f = Fixture::new();
        f.cursor += shift;
        let call = |f: &mut Fixture, n: usize| {
            let name = f.name(n);
            push(f, name);
            f.call(LOADER);
            name
        };
        let map = call(&mut f, 600);
        call(&mut f, 601);
        push(&mut f, map);
        f.call(LOADER);
        for n in [610, 611, 610] {
            f.cursor += 40;
            call(&mut f, n);
        }
        f.cursor += 0x400;
        call(&mut f, 699);
        let found = buildings(&raw(&f), LOADER, "invented\\object_600.mesh").unwrap();
        let expected = [610, 611, 610].map(|n| format!("invented\\object_{n}.mesh"));
        assert_eq!(found, expected);
        assert_eq!(
            buildings(&raw(&f), LOADER, "invented\\absent.mesh").unwrap_err(),
            Absence::Missing
        );
    }
}

fn collection_routine(f: &mut Fixture, sources: [u32; 6]) {
    for source in sources {
        push(f, source);
        f.emit(&[0x57]);
        f.call(CODE + 0xfa80);
    }
    f.emit(&[0xc3, 0x90, 0x90]);
}

#[test]
fn moved_collection_routine_supplies_its_first_three_names() {
    let names = [
        "set\\one.gtd",
        "set\\two.gtd",
        "set\\three.gtd",
        "set\\four.gtd",
        "set\\five.gtd",
        "set\\six.gtd",
    ];
    for shift in [0, 0x180] {
        let mut f = Fixture::new();
        f.cursor += shift;
        // A routine which repeats a collection is not the world texture loader.
        let other: [u32; 6] = std::array::from_fn(|i| text(&mut f, &format!("other\\{i}.gtd")));
        let mut repeated = other;
        repeated[1] = other[0];
        collection_routine(&mut f, repeated);
        let world = names.map(|name| text(&mut f, name));
        collection_routine(&mut f, world);
        assert_eq!(
            collections(&raw(&f)).unwrap(),
            [names[0], names[1], names[2]].map(str::to_owned)
        );
    }
}

/// Authored registers: EBP holds the fallback, ECX the cached handle.
fn substitution_loop(f: &mut Fixture, handle: u32, table: u32) {
    f.emit(&[0xbd]);
    f.emit(&handle.to_le_bytes());
    f.emit(&[0x90, 0x90]);
    f.emit(&[0x8b, 0x0c, 0x9d]);
    f.emit(&table.to_le_bytes());
    f.emit(&[0x85, 0xc9, 0x89, 0x0e, 0x75, 0x09]);
    f.emit(&[0x89, 0x2c, 0x9d]);
    f.emit(&table.to_le_bytes());
    f.emit(&[0x89, 0x2e, 0xc3]);
}

#[test]
fn moved_facade_substitution_supplies_its_held_handle() {
    for (shift, handle) in [(0, 0x1a7), (0x2c0, 0x35b)] {
        let mut f = Fixture::new();
        f.cursor += 0x80 + shift;
        substitution_loop(&mut f, handle, HANDLES + 0x900);
        assert_eq!(fallback(&raw(&f)).unwrap().handle, handle);
        substitution_loop(&mut f, handle + 1, HANDLES + 0x900);
        assert_eq!(fallback(&raw(&f)).unwrap_err(), Absence::Ambiguous);
    }
}

#[test]
fn unavailable_startup_items_report_once_and_allow_city() {
    let f = Fixture::new();
    let report = Report::default();
    let mut builder = StoreBuilder::new(report.clone());
    extract(&raw(&f), &mut builder).unwrap();
    let data = builder.finish().unwrap();
    for _ in 0..3 {
        assert!(data.get(STARTUP_SCENE).is_err());
        assert!(data.get(FACADE_FALLBACK).is_err());
    }
    for feature in ["Scene textures", "Fallback building facades"] {
        assert_eq!(
            report
                .notices()
                .iter()
                .filter(|notice| notice.feature == feature)
                .count(),
            1
        );
    }
    assert!(data.require_city("invented-city").is_ok());
}

// The 1.4 file offsets of the startup names which the scenery list used to read
// by address, in registration order. Offsets only; no source contents.
const FURNITURE: [usize; 4] = [0x146724, 0x1466f0, 0x1466c8, 0x1466ac];
const PLAYERS: [usize; 30] = [
    0x146c8c, 0x146c60, 0x146c38, 0x146c10, 0x146be8, 0x146bc0, 0x146b9c, 0x146b74, 0x146b48,
    0x146b18, 0x146aec, 0x146abc, 0x146a90, 0x146a64, 0x146a38, 0x146a08, 0x1469d8, 0x1469a8,
    0x146978, 0x146948, 0x14691c, 0x1468ec, 0x1468c0, 0x146894, 0x146868, 0x146838, 0x14680c,
    0x1467e0, 0x1467b4, 0x146784,
];
// Row 18 is the ambient alias, which has its own named item.
const DETAILS: [usize; 23] = [
    0x147be8, 0x147ba4, 0x147b60, 0x147b28, 0x147af0, 0x147aac, 0x147be8, 0x147a68, 0x147a2c,
    0x1479f0, 0x147af0, 0x1479b4, 0x14797c, 0x147954, 0x147928, 0x1478f8, 0x1478c8, 0x147898,
    0x147870, 0x147844, 0x147814, 0x1477e0, 0x1477c4,
];
const MAP: [usize; 1] = [0x146678];
const LANDSCAPE: [usize; 8] = [
    0x146640, 0x146608, 0x1465d0, 0x146594, 0x146558, 0x14651c, 0x1464e0, 0x1464ac,
];
const TUTOR: [usize; 3] = [0x146448, 0x146424, 0x146404];
const INDUSTRIAL: [usize; 8] = [
    0x146384, 0x14634c, 0x146318, 0x1462e4, 0x1462ac, 0x146274, 0x14623c, 0x146204,
];
const BUILDINGS: [usize; 85] = [
    0x14c834, 0x14c7f8, 0x14c7b8, 0x14c77c, 0x14c748, 0x14c704, 0x14c6c0, 0x14c67c, 0x14c638,
    0x14c5f4, 0x14c5b0, 0x14c570, 0x14c52c, 0x14c4e8, 0x14c4a4, 0x14c45c, 0x14c414, 0x14c3cc,
    0x14c388, 0x14c344, 0x14c300, 0x14c2c0, 0x14c27c, 0x14c234, 0x14c1f8, 0x14c1bc, 0x14c190,
    0x14c164, 0x14c138, 0x14c110, 0x14c0e8, 0x14c0c4, 0x14c098, 0x14c05c, 0x14c020, 0x14bfd8,
    0x14bf94, 0x14bf54, 0x14bf10, 0x14becc, 0x14be84, 0x14be54, 0x14be10, 0x14bdcc, 0x14bd88,
    0x14bd48, 0x14bd08, 0x14bcc8, 0x14bc88, 0x14bc48, 0x14bc0c, 0x14bbcc, 0x14bb90, 0x14bb64,
    0x14bb28, 0x14baf8, 0x14bab8, 0x14ba78, 0x14ba38, 0x14b9f8, 0x14b9b8, 0x14b978, 0x14b93c,
    0x14b900, 0x14b8c4, 0x14b888, 0x14b84c, 0x14b810, 0x14b7e4, 0x14b7a0, 0x14b75c, 0x14b71c,
    0x14b6dc, 0x14b694, 0x14b668, 0x14b640, 0x14b614, 0x14b5e0, 0x14b5b4, 0x14b588, 0x14b548,
    0x14b50c, 0x14b4d4, 0x14b50c, 0x14b4d4,
];
const TREE_TRUNK: [usize; 1] = [0x1461e4];
// Building, water and facade collections, then the substituted handle.
const COLLECTIONS: [(&str, [usize; 3], usize); 4] = [
    ("EXE_10", [0x13c650, 0x13c628, 0x13c600], 0x87063),
    ("EXE_12", [0x13d52c, 0x13d504, 0x13d4dc], 0x87283),
    ("EXE_13", [0x14a820, 0x14a7f8, 0x14a7d0], 0x87ca3),
    ("EXE", [0x14ca14, 0x14c9ec, 0x14c9c4], 0x880d3),
];

fn source_name(bytes: &[u8], offset: usize) -> &[u8] {
    let tail = &bytes[offset..];
    &tail[..tail.iter().position(|b| *b == 0).unwrap()]
}

#[test]
#[ignore = "requires the four supplied executable versions"]
fn original_startup_items_equal_each_builds_own_sources() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let newest = read("EXE");
    let reference = scene(&RawPe::parse(&newest).unwrap()).unwrap();
    let mut details = reference.details.to_vec();
    details.remove(18);
    for (role, actual, offsets) in [
        ("furniture", &reference.furniture[..], &FURNITURE[..]),
        ("players", &reference.players, &PLAYERS),
        ("details", &details, &DETAILS),
        ("map", std::slice::from_ref(&reference.map), &MAP),
        ("landscape", &reference.landscape, &LANDSCAPE),
        ("tutor", &reference.tutor, &TUTOR),
        ("industrial", &reference.industrial, &INDUSTRIAL),
        ("buildings", &reference.buildings, &BUILDINGS),
        (
            "tree trunk",
            std::slice::from_ref(&reference.tree_trunk),
            &TREE_TRUNK,
        ),
    ] {
        assert!(actual.len() == offsets.len(), "{role} count");
        for (row, (name, &offset)) in actual.iter().zip(offsets).enumerate() {
            assert!(
                name.as_bytes() == source_name(&newest, offset),
                "{role} row {row}"
            );
        }
    }
    for (key, collections, handle) in COLLECTIONS {
        let bytes = read(key);
        let raw = RawPe::parse(&bytes).unwrap();
        let actual = scene(&raw).unwrap_or_else(|reason| panic!("{key}: {reason:?}"));
        for (row, offset) in collections.into_iter().enumerate() {
            assert!(
                actual.collections[row].as_bytes() == source_name(&bytes, offset),
                "{key} collection {row}"
            );
        }
        assert!(
            fallback(&raw).unwrap().handle == word(&bytes, handle).unwrap(),
            "{key} facade handle"
        );
        // Every supplied copy registers the same models in the same order.
        assert!(actual == reference, "{key} startup scene");
        for name in actual.buildings.iter().chain(&actual.details) {
            assert!(
                bytes
                    .windows(name.len() + 1)
                    .any(|w| w[..name.len()] == *name.as_bytes() && w[name.len()] == 0),
                "{key} name present"
            );
        }
    }
}

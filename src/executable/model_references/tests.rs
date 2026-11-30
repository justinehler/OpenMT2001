use super::*;
#[path = "oracle.rs"]
mod oracle;

const BASE: u32 = 0x710000;
pub(in crate::executable) const CODE: u32 = BASE + 0x1000;
const DATA: u32 = BASE + 0x11000;
pub(in crate::executable) const HANDLES: u32 = BASE + 0x18000;
fn put32(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn put16(b: &mut [u8], at: usize, value: u16) {
    b[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
pub(in crate::executable) struct Fixture {
    pub(in crate::executable) bytes: Vec<u8>,
    pub(in crate::executable) cursor: usize,
    pub(in crate::executable) text: usize,
}
impl Fixture {
    pub(in crate::executable) fn new() -> Self {
        let mut bytes = vec![0; 0x18200];
        bytes[..2].copy_from_slice(b"MZ");
        put32(&mut bytes, 60, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut bytes, 0x84, 0x14c);
        put16(&mut bytes, 0x86, 2);
        put16(&mut bytes, 0x94, 224);
        put16(&mut bytes, 0x98, 0x10b);
        put32(&mut bytes, 0xb4, BASE);
        for (i, (rva, offset, size, flags)) in [
            (0x1000, 0x200, 0x10000, EXECUTE),
            (0x11000, 0x10200, 0x8000, WRITE),
        ]
        .into_iter()
        .enumerate()
        {
            let at = 0x178 + i * 40;
            put32(&mut bytes, at + 8, size);
            put32(&mut bytes, at + 12, rva);
            put32(&mut bytes, at + 16, size);
            put32(&mut bytes, at + 20, offset);
            put32(&mut bytes, at + 36, flags);
        }
        Self {
            bytes,
            cursor: 0x200,
            text: 0x10200,
        }
    }
    pub(in crate::executable) fn emit(&mut self, b: &[u8]) {
        self.bytes[self.cursor..self.cursor + b.len()].copy_from_slice(b);
        self.cursor += b.len();
    }
    fn push(&mut self, v: u32) {
        self.emit(&[0x68]);
        self.emit(&v.to_le_bytes());
    }
    pub(in crate::executable) fn call(&mut self, target: u32) {
        let va = CODE + (self.cursor - 0x200) as u32;
        self.emit(&[0xe8]);
        self.emit(&target.wrapping_sub(va + 5).to_le_bytes());
    }
    pub(in crate::executable) fn name(&mut self, n: usize) -> u32 {
        let va = DATA + (self.text - 0x10200) as u32;
        let s = format!("invented\\object_{n}.mesh\0");
        self.bytes[self.text..self.text + s.len()].copy_from_slice(s.as_bytes());
        self.text += s.len();
        va
    }
    pub(in crate::executable) fn args(&mut self, flag: u32, handle: u32, source: u32, target: u32) {
        self.emit(&[0x6a, flag as u8]);
        self.push(handle);
        self.push(source);
        self.call(target);
        self.emit(&[0x83, 0xc4, 12]);
    }
    pub(in crate::executable) fn family(&mut self, f: Family) -> u32 {
        let start = CODE + (self.cursor - 0x200) as u32;
        self.emit(&[0x8b, 0x0d]);
        self.emit(&HANDLES.to_le_bytes());
        let name = self.name(999);
        self.push(name);
        self.call(CODE + 0xff00);
        self.emit(&[0x8b, 0x0d]);
        self.emit(&HANDLES.to_le_bytes());
        for i in 0..6 {
            self.emit(&[0x6a, i]);
        }
        self.call(CODE + 0xff10);
        let mut bag = 0;
        for i in 0..f.count() {
            let (flag, handle) = match f {
                Family::People if i < 64 => ((i % 2) as u32, HANDLES + (i / 2) as u32 * 16),
                Family::People => (0, HANDLES + 0x400 + (i - 64) as u32 * 16),
                Family::RoadTextures => (
                    ((i % 42) / 21) as u32,
                    HANDLES + (i / 42 * 29 + i % 21) as u32 * 16,
                ),
                Family::Road => (
                    ((i % 58) / 29) as u32,
                    HANDLES + (i / 58 * 29 + i % 29) as u32 * 16,
                ),
                Family::Actors if i == 17 => (1, HANDLES + 16 * 16),
                Family::Actors | Family::Transport | Family::Roofs | Family::Players => {
                    (0, HANDLES + i as u32 * 16)
                }
            };
            let path = if matches!(f, Family::People) && i == 68 {
                bag
            } else {
                self.name(if matches!(f, Family::RoadTextures) {
                    i / 42 * 58 + i % 21 + ((i % 42) / 21) * 29
                } else if matches!(f, Family::Actors) {
                    1000 + i
                } else {
                    i
                })
            };
            if i == 64 {
                bag = path;
            }
            self.args(flag, handle, path, CODE + 0xff20);
            if matches!(f, Family::People) && i < 64 && i / 2 % 4 != 0 {
                self.args(
                    flag,
                    handle,
                    HANDLES + ((i / 2) & !3) as u32 * 16,
                    CODE + 0xff30,
                );
            }
        }
        self.emit(&[0xc3]);
        start
    }
}

#[test]
fn moved_families_preserve_order_and_aliases() {
    let mut f = Fixture::new();
    for family in [
        Family::People,
        Family::Road,
        Family::RoadTextures,
        Family::Transport,
        Family::Actors,
    ] {
        f.family(family);
    }
    let raw = RawPe::parse(&f.bytes).unwrap();
    let people = PeopleModelReferences::extract(&raw).unwrap();
    assert_eq!(people.bodies[3][1], "invented\\object_7.mesh");
    assert_eq!(people.bags[0], people.bags[4]);
    let road = RoadModelReferences::extract(&raw).unwrap();
    assert_eq!(road.vehicles[29][1], "invented\\object_87.mesh");
    let transport = TransportModelReferences::extract(&raw).unwrap();
    assert_eq!(transport.crane[0], "invented\\object_1005.mesh");
}
#[test]
fn duplicate_routines_are_ambiguous_even_with_equal_payloads() {
    let mut f = Fixture::new();
    f.family(Family::People);
    f.family(Family::People);
    assert!(
        PeopleModelReferences::extract(&RawPe::parse(&f.bytes).unwrap())
            .unwrap_err()
            .contains("ambiguous")
    );
}
#[test]
fn malformed_call_and_missing_family_are_unavailable() {
    let mut f = Fixture::new();
    f.family(Family::People);
    f.bytes[0x200 + 39] = 0xcc;
    assert!(PeopleModelReferences::extract(&RawPe::parse(&f.bytes).unwrap()).is_err());
    assert!(RoadModelReferences::extract(&RawPe::parse(&f.bytes).unwrap()).is_err());
}
#[test]
fn truncated_name_does_not_read_neighboring_sections() {
    let mut f = Fixture::new();
    f.family(Family::People);
    f.bytes[0x10200..0x10320].fill(b'x');
    assert!(PeopleModelReferences::extract(&RawPe::parse(&f.bytes).unwrap()).is_err());
}

#[test]
#[ignore = "requires all four supplied executables"]
fn original_model_references_all_builds_match_oracle() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let canonical = RawPe::parse(&bytes).unwrap();
    let oracle_name = |va| resource_name(&canonical, va).unwrap();
    let people = PeopleModelReferences {
        bodies: oracle::PEOPLE.map(|pair| pair.map(oracle_name)),
        bags: oracle::BAGS.map(oracle_name),
    };
    let road = RoadModelReferences {
        vehicles: oracle::ROAD.map(|pair| pair.map(oracle_name)),
        texture_registration: oracle::ROAD_TEXTURES.map(oracle_name),
    };
    let transport = TransportModelReferences {
        vehicles: std::array::from_fn(|i| oracle_name(oracle::TRANSPORT[i].1)),
        crane: std::array::from_fn(|i| oracle_name(oracle::TRANSPORT[i + 34].1)),
        ambient: oracle::AMBIENT.map(oracle_name),
    };
    for (build, key) in ["EXE_10", "EXE_12", "EXE_13", "EXE"]
        .into_iter()
        .enumerate()
    {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        assert!(
            source_sha256(&raw) == KNOWN_BUILDS[build],
            "fixture must be the genuine known build {build}"
        );
        for family in [
            Family::People,
            Family::Road,
            Family::RoadTextures,
            Family::Transport,
            Family::Actors,
        ] {
            assert!(matches_family(
                &routine(&raw, family.locations()[build]).unwrap(),
                family
            ));
            let structural = discover(&raw, family).unwrap();
            let fast = select(&raw, family).unwrap();
            assert!(structural.iter().zip(&fast).all(|(a, b)| a.path == b.path));
        }
        // Avoid printing original payloads even when a comparison fails.
        assert!(
            PeopleModelReferences::extract(&raw).unwrap() == people,
            "people build {build}"
        );
        assert!(
            RoadModelReferences::extract(&raw).unwrap() == road,
            "road build {build}"
        );
        assert!(
            TransportModelReferences::extract(&raw).unwrap() == transport,
            "transport build {build}"
        );
    }
}

fn archive_index(
    paths: impl IntoIterator<Item = String>,
    length: usize,
) -> crate::archive::ArchiveIndex {
    crate::archive::ArchiveIndex {
        header_words: [0; 8],
        version: 3,
        header_flags: 0,
        entries: paths
            .into_iter()
            .map(|path| crate::archive::ArchiveEntry {
                path,
                offset: 0,
                length: length as u64,
                metadata: [0; 13],
            })
            .collect(),
    }
}
fn mesh() -> Vec<u8> {
    let mut b = vec![0; 196];
    put16(&mut b, 0, 1);
    put16(&mut b, 4, 1);
    for (i, value) in [3f32, 5., 7.].into_iter().enumerate() {
        put32(&mut b, 164 + i * 4, value.to_bits());
    }
    b
}
#[test]
fn optional_appearances_and_crane_do_not_remove_simulation_bounds() {
    let mut f = Fixture::new();
    for family in [
        Family::People,
        Family::Road,
        Family::RoadTextures,
        Family::Transport,
        Family::Actors,
    ] {
        f.family(family);
    }
    let image = crate::pe::PeImage::parse(&f.bytes).unwrap();
    let references = PeopleModelReferences::extract(image.raw()).unwrap();
    let archive = mesh();
    let mut index = archive_index(
        references.bodies.iter().map(|p| p[0].clone()),
        archive.len(),
    );
    index.entries.push(crate::archive::ArchiveEntry {
        path: references.bodies[1][1].clone(),
        offset: 0,
        length: archive.len() as u64,
        metadata: [0; 13],
    });
    // Only source family bodies are needed by resident simulation. Every LOD
    // and bag may be absent; geometry still supplies source-backed bounds.
    let people = crate::people::PeopleModels::load(&image, &index, &archive).unwrap();
    assert!(people.source(0, true).is_none());
    assert!(people.source(1, true).is_none());
    assert!(people.bag_source(0).is_none());
    assert!(people.geometry_source(0, true).is_some());
    assert!(people.resident_bindings(&[[17, 18]; 32]).is_ok());
    let road =
        crate::traffic::road::models::Models::from_original(&image, &index, &archive).unwrap();
    assert!(road.source(0, false).is_some());
    assert!(road.source(0, true).is_none());
    let references = TransportModelReferences::extract(image.raw()).unwrap();
    index = archive_index(references.vehicles, archive.len());
    let transport =
        crate::traffic::models::Models::from_original(&image, &index, &archive).unwrap();
    assert!(!transport.crane_available());
    assert_eq!(transport.registered_meshes().count(), 34);
    let mut scene = crate::traffic::scene::Scene {
        hourly: crate::traffic::HourlyEffects {
            tier: 0,
            random: [7, 13, 17],
            model_choice: 0,
            variant: 0,
            auxiliaries: [[0; 300]; 2],
            effects: [[0; 20]; 9],
            models: Some([0; 4]),
        },
        aircraft: [[0; 304]; 8],
        trains: [[0; 60]; 10],
        train_motion: None,
        environment: Default::default(),
        first_frame: false,
    };
    scene.environment.sequence_active = 1;
    scene.environment.frozen = 1;
    for tick in 0..25 {
        scene
            .environment_tick(tick, &transport, |_, _| Ok(()))
            .unwrap();
        assert_eq!(scene.environment.frozen, 0);
        scene
            .crane_frame(&transport, [0; 284], |_| {
                panic!("unavailable crane was submitted")
            })
            .unwrap();
    }
}

#[test]
#[ignore = "requires all four supplied executables and common disc archives"]
fn original_model_loaders_all_builds() {
    let archive = std::fs::read(crate::fixtures::path("ARCHIVE_BIN")).unwrap();
    let dir = std::fs::read(crate::fixtures::path("ARCHIVE_DIR")).unwrap();
    let index = crate::archive::ArchiveIndex::parse(&dir, archive.len() as u64).unwrap();
    for key in ["EXE_10", "EXE_12", "EXE_13", "EXE"] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        let people = crate::people::PeopleModels::load(&image, &index, &archive).unwrap();
        assert!(people.resident_bindings(&[[17, 18]; 32]).is_ok());
        let road =
            crate::traffic::road::models::Models::from_original(&image, &index, &archive).unwrap();
        let references = RoadModelReferences::extract(image.raw()).unwrap();
        assert!(
            (0..87).all(|i| road.definition(i).is_some()
                == index.find(&references.vehicles[i][0]).is_some())
        );
        let transport =
            crate::traffic::models::Models::from_original(&image, &index, &archive).unwrap();
        assert!(transport.routes().is_ok());
        assert!(transport.crane_available());
        let routes = crate::traffic::RouteGeometry::load_routes(&image, &index, &archive).unwrap();
        assert!(
            routes
                .iter()
                .zip(transport.routes().unwrap())
                .all(|(a, b)| a.start == b.start && a.end == b.end)
        );
        let mut partial = index.clone();
        let refs = PeopleModelReferences::extract(image.raw()).unwrap();
        partial.entries.retain(|e| {
            !refs.bags.contains(&e.path) && !refs.bodies.iter().any(|p| p[1] == e.path)
        });
        let partial_people = crate::people::PeopleModels::load(&image, &partial, &archive).unwrap();
        assert!(partial_people.resident_bindings(&[[17, 18]; 32]).is_ok());
        let refs = TransportModelReferences::extract(image.raw()).unwrap();
        partial.entries.retain(|e| e.path != refs.crane[0]);
        let models =
            crate::traffic::models::Models::from_original(&image, &partial, &archive).unwrap();
        assert!(!models.crane_available());
        assert!(models.routes().is_ok());
    }
}

fn ambient_fixture() -> Fixture {
    ambient_fixture_variant(2, 0x1d, 0)
}
fn ambient_fixture_variant(destination: u8, sib: u8, delta: usize) -> Fixture {
    let mut f = Fixture::new();
    f.family(Family::Transport);
    f.family(Family::Actors);
    let table = DATA + 0x6000 + delta as u32;
    let tick = table + 64;
    let length = table + 96;
    for (i, role) in [31, 28, 30, 29].into_iter().enumerate() {
        put32(&mut f.bytes, 0x16200 + delta + i * 4, HANDLES + role * 16);
    }
    put32(&mut f.bytes, 0x16240 + delta, 37 + delta as u32);
    put32(
        &mut f.bytes,
        0x16260 + delta,
        (23.25f32 + delta as f32).to_bits(),
    );
    f.emit(&[0x8b, (destination << 3) | 4, sib]);
    f.emit(&table.to_le_bytes());
    f.emit(&[0x90; 16]);
    for role in [14, 15] {
        f.emit(&[0xa1]);
        f.emit(&tick.to_le_bytes());
        f.emit(&[0x8b, ((destination ^ 3) << 3) | 5]);
        f.emit(&(HANDLES + role * 16).to_le_bytes());
        f.emit(&[0x90; 4]);
    }
    f.emit(&[0xd8, 0x35]);
    f.emit(&length.to_le_bytes());
    f.emit(&[0x90; 16]);
    f.emit(&[0xa1]);
    f.emit(&(HANDLES + 11 * 16).to_le_bytes());
    f.emit(&[0xd9, 0x1d]);
    f.emit(&length.to_le_bytes());
    f
}
#[test]
fn moved_ambient_referents_normalize_to_roles_and_match_locator_owners() {
    use crate::game_data::transport::ShipModel;
    for (destination, sib, delta) in [(2, 0x1d, 0), (5, 0xf5, 128)] {
        let f = ambient_fixture_variant(destination, sib, delta);
        let raw = RawPe::parse(&f.bytes).unwrap();
        let v = ambient_defaults(&raw).unwrap();
        assert_eq!(
            v.ships,
            [
                ShipModel::Tanker,
                ShipModel::Liner,
                ShipModel::Cargo,
                ShipModel::Cruise
            ]
        );
        assert_eq!(v.sequence_tick, 37 + delta as u32);
        assert_eq!(v.rope_length.to_bits(), (23.25f32 + delta as f32).to_bits());
        let image = crate::pe::PeImage::parse(&f.bytes).unwrap();
        let scene = crate::traffic::scene::Scene::fresh(&image, [3, 5, 7]).unwrap();
        assert_eq!(
            scene.hourly.models,
            Some(v.ships.map(crate::traffic::models::ship_reference))
        );
        assert_eq!(scene.environment.sequence_tick, 37 + delta as u32);
        assert_eq!(
            scene.environment.rope.length.to_bits(),
            (23.25f32 + delta as f32).to_bits()
        );
    }
}
#[test]
fn absent_or_ambiguous_ambient_table_disables_only_ambient_effects() {
    use crate::game_data::Absence;
    let mut f = ambient_fixture();
    let second = DATA + 0x6100;
    f.emit(&[0x8b, 0x3c, 0xed]);
    f.emit(&second.to_le_bytes());
    f.emit(&[0x90; 16]);
    let table = f.bytes[0x16200..0x16210].to_vec();
    f.bytes[0x16300..0x16310].copy_from_slice(&table);
    let raw = RawPe::parse(&f.bytes).unwrap();
    assert_eq!(ambient_defaults(&raw), Err(Absence::Ambiguous));
    f.bytes[0x16200..0x16210].fill(0);
    f.bytes[0x16300..0x16310].fill(0);
    let image = crate::pe::PeImage::parse(&f.bytes).unwrap();
    let scene = crate::traffic::scene::Scene::fresh(&image, [3, 5, 7]).unwrap();
    assert!(scene.hourly.models.is_none());
    assert!(
        image
            .game_data()
            .unwrap()
            .require_city("invented city")
            .is_ok()
    );
    assert!(scene.hourly.effects.iter().flatten().all(|&b| b == 0));
}

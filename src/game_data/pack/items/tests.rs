use super::*;
use crate::executable::notice::Report;
use data::economy::*;
use data::presentation::*;
use data::{OFFER_RETRY, OfferRetry, transport::*};
use syn::visit::Visit;

fn manifest() -> Manifest {
    let identity = Identity {
        sha256: [17; 32],
        length: 1024,
    };
    Manifest {
        catalogue_revision: 1,
        extractor_revision: 1,
        engine_commit: "synthetic".into(),
        detected: Detection {
            version: "unknown".into(),
            confidence: Confidence::Unknown,
        },
        provenance: Provenance {
            executable: identity.clone(),
            sources: vec![Source {
                id: 0,
                component: "executable".into(),
                identity,
            }],
            locale: "test".into(),
            patches: vec![],
        },
        methods: vec![Method {
            id: 1,
            name: "named-extraction-v1".into(),
        }],
        item_count: 0,
        missing: vec![],
        dependencies: vec![],
    }
}
fn add<T: Value>(b: &mut StoreBuilder, key: ItemKey<T>, value: T) {
    let codec = catalogue().into_iter().find(|c| c.id == key.id()).unwrap();
    b.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(codec.feature)],
        vec![],
    )
    .unwrap();
    b.insert(key, value, true).unwrap();
}
fn synthetic() -> GameDataStore {
    let mut b = StoreBuilder::new(Report::default());
    add(
        &mut b,
        OFFER_RETRY,
        OfferRetry {
            loan_cash_cutoff: -0.0,
        },
    );
    add(
        &mut b,
        ROAD_SIGNALS,
        RoadSignals {
            patterns: [[23; 32], [71; 32]],
        },
    );
    add(
        &mut b,
        ROAD_GEOMETRY,
        RoadGeometry {
            masks: [[0x12345678; 4]; 12],
            reservations: [[0xaabbccdd; 4]; 12],
        },
    );
    add(
        &mut b,
        ROAD_MOTION,
        RoadMotion {
            unbounded: 13.0,
            end_offset: 14.0,
            lookahead: 15.0,
            entry_space: 16.0,
            spacing: 17.0,
            node_fraction: 18.0,
            distance_scale: 19.0,
            maximum_speed: 20.0,
            response: 21.0,
            acceleration: 22.0,
            minimum_speed: 23.0,
        },
    );
    add(
        &mut b,
        ROAD_CONSTRUCTION,
        RoadConstruction {
            lane_offset: 31.0,
            lane_end: 32.0,
            unit: 33.0,
            node_fraction: 34.0,
            connector_inner: 35.0,
            connector_outer: 36.0,
            ramp_end: 37.0,
            ramp_lateral: 38.0,
            ramp_longitudinal: 39.0,
            ramp_control: 40.0,
            ramp_drop: 41.0,
            ramp_depth: 42.0,
            gate_height: 43.0,
        },
    );
    add(
        &mut b,
        ROAD_PROJECTION,
        RoadProjection {
            midpoint: 51.0,
            degrees: 52.0,
            heading_offset: 53.0,
            slope_threshold: 54.0,
        },
    );
    add(
        &mut b,
        TRAIN_MOTION,
        TrainMotion {
            speed_scale: 61.0,
            step: 62.0,
            zero: -0.0,
            max_distance: 64.0,
        },
    );
    add(
        &mut b,
        AMBIENT_DEFAULTS,
        AmbientDefaults {
            ships: [
                ShipModel::Tanker,
                ShipModel::Cruise,
                ShipModel::Cargo,
                ShipModel::Liner,
            ],
            sequence_tick: 0x12345678,
            rope_length: 71.0,
        },
    );
    for (key, count, base) in [
        (data::BUSINESS_LABELS, 45, 101),
        (data::COMMODITY_LABELS, 32, 301),
    ] {
        let rows = (0..count)
            .map(|i| {
                [
                    crate::executable::text::TextKey(base + i * 2),
                    crate::executable::text::TextKey(base + i * 2 + 1),
                ]
            })
            .collect();
        add(&mut b, key, data::CatalogLabels { rows });
    }
    add(
        &mut b,
        TREES,
        Trees {
            colors: std::array::from_fn(|i| 0x12345600 + i as u32),
            angles: std::array::from_fn(|i| i as f32 + 0.5),
            multipliers: std::array::from_fn(|i| i as f32 + 1.5),
        },
    );
    add(
        &mut b,
        PULSE_LIGHTS,
        PulseLights {
            rows: std::array::from_fn(|i| PulseRow {
                counter: i as u32 + 100,
                period: i as u32 + 7,
                level: 0,
                rising: i % 2 == 1,
                color: 0x112233 + i as u32,
                size: 11 + i as u32,
            }),
        },
    );
    add(
        &mut b,
        LIGHT_HALOS,
        LightHalos {
            thresholds: std::array::from_fn(|i| i as u8 + 32),
        },
    );
    add(
        &mut b,
        MATERIALS,
        Materials {
            available: std::array::from_fn(|i| i < 30),
        },
    );
    add(
        &mut b,
        STARS,
        Stars {
            records: std::array::from_fn(|i| [3.0, 4.0, 0.0, i as f32 / 19.0]),
        },
    );
    add(
        &mut b,
        APPEARANCE_MATERIALS,
        AppearanceMaterials {
            sign_back: std::array::from_fn(|i| i as u32 + 200),
            awning_trim: std::array::from_fn(|i| i as u32 + 300),
            sign_front: std::array::from_fn(|i| i as u32 + 400),
            banner_back: std::array::from_fn(|i| i as u32 + 500),
        },
    );
    add(
        &mut b,
        CONSTRUCTION_PARAMETERS,
        ConstructionParameters {
            volume_scale: 1.25,
            volume_bias: -0.0,
            category_scale: 17.0,
            category_bias: 18.0,
            quality: [1.5, 2.5, 3.5],
            rent_unit: 127.25,
        },
    );
    add(
        &mut b,
        PLACEMENT_PARAMETERS,
        PlacementParameters {
            origin_shift: 41.0,
            grid_scale: 42.0,
            midpoint_scale: 43.0,
        },
    );
    add(
        &mut b,
        BUSINESS_INITIALIZATION,
        BusinessInitialization {
            rent_multiplier: 12.0,
            special_rent_multiplier: 13.0,
            price_bias: 14.25,
            price_scale: 15.0,
            price_inverse_scale: 16.0,
        },
    );
    add(
        &mut b,
        BUSINESS_CONVERSION,
        BusinessConversion {
            percentage_scale: 17.25,
        },
    );
    add(
        &mut b,
        CONSTRUCTION_ALLOWANCE,
        ConstructionAllowance {
            amount: -12345,
            discount: 0.625,
        },
    );
    add(
        &mut b,
        DEMOLITION_PARAMETERS,
        DemolitionParameters {
            random_scale: 23.0,
            velocity_center: 24.0,
            drift: 25.0,
            rise: 26.0,
            point_size: 27.0,
        },
    );
    add(
        &mut b,
        BUILDING_DEFAULTS,
        BuildingDefaults {
            names: [
                b"invented-alpha".to_vec(),
                b"invented-beta".to_vec(),
                b"invented-gamma".to_vec(),
            ],
            rows: [[123, 456, 789]; 3],
        },
    );
    let mut rows = [[0; 116]; 45];
    for (i, row) in rows.iter_mut().enumerate() {
        row[..4].copy_from_slice(&(i as u32).to_le_bytes());
        for at in (12..116).step_by(4) {
            row[at..at + 4].copy_from_slice(&(i as u32 * 7 + at as u32).to_le_bytes());
        }
        row[0x4c] = (i % 7) as u8;
    }
    add(&mut b, BUSINESS_DEFINITIONS, BusinessDefinitions { rows });
    b.finish().unwrap()
}
fn equal(a: &GameDataStore, b: &GameDataStore) {
    assert_eq!(
        a.entries.keys().collect::<Vec<_>>(),
        b.entries.keys().collect::<Vec<_>>()
    );
    macro_rules! same { ($($key:expr),+ $(,)?) => { $(
        assert_eq!(a.info(&$key.id()), b.info(&$key.id()));
        match (a.get($key), b.get($key)) {
            (Ok(a), Ok(b)) => assert_eq!(a, b),
            (Err(a), Err(b)) => { assert_eq!(a.reason, b.reason); assert_eq!(a.affected, b.affected); },
            _ => panic!("availability changed for {}", $key.id()),
        }
    )+ }; }
    same!(
        OFFER_RETRY,
        data::BUSINESS_LABELS,
        data::COMMODITY_LABELS,
        ROAD_SIGNALS,
        ROAD_GEOMETRY,
        ROAD_MOTION,
        ROAD_CONSTRUCTION,
        ROAD_PROJECTION,
        TRAIN_MOTION,
        AMBIENT_DEFAULTS,
        TREES,
        PULSE_LIGHTS,
        LIGHT_HALOS,
        MATERIALS,
        STARS,
        APPEARANCE_MATERIALS,
        CONSTRUCTION_PARAMETERS,
        BUILDING_DEFAULTS,
        PLACEMENT_PARAMETERS,
        BUSINESS_INITIALIZATION,
        BUSINESS_CONVERSION,
        BUSINESS_DEFINITIONS,
        CONSTRUCTION_ALLOWANCE,
        DEMOLITION_PARAMETERS
    );
    // Numeric equality alone does not distinguish signed zero.
    for codec in catalogue() {
        let entry = &a.entries[&codec.id];
        if entry.value.is_some() {
            assert_eq!(
                (codec.encode)(entry, codec.id).unwrap(),
                (codec.encode)(&b.entries[&codec.id], codec.id).unwrap()
            );
        }
    }
}
#[test]
fn every_catalogued_value_round_trips_through_the_existing_store() {
    let original = synthetic();
    let pack = Pack::from_store(&original, manifest(), 1).unwrap();
    let read = Pack::decode(pack.bytes)
        .unwrap()
        .to_store(Report::default())
        .unwrap();
    equal(&original, &read);
    assert_eq!(
        original.capabilities.snapshot(),
        read.capabilities.snapshot()
    );
}
#[test]
fn typed_generation_reopens_before_publication_and_rejects_invalid_values() {
    let directory = tempfile::Builder::new()
        .prefix("synthetic-items-")
        .tempdir_in(crate::fixtures::scratch("PACK_ITEM_TESTS"))
        .unwrap();
    let lock = BuildLock::acquire(directory.path(), "synthetic").unwrap();
    let original = synthetic();
    let path = lock
        .write_store_generation("valid", &original, manifest(), 1)
        .unwrap();
    equal(
        &original,
        &Pack::open_store(&path, Report::default()).unwrap(),
    );
    let mut b = StoreBuilder::new(Report::default());
    add(
        &mut b,
        OFFER_RETRY,
        OfferRetry {
            loan_cash_cutoff: f32::NAN,
        },
    );
    assert!(
        lock.write_store_generation("invalid", &b.finish().unwrap(), manifest(), 1)
            .is_err()
    );
    assert!(path.exists());
    let mut files: Vec<_> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(
        files,
        ["pack-build.lock", "pack-build.owner", "pack-valid.omtdp"]
    );
}

#[test]
fn scalar_and_table_wire_layouts_are_pinned() {
    let mut out = vec![];
    OfferRetry {
        loan_cash_cutoff: f32::from_bits(0x42abcdef),
    }
    .encode(&mut out)
    .unwrap();
    assert_eq!(out, [0xef, 0xcd, 0xab, 0x42]);
    out.clear();
    RoadGeometry {
        masks: [[0x12345678; 4]; 12],
        reservations: [[0xabcdef01; 4]; 12],
    }
    .encode(&mut out)
    .unwrap();
    assert_eq!(out.len(), 392);
    assert_eq!(&out[..8], &[12, 0, 0, 0, 0x78, 0x56, 0x34, 0x12]);
    assert_eq!(&out[196..204], &[12, 0, 0, 0, 1, 0xef, 0xcd, 0xab]);
    out.clear();
    synthetic()
        .get(AMBIENT_DEFAULTS)
        .unwrap()
        .encode(&mut out)
        .unwrap();
    assert_eq!(out.len(), 28);
    assert_eq!(&out[..8], &[4, 0, 0, 0, 3, 0, 0, 0]);
    assert_eq!(&out[20..24], &[0x78, 0x56, 0x34, 0x12]);
}
#[test]
fn truncated_trailing_oversized_and_nonfinite_payloads_are_rejected() {
    let data = synthetic();
    for codec in catalogue() {
        let bytes = (codec.encode)(&data.entries[&codec.id], codec.id).unwrap();
        for end in 0..bytes.len() {
            let mut b = StoreBuilder::new(Report::default());
            let entry = Entry {
                key: codec.id.into(),
                minor: 0,
                kind: 1,
                codec: 0,
                availability: Availability::Resolved,
                source_id: 0,
                method_id: 1,
                offset: 0,
                encoded_len: 0,
                decoded_len: 0,
                sha256: [0; 32],
            };
            assert!((codec.load)(&mut b, &entry, Some(&bytes[..end]), &codec).is_err());
        }
        let mut bytes = bytes;
        bytes.push(0);
        let mut b = StoreBuilder::new(Report::default());
        let entry = Entry {
            key: codec.id.into(),
            minor: 0,
            kind: 1,
            codec: 0,
            availability: Availability::Resolved,
            source_id: 0,
            method_id: 1,
            offset: 0,
            encoded_len: 0,
            decoded_len: 0,
            sha256: [0; 32],
        };
        assert!((codec.load)(&mut b, &entry, Some(&bytes), &codec).is_err());
    }
    for bits in [f32::INFINITY.to_bits(), f32::NAN.to_bits()] {
        assert!(OfferRetry::decode(&mut Input(&bits.to_le_bytes())).is_err());
        assert!(
            OfferRetry {
                loan_cash_cutoff: f32::from_bits(bits)
            }
            .encode(&mut vec![])
            .is_err()
        );
    }
    assert!(RoadSignals::decode(&mut Input(&u32::MAX.to_le_bytes())).is_err());
    assert!(RoadGeometry::decode(&mut Input(&u32::MAX.to_le_bytes())).is_err());
    let mut bytes = vec![];
    synthetic()
        .get(AMBIENT_DEFAULTS)
        .unwrap()
        .encode(&mut bytes)
        .unwrap();
    bytes[4..8].copy_from_slice(&9u32.to_le_bytes());
    assert!(AmbientDefaults::decode(&mut Input(&bytes)).is_err());
}
#[test]
fn label_catalogue_bounds_and_text_id_references_are_checked() {
    use crate::executable::text::TextKey;
    let data = synthetic();
    let mut out = vec![];
    data.get(data::BUSINESS_LABELS)
        .unwrap()
        .encode(&mut out)
        .unwrap();
    assert_eq!(out.len(), 364);
    assert_eq!(&out[..12], &[45, 0, 0, 0, 101, 0, 0, 0, 102, 0, 0, 0]);
    out[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(data::CatalogLabels::decode(&mut Input(&out)).is_err());
    assert!(data::CatalogLabels::decode(&mut Input(&u32::MAX.to_le_bytes())).is_err());
    let mut b = StoreBuilder::new(Report::default());
    add(
        &mut b,
        data::BUSINESS_LABELS,
        data::CatalogLabels {
            rows: vec![[TextKey(100), TextKey(101)]; 32],
        },
    );
    assert!(Pack::from_store(&b.finish().unwrap(), manifest(), 1).is_err());
    let mut b = StoreBuilder::new(Report::default());
    add(
        &mut b,
        data::COMMODITY_LABELS,
        data::CatalogLabels {
            rows: vec![[TextKey(u32::MAX), TextKey(101)]; 32],
        },
    );
    assert!(Pack::from_store(&b.finish().unwrap(), manifest(), 1).is_err());
}

#[test]
fn presentation_wire_fields_booleans_and_external_references_are_checked() {
    let data = synthetic();
    let value = data.get(PULSE_LIGHTS).unwrap();
    let mut bytes = vec![];
    value.encode(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 88);
    assert_eq!(&bytes[..8], &[4, 0, 0, 0, 100, 0, 0, 0]);
    assert_eq!(&bytes[12..17], &[0, 0, 0, 0, 0]);
    bytes[16] = 2;
    assert!(PulseLights::decode(&mut Input(&bytes)).is_err());
    let mut pulse = value.clone();
    pulse.rows[0].period = 0;
    assert!(pulse.validate(PULSE_LIGHTS.id()).is_err());
    let mut appearance = data.get(APPEARANCE_MATERIALS).unwrap().clone();
    appearance.sign_back[0] = 65536;
    assert!(appearance.validate(APPEARANCE_MATERIALS.id()).is_err());
    let mut stars = data.get(STARS).unwrap().clone();
    stars.records[0] = [0.0; 4];
    assert!(stars.validate(STARS.id()).is_err());
    let materials = Materials {
        available: [false; 45],
    };
    assert!(materials.validate(MATERIALS.id()).is_err());
}

#[test]
fn economy_strings_double_bits_and_business_ids_are_bounded() {
    let data = synthetic();
    let mut out = vec![];
    data.get(CONSTRUCTION_ALLOWANCE)
        .unwrap()
        .encode(&mut out)
        .unwrap();
    assert_eq!(&out[..4], &(-12345i32).to_le_bytes());
    out.clear();
    data.get(CONSTRUCTION_PARAMETERS)
        .unwrap()
        .encode(&mut out)
        .unwrap();
    assert_eq!(&out[..8], &1.25f64.to_bits().to_le_bytes());
    assert_eq!(&out[8..16], &(-0.0f64).to_bits().to_le_bytes());
    assert!(Input(&f64::INFINITY.to_bits().to_le_bytes()).f64().is_err());
    out.clear();
    data.get(BUILDING_DEFAULTS)
        .unwrap()
        .encode(&mut out)
        .unwrap();
    assert_eq!(&out[..9], &[3, 0, 0, 0, 1, 14, 0, 0, 0]);
    out[4] = 255;
    assert!(BuildingDefaults::decode(&mut Input(&out)).is_err());
    out[4] = 1;
    out[5..9].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(BuildingDefaults::decode(&mut Input(&out)).is_err());

    let mut defs = data.get(BUSINESS_DEFINITIONS).unwrap().clone();
    defs.rows[2][0] = 44;
    assert!(defs.validate(BUSINESS_DEFINITIONS.id()).is_err());
}

#[test]
fn missing_reasons_and_affected_features_survive_without_payload() {
    for reason in [
        Absence::Missing,
        Absence::Ambiguous,
        Absence::Malformed,
        Absence::DependencyMissing,
        Absence::UnsupportedSchema,
    ] {
        let mut b = StoreBuilder::new(Report::default());
        b.declare(
            OFFER_RETRY,
            SourceId(0),
            0,
            vec![Requirement::Optional("AI offer retry")],
            vec![],
        )
        .unwrap();
        b.unavailable(OFFER_RETRY, reason).unwrap();
        let original = b.finish().unwrap();
        let mut pack = Pack::from_store(&original, manifest(), 1).unwrap();
        assert_eq!(pack.entries()[0].encoded_len, 0);
        let read = pack.to_store(Report::default()).unwrap();
        let failure = read.get(OFFER_RETRY).unwrap_err();
        assert_eq!(failure.reason, reason);
        assert_eq!(failure.affected, ["AI offer retry"]);
        assert_eq!(
            original.capabilities.snapshot(),
            read.capabilities.snapshot()
        );
        pack.manifest.missing[0].features = vec!["unrelated".into()];
        assert!(pack.to_store(Report::default()).is_err());
    }
}
#[test]
fn typed_reader_checks_schema_and_catalogue_references() {
    let original = synthetic();
    let mut pack = Pack::from_store(&original, manifest(), 1).unwrap();
    pack.entries[0].minor = 1;
    assert!(pack.to_store(Report::default()).is_err());
    pack.entries[0].minor = 0;
    pack.entries[0].key.major = 2;
    assert!(matches!(
        pack.to_store(Report::default()),
        Err(Error::Rebuild("known item major changed"))
    ));
    pack.entries[0].key.major = 1;
    pack.manifest.dependencies.push(Dependency {
        item: OFFER_RETRY.id().into(),
        requires: vec![Schema {
            key: ROAD_MOTION.id().into(),
            minor: 0,
            kind: 1,
        }],
    });
    assert!(pack.to_store(Report::default()).is_err());
    // A declared dependency cannot be omitted from a pack either.
    let mut codecs = catalogue();
    const DEPENDENCIES: &[ItemId] = &[data::transport::ROAD_MOTION.id()];
    codecs[0].dependencies = DEPENDENCIES;
    assert!(pack.load_store(Report::default(), &codecs).is_ok());
    pack.manifest.dependencies.clear();
    assert!(pack.load_store(Report::default(), &codecs).is_err());
}
#[test]
fn an_unencoded_registered_item_is_an_explicit_failure() {
    struct Unencoded;
    impl GameItem for Unencoded {}
    let key = ItemKey::new("invented", "unencoded", 1);
    let mut b = StoreBuilder::new(Report::default());
    b.declare(key, SourceId(0), 0, vec![], vec![]).unwrap();
    b.insert(key, Unencoded, false).unwrap();
    assert!(matches!(
        Pack::from_store(&b.finish().unwrap(), manifest(), 1),
        Err(Error::Invalid("item has no encoding"))
    ));
}
#[test]
fn unavailable_payloads_still_require_the_registered_rust_type() {
    struct WrongType;
    impl GameItem for WrongType {}
    let wrong: ItemKey<WrongType> = ItemKey::new("ai", "offer_retry", 1);
    let mut b = StoreBuilder::new(Report::default());
    b.declare(
        wrong,
        SourceId(0),
        0,
        vec![Requirement::Optional("AI offer retry")],
        vec![],
    )
    .unwrap();
    b.unavailable(wrong, Absence::Missing).unwrap();
    assert!(Pack::from_store(&b.finish().unwrap(), manifest(), 1).is_err());
}

#[test]
fn synthetic_extractor_declarations_all_have_pack_encodings() {
    let source = crate::game_data::tests::moved(713.0);
    let store = crate::executable::game_data::extract(&source.view(), Report::default()).unwrap();
    let pack = Pack::from_store(&store, manifest(), 1).unwrap();
    let read = pack.to_store(Report::default()).unwrap();
    equal(&store, &read);
}

#[test]
fn every_production_item_key_has_an_explicit_encoding() {
    // Scan source declarations as well as the runtime extraction path: even a
    // conditional subsystem cannot register a key unseen by the completeness gate.
    struct Keys(BTreeSet<Key>);
    impl<'ast> Visit<'ast> for Keys {
        fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
            if !item.attrs.iter().any(|a| a.path().is_ident("cfg") && matches!(&a.meta, syn::Meta::List(list) if list.tokens.to_string().contains("test"))) {
                syn::visit::visit_item_mod(self, item);
            }
        }
        fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
            if item.mac.path.is_ident("item") {
                // economy::item!(Type, KEY, "name", { fields }) declares a key.
                let tokens = item.mac.tokens.to_string();
                let name = tokens.split('"').nth(1).expect("literal economy key name");
                self.0.insert(Key {
                    namespace: "economy".into(),
                    name: name.into(),
                    major: 1,
                });
            }
            syn::visit::visit_item_macro(self, item);
        }
        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            if let syn::Expr::Path(path) = &*call.func {
                let names: Vec<_> = path
                    .path
                    .segments
                    .iter()
                    .map(|s| s.ident.to_string())
                    .collect();
                if names == ["ItemKey", "new"] {
                    let values: Vec<_> = call.args.iter().collect();
                    if let [
                        syn::Expr::Lit(ns),
                        syn::Expr::Lit(name),
                        syn::Expr::Lit(major),
                    ] = values.as_slice()
                        && let (syn::Lit::Str(ns), syn::Lit::Str(name), syn::Lit::Int(major)) =
                            (&ns.lit, &name.lit, &major.lit)
                    {
                        self.0.insert(Key {
                            namespace: ns.value(),
                            name: name.value(),
                            major: major.base10_parse().unwrap(),
                        });
                    }
                }
            }
            syn::visit::visit_expr_call(self, call);
        }
    }
    fn scan(path: &Path, keys: &mut Keys) {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, keys);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.file_stem().unwrap().to_string_lossy().contains("test")
            {
                keys.visit_file(&syn::parse_file(&std::fs::read_to_string(path).unwrap()).unwrap());
            }
        }
    }
    let mut keys = Keys(BTreeSet::new());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    keys.visit_file(
        &syn::parse_file(&std::fs::read_to_string(root.join("game_data.rs")).unwrap()).unwrap(),
    );
    scan(&root.join("game_data"), &mut keys);
    let encoded: BTreeSet<_> = catalogue().iter().map(|c| Key::from(c.id)).collect();
    let uncovered: Vec<_> = keys.0.difference(&encoded).collect();
    assert!(
        uncovered.is_empty(),
        "item keys without encodings: {uncovered:?}"
    );
    assert_eq!(keys.0, encoded, "stale codec without a key");
}

#[test]
#[ignore = "requires supplied original v1.4 executable; writes and deletes a private pack"]
fn original_store_pack_round_trip_is_item_by_item_equal() {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let original = crate::executable::game_data::extract(&image, Report::default()).unwrap();
    let mut metadata = manifest();
    let identity = Identity {
        sha256: Sha256::digest(&bytes).into(),
        length: bytes.len() as u64,
    };
    metadata.provenance.executable = identity.clone();
    metadata.provenance.sources[0].identity = identity;
    metadata.engine_commit = "private-round-trip".into();
    metadata.detected = Detection {
        version: "1.4".into(),
        confidence: Confidence::Known,
    };
    // The fixture runner must place scratch under /var/tmp. TempDir removes
    // the private generation on assertion unwind as well as successful return.
    let base = crate::fixtures::scratch("PACK_ITEM_ROUND_TRIP");
    assert!(
        base.starts_with("/var/tmp"),
        "private pack scratch must be under /var/tmp"
    );
    let directory = tempfile::Builder::new()
        .prefix("private-pack-")
        .tempdir_in(base)
        .unwrap();
    let lock = BuildLock::acquire(directory.path(), "private-round-trip").unwrap();
    let path = lock
        .write_store_generation("round-trip", &original, metadata, 1)
        .unwrap();
    drop(bytes);
    let read = Pack::open_store(&path, Report::default()).unwrap();
    equal(&original, &read);
    std::fs::remove_file(&path).unwrap();
    assert!(!path.exists());
}

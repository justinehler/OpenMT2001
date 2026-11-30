//! Invented bytes and metadata only. No original source is opened by this suite.
use super::*;
use std::fs;

fn key(name: &str) -> Key {
    Key {
        namespace: "toy".into(),
        name: name.into(),
        major: 1,
    }
}
fn item(name: &str) -> Item {
    Item {
        key: key(name),
        minor: 2,
        kind: 3,
        codec: 0,
        availability: Availability::Resolved,
        source_id: 7,
        method_id: 9,
        payload: vec![1, 7, 9, 13],
    }
}
fn manifest(count: u32) -> Manifest {
    let executable = Identity {
        sha256: [11; 32],
        length: 300,
    };
    Manifest {
        catalogue_revision: 1,
        extractor_revision: 2,
        engine_commit: "invented-commit".into(),
        detected: Detection {
            version: "unknown".into(),
            confidence: Confidence::Unknown,
        },
        provenance: Provenance {
            executable: executable.clone(),
            sources: vec![Source {
                id: 7,
                component: "executable".into(),
                identity: executable,
            }],
            locale: "en-test".into(),
            patches: vec![],
        },
        methods: vec![Method {
            id: 9,
            name: "invented".into(),
        }],
        item_count: count,
        missing: vec![],
        dependencies: vec![],
    }
}
fn encoded(names: &[&str]) -> Vec<u8> {
    Pack::encode(
        &manifest(names.len() as u32),
        &names.iter().map(|n| item(n)).collect::<Vec<_>>(),
    )
    .unwrap()
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}
fn put64(b: &mut [u8], at: usize, value: u64) {
    b[at..at + 8].copy_from_slice(&value.to_le_bytes());
}
fn put32(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn put16(b: &mut [u8], at: usize, value: u16) {
    b[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
fn directory(b: &[u8]) -> usize {
    u64_at(b, 24) as usize
}
fn rehash(b: &mut [u8]) {
    let hash = wire::digest(&b[PREFIX_LEN..]);
    b[64..96].copy_from_slice(&hash);
}
fn reject(mut b: Vec<u8>) {
    rehash(&mut b);
    assert!(Pack::decode(b).is_err());
}
fn patch_manifest(b: &[u8], change: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let end = directory(b);
    let mut value = serde_json::from_slice(&b[PREFIX_LEN..end]).unwrap();
    change(&mut value);
    let json = serde_json::to_vec(&value).unwrap();
    let delta = json.len() as i64 - (end - PREFIX_LEN) as i64;
    let mut result = b[..PREFIX_LEN].to_vec();
    result.extend(json);
    result.extend_from_slice(&b[end..]);
    let result_len = result.len() as u64;
    put64(&mut result, 16, result_len);
    put64(&mut result, 24, (end as i64 + delta) as u64);
    put64(
        &mut result,
        48,
        (end as i64 + delta - PREFIX_LEN as i64) as u64,
    );
    let mut at = directory(&result);
    for _ in 0..u32::from_le_bytes(result[56..60].try_into().unwrap()) {
        let record_len = u32::from_le_bytes(result[at..at + 4].try_into().unwrap()) as usize;
        let ns_len = u16::from_le_bytes(result[at + 4..at + 6].try_into().unwrap()) as usize;
        let name_at = at + 6 + ns_len;
        let name_len =
            u16::from_le_bytes(result[name_at..name_at + 2].try_into().unwrap()) as usize;
        let offset_at = name_at + 2 + name_len + 8;
        let offset = u64_at(&result, offset_at);
        if offset != 0 {
            put64(&mut result, offset_at, (offset as i64 + delta) as u64);
        }
        at += record_len;
    }
    rehash(&mut result);
    result
}
fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("pack-tests-")
        .tempdir_in(crate::fixtures::scratch("PACK_TESTS"))
        .unwrap()
}

#[test]
fn round_trip_sorted_present_derived_absent_and_empty_items() {
    let mut a = item("a");
    a.availability = Availability::Derived;
    let mut b = item("b");
    b.availability = Availability::Ambiguous;
    b.payload.clear();
    let mut c = item("c");
    c.payload.clear();
    let mut m = manifest(3);
    m.missing.push(Missing {
        key: b.key.clone(),
        reason: b.availability,
        features: vec!["toy.feature".into()],
    });
    let bytes = Pack::encode(&m, &[c.clone(), b.clone(), a.clone()]).unwrap();
    let pack = Pack::decode(bytes.clone()).unwrap();
    assert_eq!(pack.manifest(), &m);
    assert_eq!(
        pack.entries().iter().map(|e| &e.key).collect::<Vec<_>>(),
        vec![&a.key, &b.key, &c.key]
    );
    assert_eq!(pack.payload(&a.key).unwrap(), Some(a.payload.as_slice()));
    assert!(matches!(
        pack.payload(&b.key),
        Err(Error::Unavailable(Availability::Ambiguous))
    ));
    assert_eq!(pack.payload(&c.key).unwrap(), Some(&[][..]));
    assert_eq!(pack.payload(&key("unknown")).unwrap(), None);
    let temp = scratch();
    let path = temp.path().join("toy.omtdp");
    fs::write(&path, &bytes).unwrap();
    assert_eq!(Pack::open(&path).unwrap().bytes, bytes);
    let empty = Pack::decode(Pack::encode(&manifest(0), &[]).unwrap()).unwrap();
    assert!(empty.entries().is_empty());
}

#[test]
fn prefix_manifest_and_directory_wire_layout_are_pinned() {
    let b = encoded(&["a"]);
    let m = serde_json::to_vec(&manifest(1)).unwrap();
    // JSON uses named required fields and length delimitation from the prefix;
    // no BOM, NUL, extra length word, or platform-dependent structure dump.
    assert_eq!(&b[128..directory(&b)], m);
    assert_eq!(
        std::str::from_utf8(&m).unwrap(),
        r#"{"catalogue_revision":1,"extractor_revision":2,"engine_commit":"invented-commit","detected":{"version":"unknown","confidence":"unknown"},"provenance":{"executable":{"sha256":[11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11],"length":300},"sources":[{"id":7,"component":"executable","identity":{"sha256":[11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11,11],"length":300}}],"locale":"en-test","patches":[]},"methods":[{"id":9,"name":"invented"}],"item_count":1,"missing":[],"dependencies":[]}"#
    );
    assert!(std::str::from_utf8(&m).unwrap().starts_with(
        "{\"catalogue_revision\":1,\"extractor_revision\":2,\"engine_commit\":\"invented-commit\""
    ));
    let mut expected = Vec::from(*b"OMTDPACK");
    expected.extend(1u16.to_le_bytes());
    expected.extend(0u16.to_le_bytes());
    expected.extend(128u32.to_le_bytes());
    let start = 128 + m.len() as u64;
    let payload = start + 87;
    for value in [payload + 4, start, 87, 128, m.len() as u64] {
        expected.extend(value.to_le_bytes());
    }
    expected.extend(1u32.to_le_bytes());
    expected.extend(0u32.to_le_bytes());
    expected.extend(wire::digest(&b[128..]));
    expected.extend([0; 32]);
    assert_eq!(&b[..128], expected);
    let mut record = vec![
        87, 0, 0, 0, 3, 0, b't', b'o', b'y', 1, 0, b'a', 1, 0, 2, 0, 3, 0, 0, 0,
    ];
    record.extend(payload.to_le_bytes());
    record.extend(4u64.to_le_bytes());
    record.extend(4u64.to_le_bytes());
    // Independently computed SHA-256 over invented [1,7,9,13].
    record.extend([
        0xa8, 0x84, 0xf5, 0x09, 0xcb, 0x38, 0xe3, 0x73, 0x2a, 0x75, 0x30, 0xb7, 0xda, 0x9e, 0x48,
        0x5b, 0x51, 0xa0, 0x18, 0x28, 0xd5, 0x27, 0x59, 0x58, 0xec, 0x84, 0xb8, 0xea, 0x60, 0xe9,
        0x21, 0x54,
    ]);
    record.extend([0, 7, 0, 0, 0, 9, 0, 0, 0, 0, 0]);
    assert_eq!(&b[start as usize..payload as usize], record);
    assert_eq!(&b[payload as usize..], &[1, 7, 9, 13]);
}

#[test]
fn every_truncation_is_rejected_even_with_matching_whole_digest() {
    let b = encoded(&["a", "b"]);
    for len in 0..b.len() {
        let mut truncated = b[..len].to_vec();
        if len >= PREFIX_LEN {
            put64(&mut truncated, 16, len as u64);
            rehash(&mut truncated);
        }
        assert!(Pack::decode(truncated).is_err(), "length {len}");
    }
}

#[test]
fn independent_prefix_bounds_flags_and_reserved_bytes_are_checked() {
    let base = encoded(&["a"]);
    for at in [0, 12, 16, 24, 32, 40, 48, 56, 60, 96, 127] {
        let mut b = base.clone();
        b[at] ^= 1;
        assert!(Pack::decode(b).is_err(), "field {at}");
    }
    for at in [24, 32, 40, 48] {
        let mut b = base.clone();
        put64(&mut b, at, u64::MAX);
        reject(b);
    }
    for (at, value) in [
        (32, MAX_DIRECTORY as u64 + 1),
        (48, MAX_MANIFEST as u64 + 1),
        (48, 0),
    ] {
        let mut b = base.clone();
        put64(&mut b, at, value);
        reject(b);
    }
    let mut b = base.clone();
    put32(&mut b, 56, MAX_ITEMS as u32 + 1);
    reject(b);
    let mut b = base.clone();
    put32(&mut b, 56, 0);
    reject(b);
    let mut b = base.clone();
    b.push(0);
    let len = b.len() as u64;
    put64(&mut b, 16, len);
    reject(b);
    assert!(Pack::decode(vec![0; MAX_FILE as usize + 1]).is_err());
}

#[test]
fn whole_file_and_item_digests_are_both_required() {
    let base = encoded(&["a"]);
    let mut b = base.clone();
    let last = b.len() - 1;
    b[last] ^= 1;
    assert!(matches!(
        Pack::decode(b.clone()),
        Err(Error::Invalid("whole-file digest"))
    ));
    rehash(&mut b);
    assert!(matches!(
        Pack::decode(b),
        Err(Error::Invalid("item digest"))
    ));
    let mut b = base.clone();
    let at = directory(&b);
    b[at + 44] ^= 1;
    reject(b);
}

#[test]
fn overlapping_out_of_range_gapped_and_nonmonotonic_extents_are_rejected() {
    let base = encoded(&["a", "b"]);
    let at = directory(&base);
    let first = u64_at(&base, at + 20);
    for offset in [0, 127, first - 1, first, first + 3, first + 5, u64::MAX] {
        let mut b = base.clone();
        put64(&mut b, at + 87 + 20, offset);
        reject(b);
    }
    for (relative, value) in [
        (20, u64::MAX - 2),
        (28, u64::MAX),
        (28, MAX_ITEM + 1),
        (36, MAX_ITEM + 1),
        (36, 3),
    ] {
        let mut b = base.clone();
        put64(&mut b, at + relative, value);
        reject(b);
    }
}

#[test]
fn duplicate_unsorted_invalid_keys_and_record_extensions_are_rejected() {
    let base = encoded(&["a", "b"]);
    let at = directory(&base);
    for value in *b"a0" {
        let mut b = base.clone();
        b[at + 87 + 11] = value;
        reject(b);
    }
    for (relative, value) in [
        (4, 0),
        (4, 129),
        (9, 0),
        (10, b'/'),
        (6, 255),
        (76, 255),
        (85, 1),
    ] {
        let mut b = base.clone();
        b[at + relative] = value;
        reject(b);
    }
    for len in [0, 84, 86, 88, u32::MAX] {
        let mut b = base.clone();
        put32(&mut b, at, len);
        reject(b);
    }
    let mut b = base.clone();
    put16(&mut b, at + 12, 0);
    reject(b);
    for (relative, value) in [(77, 8), (81, 10)] {
        let mut b = base.clone();
        put32(&mut b, at + relative, value);
        reject(b);
    }
    assert!(Pack::encode(&manifest(2), &[item("a"), item("a")]).is_err());
    for name in ["", ".", "..", "a/b", "a\\b", "a:b", "a b", "é"] {
        assert!(Pack::encode(&manifest(1), &[item(name)]).is_err());
    }
    assert!(Pack::encode(&manifest(1), &[item(&"a".repeat(MAX_IDENTITY + 1))]).is_err());
}

#[test]
fn unknown_codecs_are_checked_then_fail_only_requested_items() {
    let mut b = encoded(&["a", "b"]);
    let at = directory(&b);
    put16(&mut b, at + 18, 17);
    rehash(&mut b);
    let pack = Pack::decode(b.clone()).unwrap();
    assert!(matches!(
        pack.payload(&key("a")),
        Err(Error::UnsupportedCodec(17))
    ));
    assert_eq!(pack.payload(&key("b")).unwrap(), Some(&[1, 7, 9, 13][..]));
    let last = b.len() - 5;
    b[last] ^= 1;
    reject(b);
    let mut a = item("a");
    a.codec = 17;
    assert!(matches!(
        Pack::encode(&manifest(1), &[a]),
        Err(Error::UnsupportedCodec(17))
    ));
}

#[test]
fn total_decoded_limit_applies_even_to_skipped_codecs() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let mut b = encoded(&names);
    let at = directory(&b);
    for i in 0..names.len() {
        put16(&mut b, at + i * 87 + 18, 17);
        put64(&mut b, at + i * 87 + 36, MAX_ITEM);
    }
    reject(b);
    let items = vec![item("a"); MAX_ITEMS + 1];
    assert!(Pack::encode(&manifest(items.len() as u32), &items).is_err());
    let mut a = item("a");
    a.payload = vec![0; MAX_ITEM as usize + 1];
    assert!(Pack::encode(&manifest(1), &[a]).is_err());
}

#[test]
fn missing_records_must_match_reason_features_and_zero_extents() {
    for reason in [
        Availability::Missing,
        Availability::Ambiguous,
        Availability::Malformed,
        Availability::DependencyMissing,
        Availability::UnsupportedSchema,
    ] {
        let mut a = item("a");
        a.availability = reason;
        a.payload.clear();
        let mut m = manifest(1);
        m.missing.push(Missing {
            key: a.key.clone(),
            reason,
            features: vec!["toy.feature".into()],
        });
        let b = Pack::encode(&m, &[a.clone()]).unwrap();
        let at = directory(&b);
        let pack = Pack::decode(b.clone()).unwrap();
        let e = &pack.entries()[0];
        assert_eq!(
            (e.offset, e.encoded_len, e.decoded_len, e.sha256),
            (0, 0, 0, [0; 32])
        );
        for relative in [20, 28, 36, 44] {
            let mut bad = b.clone();
            bad[at + relative] = 1;
            reject(bad);
        }
        for change in 0..5 {
            let bad = patch_manifest(&b, |v| match change {
                0 => v["missing"] = serde_json::json!([]),
                1 => v["missing"][0]["reason"] = serde_json::json!("resolved"),
                2 => v["missing"][0]["features"] = serde_json::json!([]),
                3 => v["missing"][0]["key"]["name"] = serde_json::json!("unknown"),
                _ => {
                    v["missing"][0]["features"] = serde_json::json!(["toy.feature", "toy.feature"])
                }
            });
            assert!(Pack::decode(bad).is_err());
        }
        a.payload.push(1);
        assert!(Pack::encode(&m, &[a]).is_err());
    }
    let b = encoded(&["a"]);
    let bad = patch_manifest(
        &b,
        |v| {
            v["missing"] =
                serde_json::json!([{"key":key("a"),"reason":"missing","features":["toy.feature"]}])
        },
    );
    assert!(Pack::decode(bad).is_err());
}

#[test]
fn strict_manifest_grammar_and_provenance_references() {
    let base = encoded(&["a"]);
    for change in 0..15 {
        let b = patch_manifest(&base, |v| match change {
            0 => v["mandatory_future_field"] = serde_json::json!(1),
            1 => v["item_count"] = serde_json::json!(2),
            2 => v["catalogue_revision"] = serde_json::json!(0),
            3 => v["extractor_revision"] = serde_json::json!(0),
            4 => v["provenance"]["locale"] = serde_json::json!("/local/path"),
            5 => v["provenance"]["patches"] = serde_json::json!([8]),
            6 => v["provenance"]["patches"] = serde_json::json!([7, 7]),
            7 => {
                let s = v["provenance"]["sources"][0].clone();
                v["provenance"]["sources"].as_array_mut().unwrap().push(s);
            }
            8 => {
                let m = v["methods"][0].clone();
                v["methods"].as_array_mut().unwrap().push(m);
            }
            9 => v["methods"] = serde_json::json!([]),
            10 => v["detected"]["confidence"] = serde_json::json!("future"),
            11 => v["engine_commit"] = serde_json::json!("a".repeat(MAX_IDENTITY + 1)),
            12 => v
                .as_object_mut()
                .unwrap()
                .remove("detected")
                .map(|_| ())
                .unwrap(),
            13 => v["provenance"]["sources"][0]["identity"]["sha256"] = serde_json::json!([0, 1]),
            _ => v["provenance"]["executable"]["length"] = serde_json::json!(301),
        });
        assert!(Pack::decode(b).is_err(), "mutation {change}");
    }
    let mut b = base.clone();
    b[128] = 255;
    reject(b);
    let mut b = base;
    b[128] = b'[';
    reject(b);
}

#[test]
fn schema_dependencies_are_bounded_declared_versioned_and_acyclic() {
    let mut m = manifest(2);
    let a = item("a");
    let b = item("b");
    m.dependencies.push(Dependency {
        item: a.key.clone(),
        requires: vec![Schema {
            key: b.key.clone(),
            minor: 2,
            kind: 3,
        }],
    });
    let bytes = Pack::encode(&m, &[a.clone(), b.clone()]).unwrap();
    assert!(Pack::decode(bytes.clone()).is_ok());
    for change in 0..6 {
        let bad = patch_manifest(&bytes, |v| match change {
            0 => v["dependencies"][0]["item"]["name"] = serde_json::json!("unknown"),
            1 => v["dependencies"][0]["requires"][0]["key"]["name"] = serde_json::json!("unknown"),
            2 => v["dependencies"][0]["requires"][0]["minor"] = serde_json::json!(3),
            3 => v["dependencies"][0]["requires"][0]["kind"] = serde_json::json!(4),
            4 => v["dependencies"][0]["requires"][0]["key"]["name"] = serde_json::json!("a"),
            _ => {
                let dep = v["dependencies"][0].clone();
                v["dependencies"].as_array_mut().unwrap().push(dep);
            }
        });
        assert!(Pack::decode(bad).is_err());
    }
    let mut absent = b;
    absent.availability = Availability::Missing;
    absent.payload.clear();
    m.missing.push(Missing {
        key: absent.key.clone(),
        reason: absent.availability,
        features: vec!["toy.feature".into()],
    });
    assert!(Pack::encode(&m, &[a, absent]).is_err());
}

fn requirements(m: &Manifest) -> Requirements {
    Requirements {
        catalogue_revision: m.catalogue_revision,
        extractor_revision: m.extractor_revision,
        provenance: m.provenance.clone(),
        items: vec![Schema {
            key: key("a"),
            minor: 2,
            kind: 3,
        }],
    }
}
#[test]
fn compatibility_uses_revisions_schemas_and_provenance_not_engine_commit_or_source_io() {
    let m = manifest(1);
    let mut m2 = m.clone();
    m2.engine_commit = "next-invented-commit".into();
    let pack = Pack::decode(Pack::encode(&m2, &[item("a")]).unwrap()).unwrap();
    let req = requirements(&m);
    pack.check_compatible(&req).unwrap();
    for change in 0..10 {
        let mut bad = req.clone();
        match change {
            0 => bad.catalogue_revision += 1,
            1 => bad.extractor_revision += 1,
            2 => bad.provenance.locale = "other".into(),
            3 => bad.provenance.executable.sha256[0] ^= 1,
            4 => bad.provenance.sources[0].identity.length += 1,
            5 => bad.provenance.patches.push(7),
            6 => bad.items[0].key.major += 1,
            7 => bad.items[0].minor += 1,
            8 => bad.items[0].kind += 1,
            _ => bad.items[0].key.name = "unknown".into(),
        };
        assert!(pack.check_compatible(&bad).is_err());
    }
    let mut older = req;
    older.items[0].minor = 0;
    pack.check_compatible(&older).unwrap();
    let mut added = item("optional");
    added.key.major = 99;
    added.minor = 99;
    let pack = Pack::decode(Pack::encode(&manifest(2), &[item("a"), added]).unwrap()).unwrap();
    pack.check_compatible(&requirements(&m)).unwrap();
}

#[test]
fn future_container_versions_are_left_untouched_and_never_overwritten() {
    let temp = scratch();
    let path = temp.path().join("pack-future.omtdp");
    for (major, minor) in [(2, 0), (1, 1), (0, 0)] {
        let mut b = encoded(&["a"]);
        put16(&mut b, 8, major);
        put16(&mut b, 10, minor);
        fs::write(&path, &b).unwrap();
        assert!(matches!(
            Pack::open(&path),
            Err(Error::UnsupportedContainer { .. })
        ));
        assert_eq!(fs::read(&path).unwrap(), b);
        let lock = BuildLock::acquire(temp.path(), "test-owner").unwrap();
        assert!(
            lock.write_generation("future", &manifest(1), &[item("a")])
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), b);
        drop(lock);
    }
}

#[test]
fn exclusive_build_lock_reports_owner_and_releases_on_drop() {
    let temp = scratch();
    let lock = BuildLock::acquire(temp.path(), "test-owner").unwrap();
    assert!(
        matches!(BuildLock::acquire(temp.path(),"second"),Err(Error::Busy(owner)) if owner=="test-owner")
    );
    drop(lock);
    let next = BuildLock::acquire(temp.path(), "second").unwrap();
    assert!(
        next.write_generation("../escape", &manifest(1), &[item("a")])
            .is_err()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(temp.path().join("pack-build.lock"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn interruption_disk_error_and_failed_readback_preserve_old_generation_and_config() {
    let temp = scratch();
    let lock = BuildLock::acquire(temp.path(), "test-owner").unwrap();
    let old = lock
        .write_generation("old", &manifest(1), &[item("a")])
        .unwrap();
    let bytes = fs::read(&old).unwrap();
    let config = temp.path().join("config.json");
    fs::write(&config, b"{\"generation\":\"old\",\"unknown\":17}").unwrap();
    // Both a simulated interruption and an I/O failure before publication leave
    // the previous generation readable. Readback corruption fails too.
    for stage in 0..5 {
        assert!(
            generation::fault_write(&lock, "new", &manifest(1), &[item("a")], stage, false)
                .is_err()
        );
    }
    assert!(
        generation::fault_write(&lock, "new", &manifest(1), &[item("a")], usize::MAX, true)
            .is_err()
    );
    assert_eq!(fs::read(&old).unwrap(), bytes);
    Pack::open(&old).unwrap();
    assert!(!temp.path().join("pack-new.omtdp").exists());
    assert!(!fs::read_dir(temp.path()).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".omtdp-attempt-")
    }));
    let new = lock
        .write_generation("new", &manifest(1), &[item("a")])
        .unwrap();
    Pack::open(&new).unwrap();
    // Container publication does not change config. A failed later setup commit
    // can retain this unreferenced generation while the old one remains usable.
    assert_eq!(
        fs::read(&config).unwrap(),
        b"{\"generation\":\"old\",\"unknown\":17}"
    );
    assert_eq!(fs::read(&old).unwrap(), bytes);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(new).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn read_size_checks_happen_before_large_allocation() {
    let temp = scratch();
    let path = temp.path().join("oversize.omtdp");
    let f = fs::File::create(&path).unwrap();
    f.set_len(MAX_FILE + 1).unwrap();
    assert!(Pack::open(&path).is_err());
    drop(f);
    fs::write(&path, b"short").unwrap();
    assert!(Pack::open(&path).is_err());
}

#[test]
fn manifest_collection_directory_and_serialized_byte_limits_are_enforced() {
    for collection in 0..5 {
        let mut m = manifest(1);
        match collection {
            0 => m.provenance.sources = vec![m.provenance.sources[0].clone(); MAX_ITEMS + 1],
            1 => m.methods = vec![m.methods[0].clone(); MAX_ITEMS + 1],
            2 => m.provenance.patches = vec![7; MAX_ITEMS + 1],
            3 => {
                m.dependencies = vec![
                    Dependency {
                        item: key("a"),
                        requires: vec![]
                    };
                    MAX_ITEMS + 1
                ]
            }
            _ => {
                m.missing = vec![
                    Missing {
                        key: key("a"),
                        reason: Availability::Missing,
                        features: vec![]
                    };
                    MAX_ITEMS + 1
                ]
            }
        }
        assert!(matches!(
            Pack::encode(&m, &[item("a")]),
            Err(Error::Invalid("manifest record limit"))
        ));
    }
    let mut m = manifest(1);
    m.methods.extend((10..10_010).map(|id| Method {
        id,
        name: "x".repeat(MAX_IDENTITY),
    }));
    assert!(Pack::encode(&m, &[item("a")]).is_err());
    let items: Vec<_> = (0..MAX_ITEMS)
        .map(|i| {
            let mut a = item(&format!("{i:0128}"));
            a.key.namespace = "x".repeat(MAX_IDENTITY);
            a.payload.clear();
            a
        })
        .collect();
    assert!(matches!(
        Pack::encode(&manifest(MAX_ITEMS as u32), &items),
        Err(Error::Invalid("directory or payload size limit"))
    ));
}

#[test]
fn required_dependency_codec_is_checked_transitively() {
    let mut m = manifest(3);
    for (owner, target) in [("a", "b"), ("b", "c")] {
        m.dependencies.push(Dependency {
            item: key(owner),
            requires: vec![Schema {
                key: key(target),
                minor: 2,
                kind: 3,
            }],
        });
    }
    let mut bytes = Pack::encode(&m, &[item("a"), item("b"), item("c")]).unwrap();
    let at = directory(&bytes);
    put16(&mut bytes, at + 2 * 87 + 18, 17);
    rehash(&mut bytes);
    let pack = Pack::decode(bytes).unwrap();
    assert!(pack.payload(&key("a")).is_ok());
    assert!(matches!(
        pack.check_compatible(&requirements(&m)),
        Err(Error::UnsupportedCodec(17))
    ));
}

#[test]
fn duplicate_missing_records_and_dependency_edges_are_rejected() {
    let mut a = item("a");
    a.availability = Availability::Missing;
    a.payload.clear();
    let mut m = manifest(1);
    m.missing = vec![
        Missing {
            key: a.key.clone(),
            reason: a.availability,
            features: vec!["toy.feature".into()]
        };
        2
    ];
    assert!(Pack::encode(&m, std::slice::from_ref(&a)).is_err());
    m.missing.truncate(1);
    m.missing[0].features = vec!["toy.feature".into(); MAX_ITEMS + 1];
    assert!(Pack::encode(&m, &[a]).is_err());
    let mut m = manifest(2);
    m.dependencies = vec![Dependency {
        item: key("a"),
        requires: vec![
            Schema {
                key: key("b"),
                minor: 2,
                kind: 3
            };
            2
        ],
    }];
    assert!(Pack::encode(&m, &[item("a"), item("b")]).is_err());
    m.dependencies = vec![
        Dependency {
            item: key("a"),
            requires: vec![Schema {
                key: key("b"),
                minor: 2,
                kind: 3,
            }],
        },
        Dependency {
            item: key("b"),
            requires: vec![Schema {
                key: key("a"),
                minor: 2,
                kind: 3,
            }],
        },
    ];
    assert!(Pack::encode(&m, &[item("a"), item("b")]).is_err());
}

#[test]
fn arbitrary_untrusted_mutations_do_not_panic() {
    let base = encoded(&["a", "b"]);
    let mut state = 71u64;
    for _ in 0..2048 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut bytes = base.clone();
        let at = (state as usize) % bytes.len();
        bytes[at] ^= (state >> 32) as u8;
        rehash(&mut bytes);
        assert!(std::panic::catch_unwind(|| Pack::decode(bytes)).is_ok());
    }
}

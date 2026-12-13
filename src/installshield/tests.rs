use super::*;
use std::collections::HashMap;
use std::io::Cursor;

#[derive(Clone)]
struct Memory(HashMap<String, Vec<u8>>);
impl Source for Memory {
    fn open(&self, name: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        Ok(Box::new(Cursor::new(
            self.0
                .get(name)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?
                .as_slice(),
        )))
    }
}
fn put16(b: &mut [u8], at: usize, n: u16) {
    b[at..at + 2].copy_from_slice(&n.to_le_bytes());
}
fn put32(b: &mut [u8], at: usize, n: u32) {
    b[at..at + 4].copy_from_slice(&n.to_le_bytes());
}
fn put64(b: &mut [u8], at: usize, n: u64) {
    b[at..at + 8].copy_from_slice(&n.to_le_bytes());
}
fn common(b: &mut [u8]) {
    put32(b, 0, 0x28635349);
    put32(b, 4, 0x0100600c);
}
fn string(b: &mut Vec<u8>, s: &[u8]) -> u32 {
    let at = b.len() as u32;
    b.extend_from_slice(s);
    b.push(0);
    at
}

// Fully synthetic IS6 wire format: one group, one component, one file.
fn fixture(
    name: impl AsRef<[u8]>,
    directory: impl AsRef<[u8]>,
    payload: &[u8],
    compressed: bool,
    obfuscated: bool,
    split: Option<usize>,
) -> Memory {
    let mut stored = Vec::new();
    if compressed {
        for part in payload.chunks(32768) {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(part).unwrap();
            let encoded = encoder.finish().unwrap();
            stored.extend_from_slice(&(encoded.len() as u16).to_le_bytes());
            stored.extend_from_slice(&encoded);
        }
    } else {
        stored.extend_from_slice(payload);
    }
    if obfuscated {
        for (i, b) in stored.iter_mut().enumerate() {
            *b = b.wrapping_add((i % 0x47) as u8).rotate_left(2) ^ 0xd5;
        }
    }
    let mut descriptor = vec![0; 1024];
    put32(&mut descriptor, 12, 1024);
    put32(&mut descriptor, 28, 1);
    put32(&mut descriptor, 40, 1);
    put32(&mut descriptor, 44, 4);
    put32(&mut descriptor, 0x3e, 0x280);
    put32(&mut descriptor, 0x284, 0x290);
    put32(&mut descriptor, 0x290, 0x380);
    descriptor[0x380..0x386].copy_from_slice(b"Assets");
    put32(&mut descriptor, 0x15a, 0x2c0);
    put32(&mut descriptor, 0x2c4, 0x2d0);
    put32(&mut descriptor, 0x2d0, 0x390);
    descriptor[0x390..0x394].copy_from_slice(b"Base");
    put16(&mut descriptor, 0x2d0 + 0x6f, 1);
    put32(&mut descriptor, 0x2d0 + 0x71, 0x370);
    put32(&mut descriptor, 0x370, 0x380);
    let mut table = vec![0; 4 + 87];
    let dir_at = string(&mut table, directory.as_ref());
    put32(&mut table, 0, dir_at);
    let name_at = string(&mut table, name.as_ref());
    put32(&mut table, 4 + 58, name_at);
    put16(
        &mut table,
        4,
        u16::from(compressed) * 4 + u16::from(obfuscated) * 2 + u16::from(split.is_some()),
    );
    put64(&mut table, 4 + 2, payload.len() as u64);
    put64(&mut table, 4 + 10, stored.len() as u64);
    put64(&mut table, 4 + 18, 84);
    table[4 + 26..4 + 42].copy_from_slice(&Md5::digest(payload));
    put16(&mut table, 4 + 85, 1);
    put32(&mut descriptor, 20, table.len() as u32);
    put32(&mut descriptor, 24, table.len() as u32);
    let mut header = vec![0; 512];
    common(&mut header);
    put32(&mut header, 12, 512);
    put32(&mut header, 16, descriptor.len() as u32);
    header.extend(descriptor);
    header.extend(table);
    let mut objects = HashMap::from([("data1.hdr".into(), header)]);
    let parts: Vec<&[u8]> = match split {
        Some(at) => vec![&stored[..at], &stored[at..]],
        None => vec![&stored],
    };
    for (i, part) in parts.iter().enumerate() {
        let mut volume = vec![0; 84];
        common(&mut volume);
        put64(&mut volume, 20, 84);
        put64(&mut volume, 36, 84);
        put64(&mut volume, 52, part.len() as u64);
        put64(&mut volume, 60, 84);
        put64(&mut volume, 76, part.len() as u64);
        put64(&mut volume, 44, part.len() as u64);
        put64(&mut volume, 68, part.len() as u64);
        volume.extend_from_slice(part);
        objects.insert(format!("data{}.cab", i + 1), volume);
    }
    Memory(objects)
}

#[test]
fn stored_compressed_obfuscated_and_split_streams() {
    let payload: Vec<u8> = (0..100000).map(|n| (n * 29) as u8).collect();
    for compressed in [false, true] {
        for obfuscated in [false, true] {
            for split in [None, Some(1), Some(77)] {
                let cab = Cabinet::open(fixture(
                    "sample.bin",
                    "nested\\folder",
                    &payload,
                    compressed,
                    obfuscated,
                    split,
                ))
                .unwrap();
                assert_eq!(cab.components()[0].file_groups, ["Assets"]);
                assert_eq!(cab.file_groups()[0].expanded_bytes, payload.len() as u64);
                let plan = cab.plan(Selection::Components(&["Base"])).unwrap();
                assert_eq!(plan.total_bytes, payload.len() as u64);
                let mut output = Vec::new();
                cab.extract_file(0, &mut output).unwrap();
                assert_eq!(output, payload);
            }
        }
    }
}

#[test]
fn rejects_paths_offsets_cycles_and_resource_limits() {
    for name in [
        "../escape",
        "/absolute",
        "..",
        "C:drive",
        "a\\b",
        "a/b",
        "CON.txt",
        "trailing.",
    ] {
        assert!(
            Cabinet::open(fixture(name, "", b"x", false, false, None)).is_err(),
            "{name}"
        );
    }
    for dir in [
        "../escape",
        "\\absolute",
        "/absolute",
        "a\\..\\b",
        "C:\\drive",
        "a//b",
    ] {
        assert!(
            Cabinet::open(fixture("file", dir, b"x", false, false, None)).is_err(),
            "{dir}"
        );
    }
    for (at, value) in [
        (12, u32::MAX),
        (512 + 12, u32::MAX),
        (512 + 28, u32::MAX),
        (512 + 44, u32::MAX),
        (512 + 0x288, 0x280),
        (512 + 1024 + 4 + 58, u32::MAX),
    ] {
        let mut source = fixture("file", "", b"x", false, false, None);
        put32(source.0.get_mut("data1.hdr").unwrap(), at, value);
        assert!(Cabinet::open(source).is_err(), "offset {at}");
    }
    let limits = Limits {
        max_file_bytes: 0,
        ..Limits::default()
    };
    assert!(Cabinet::with_limits(fixture("file", "", b"x", false, false, None), limits).is_err());
    let cab = Cabinet::open(fixture("file", "", b"x", false, false, None)).unwrap();
    assert!(cab.plan(Selection::Files(&[8])).is_err());
    assert!(cab.plan(Selection::Groups(&["absent"])).is_err());
}

#[test]
fn truncated_headers_and_payloads_never_panic() {
    let source = fixture("file", "", b"a synthetic payload", true, false, Some(1));
    let original = &source.0["data1.hdr"];
    for length in 0..original.len() {
        let mut broken = source.clone();
        broken
            .0
            .insert("data1.hdr".into(), original[..length].to_vec());
        assert!(Cabinet::open(broken).is_err(), "header length {length}");
    }
    for volume in ["data1.cab", "data2.cab"] {
        for length in 0..source.0[volume].len() {
            let mut broken = source.clone();
            broken.0.get_mut(volume).unwrap().truncate(length);
            let cab = Cabinet::open(broken).unwrap();
            assert!(
                cab.extract_file(0, io::sink()).is_err(),
                "{volume} length {length}"
            );
        }
    }
}

#[test]
fn checksum_and_size_errors_do_not_publish_and_retry_is_clean() {
    let scratch = crate::fixtures::ScratchDirectory::new("INSTALLSHIELD_TEST");
    let mut source = fixture("file", "", b"synthetic", false, false, None);
    source.0.get_mut("data1.cab").unwrap()[84] ^= 1;
    let cab = Cabinet::open(source).unwrap();
    assert!(
        cab.extract_to(&scratch.0, Selection::All, |_| true)
            .is_err()
    );
    assert_eq!(
        std::fs::read_dir(scratch.0.join("Assets")).unwrap().count(),
        0
    );
    let cab = Cabinet::open(fixture("file", "", b"synthetic", true, true, Some(1))).unwrap();
    let mut first = true;
    assert!(
        cab.extract_to(&scratch.0, Selection::All, |event| {
            if first {
                first = false;
                assert_eq!(event.total_bytes, 9);
                assert_eq!(event.completed_bytes, 0);
                true
            } else {
                false
            }
        })
        .is_err()
    );
    assert_eq!(
        std::fs::read_dir(scratch.0.join("Assets")).unwrap().count(),
        0
    );
    for _ in 0..2 {
        cab.extract_to(&scratch.0, Selection::All, |_| true)
            .unwrap();
    }
    assert_eq!(
        std::fs::read(scratch.0.join("Assets/file")).unwrap(),
        b"synthetic"
    );
    let mut source = fixture("file", "", b"synthetic", true, false, None);
    put64(
        source.0.get_mut("data1.hdr").unwrap(),
        512 + 1024 + 4 + 2,
        1,
    );
    assert!(
        Cabinet::open(source)
            .unwrap()
            .extract_file(0, io::sink())
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn refuses_output_symlinks_and_source_overlap() {
    let scratch = crate::fixtures::ScratchDirectory::new("INSTALLSHIELD_TEST");
    let outside = crate::fixtures::ScratchDirectory::new("INSTALLSHIELD_TEST");
    std::os::unix::fs::symlink(&outside.0, scratch.0.join("Assets")).unwrap();
    let cab = Cabinet::open(fixture("file", "", b"x", false, false, None)).unwrap();
    assert!(
        cab.extract_to(&scratch.0, Selection::All, |_| true)
            .is_err()
    );
    assert!(!outside.0.join("file").exists());
    let source = DirectorySource::new(&scratch.0).unwrap();
    assert!(source.check_destination(&scratch.0.join("output")).is_err());
    let source_path = scratch.0.join("source");
    std::fs::create_dir(&source_path).unwrap();
    let source = DirectorySource::new(source_path).unwrap();
    assert!(
        source
            .check_destination(&scratch.0.join("new-sibling/child"))
            .is_ok()
    );
}

fn compare_fixture(source_name: &str, expected_name: &str, groups: &[&str]) {
    let source = crate::fixtures::path(source_name);
    let expected = crate::fixtures::path(expected_name);
    let cab = Cabinet::open(DirectorySource::new(source).unwrap()).unwrap();
    for component in cab.components() {
        eprintln!("component {}: {:?}", component.name, component.file_groups);
    }
    let selection = Selection::Groups(groups);
    let plan = cab.plan(selection).unwrap();
    let scratch = crate::fixtures::ScratchDirectory::new("INSTALLSHIELD_ORIGINAL");
    cab.extract_to(&scratch.0, selection, |_| true).unwrap();
    let mut identical = 0;
    let mut differing = 0;
    for file in &plan.files {
        let extracted = std::fs::read(scratch.0.join(&file.relative_path)).unwrap();
        match std::fs::read(expected.join(&file.relative_path)) {
            Ok(original) if original == extracted => identical += 1,
            _ => {
                differing += 1;
                eprintln!("differing/missing: {}", file.relative_path.display());
            }
        }
    }
    // Check both directions, including expected files accidentally omitted by
    // metadata/group selection. Only the requested engine input groups count.
    fn walk(root: &Path, at: &Path, listed: &HashSet<PathBuf>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, listed);
            } else {
                assert!(
                    listed.contains(path.strip_prefix(root).unwrap()),
                    "unlisted preserved file: {}",
                    path.display()
                );
            }
        }
    }
    let listed = plan.files.iter().map(|f| f.relative_path.clone()).collect();
    for group in groups {
        walk(&expected, &expected.join(group), &listed);
    }
    eprintln!(
        "{source_name}: compared {}, identical {identical}, differing {differing}",
        plan.files.len()
    );
    assert_eq!(differing, 0);
}

#[test]
#[ignore = "requires INSTALLSHIELD_DISC (OPENMT2001_INSTALLSHIELD_DISC) and INSTALLER fixtures"]
fn original_disc_matches_preserved_extraction() {
    compare_fixture(
        "INSTALLSHIELD_DISC",
        "INSTALLER",
        &["Standard", "US", "parameters", "scripts"],
    );
}
#[test]
#[ignore = "requires INSTALLSHIELD_PATCH and INSTALLSHIELD_PATCH_PAYLOAD fixture overrides"]
fn original_patch_matches_preserved_extraction() {
    compare_fixture(
        "INSTALLSHIELD_PATCH",
        "INSTALLSHIELD_PATCH_PAYLOAD",
        &["Essential", "US", "EURO1", "EURO2"],
    );
}

fn two_files() -> Memory {
    let mut source = fixture("first", "", b"synthetic alias", true, false, None);
    let hdr = source.0.get_mut("data1.hdr").unwrap();
    let table = hdr.split_off(1536);
    let mut new = table[..91].to_vec();
    new.extend_from_slice(&table[4..91]);
    new.extend_from_slice(&table[91..]);
    let get32 = |at| u32::from_le_bytes(table[at..at + 4].try_into().unwrap());
    put32(&mut new, 0, get32(0) + 87);
    put32(&mut new, 4 + 58, get32(4 + 58) + 87);
    let name = string(&mut new, b"second");
    put32(&mut new, 91 + 58, name);
    new[91 + 84] = 1; // Descriptor 1 aliases descriptor 0.
    put32(hdr, 512 + 40, 2);
    put32(hdr, 512 + 0x290 + 26, 1);
    put32(hdr, 512 + 20, new.len() as u32);
    put32(hdr, 512 + 24, new.len() as u32);
    hdr.extend(new);
    put32(source.0.get_mut("data1.cab").unwrap(), 32, 1);
    source
}

#[test]
fn aliases_cycles_duplicate_paths_and_invalid_placeholders() {
    let source = two_files();
    let cab = Cabinet::open(source.clone()).unwrap();
    assert_eq!(cab.plan(Selection::All).unwrap().files.len(), 2);
    let mut output = Vec::new();
    cab.extract_file(1, &mut output).unwrap();
    assert_eq!(output, b"synthetic alias");
    let mut cyclic = source.clone();
    let hdr = cyclic.0.get_mut("data1.hdr").unwrap();
    hdr[1536 + 4 + 84] = 1;
    put32(hdr, 1536 + 4 + 76, 1);
    assert!(Cabinet::open(cyclic).is_err());
    let mut duplicate = source;
    let hdr = duplicate.0.get_mut("data1.hdr").unwrap();
    let first_name = hdr[1536 + 4 + 58..1536 + 4 + 62].to_vec();
    hdr[1536 + 91 + 58..1536 + 91 + 62].copy_from_slice(&first_name);
    assert!(
        Cabinet::open(duplicate)
            .unwrap()
            .plan(Selection::All)
            .is_err()
    );
    let mut placeholder = fixture("file", "http://invalid.example/", b"x", false, false, None);
    put16(placeholder.0.get_mut("data1.hdr").unwrap(), 1536 + 4, 8);
    let cab = Cabinet::open(placeholder).unwrap();
    assert!(cab.plan(Selection::All).unwrap().files.is_empty());
    assert!(cab.extract_file(0, io::sink()).is_err());
    assert!(cab.plan(Selection::Files(&[0])).is_err());
}

#[test]
fn empty_files_preflight_cancellation_limits_and_bad_volume_offsets() {
    let scratch = crate::fixtures::ScratchDirectory::new("INSTALLSHIELD_TEST");
    let cab = Cabinet::open(fixture("empty", "", b"", false, false, None)).unwrap();
    let missing = scratch.0.join("never-created");
    assert!(cab.extract_to(&missing, Selection::All, |_| false).is_err());
    assert!(!missing.exists());
    cab.extract_to(&scratch.0, Selection::All, |_| true)
        .unwrap();
    assert_eq!(
        std::fs::metadata(scratch.0.join("Assets/empty"))
            .unwrap()
            .len(),
        0
    );
    let limits = Limits {
        max_total_bytes: 1,
        ..Limits::default()
    };
    let cab = Cabinet::with_limits(
        fixture("file", "", b"too large", false, false, None),
        limits,
    )
    .unwrap();
    assert!(cab.plan(Selection::All).is_err());
    let mut bad = fixture("file", "", b"x", false, false, None);
    put64(bad.0.get_mut("data1.hdr").unwrap(), 1536 + 4 + 18, u64::MAX);
    assert!(
        Cabinet::open(bad)
            .unwrap()
            .extract_file(0, io::sink())
            .is_err()
    );
    let mut bad = fixture("file", "", b"abc", false, false, Some(1));
    put64(bad.0.get_mut("data1.cab").unwrap(), 68, 99);
    assert!(
        Cabinet::open(bad)
            .unwrap()
            .extract_file(0, io::sink())
            .is_err()
    );
}

#[test]
fn bounded_mutations_do_not_panic() {
    let source = fixture(
        "file",
        "",
        b"synthetic mutation target",
        true,
        true,
        Some(1),
    );
    for name in ["data1.hdr", "data1.cab", "data2.cab"] {
        for at in 0..source.0[name].len() {
            let mut mutated = source.clone();
            mutated.0.get_mut(name).unwrap()[at] ^= 0xff;
            if let Ok(cab) = Cabinet::open(mutated) {
                let _ = cab.extract_file(0, io::sink());
            }
        }
    }
}

#[test]
fn unicode_header_and_incomplete_or_oversized_deflate() {
    let mut source = fixture("file", "", b"unicode payload", true, false, None);
    let hdr = source.0.get_mut("data1.hdr").unwrap();
    put32(hdr, 4, 0x020006a4); // InstallShield 17.00.
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }
    for (at, name) in [(512 + 0x380, "Assets"), (512 + 0x390, "Base")] {
        let bytes = wide(name);
        hdr[at..at + bytes.len()].copy_from_slice(&bytes);
    }
    hdr.truncate(1536 + 91);
    let dir = hdr.len() - 1536;
    hdr.extend(wide(""));
    let name = hdr.len() - 1536;
    hdr.extend(wide("caf\u{e9}.bin"));
    put32(hdr, 1536, dir as u32);
    put32(hdr, 1536 + 4 + 58, name as u32);
    let size = (hdr.len() - 1536) as u32;
    put32(hdr, 512 + 20, size);
    put32(hdr, 512 + 24, size);
    put32(source.0.get_mut("data1.cab").unwrap(), 4, 0x020006a4);
    let cab = Cabinet::open(source).unwrap();
    assert_eq!(cab.files()[0].name, "caf\u{e9}.bin");
    cab.extract_file(0, io::sink()).unwrap();

    let mut source = fixture("file", "", b"small", true, false, None);
    let payload = vec![42; 65537];
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&payload).unwrap();
    let encoded = encoder.finish().unwrap();
    let volume = source.0.get_mut("data1.cab").unwrap();
    volume.truncate(84);
    volume.extend_from_slice(&(encoded.len() as u16).to_le_bytes());
    volume.extend(encoded);
    let size = volume.len() - 84;
    let hdr = source.0.get_mut("data1.hdr").unwrap();
    put64(hdr, 1536 + 4 + 10, size as u64);
    put64(hdr, 1536 + 4 + 2, payload.len() as u64);
    assert!(
        Cabinet::open(source)
            .unwrap()
            .extract_file(0, io::sink())
            .is_err()
    );
    for bytes in [[0, 0], [2, 0]] {
        let mut source = fixture("file", "", b"small", true, false, None);
        source.0.get_mut("data1.cab").unwrap()[84..86].copy_from_slice(&bytes);
        assert!(
            Cabinet::open(source)
                .unwrap()
                .extract_file(0, io::sink())
                .is_err()
        );
    }
}

#[test]
fn loose_source_descriptors_are_listed_but_never_extracted() {
    let mut source = fixture("loose.bin", "nested", b"external", false, false, None);
    put64(source.0.get_mut("data1.hdr").unwrap(), 1536 + 4 + 18, 0);
    let cab = Cabinet::open(source).unwrap();
    assert!(cab.files()[0].external);
    assert!(!cab.files()[0].valid);
    assert_eq!(cab.files()[0].directory, "nested");
    assert_eq!(cab.files()[0].expanded_bytes, 8);
    assert!(cab.plan(Selection::All).unwrap().files.is_empty());
    assert!(cab.extract_file(0, io::sink()).is_err());
}

fn decoded(raw: &[u8]) -> io::Result<String> {
    let mut budget = 1 << 20;
    parse::Bytes(raw).string(0, false, &mut budget)
}

#[test]
fn single_byte_names_decode_ascii_utf8_and_windows_1252() {
    assert_eq!(decoded(b"plain.txt\0").unwrap(), "plain.txt");
    // Valid UTF-8 is kept as written.
    assert_eq!(
        decoded("caf\u{e9} \u{2122}.bin\0".as_bytes()).unwrap(),
        "caf\u{e9} \u{2122}.bin"
    );
    // Anything else is Windows-1252: Latin-1 letters, the 0x80..=0x9f
    // punctuation block, and the symbols in between.
    assert_eq!(decoded(b"caf\xe9\0").unwrap(), "caf\u{e9}");
    assert_eq!(
        decoded(b"Brand\x99 \xae\xa9\0").unwrap(),
        "Brand\u{2122} \u{ae}\u{a9}"
    );
    assert_eq!(
        decoded(b"\x80\x8a\x95\x9f\xa0\xff\0").unwrap(),
        "\u{20ac}\u{160}\u{2022}\u{178}\u{a0}\u{ff}"
    );
    // The whole high half decodes, each byte to its own character, so two
    // different byte names never collapse into one.
    let mut seen = HashSet::new();
    for byte in 0x80..=0xffu8 {
        if [0x81, 0x8d, 0x8f, 0x90, 0x9d].contains(&byte) {
            continue;
        }
        let name = decoded(&[b'n', byte, 0]).unwrap();
        assert_eq!(name.chars().count(), 2, "{byte:#x}");
        assert!(seen.insert(name), "{byte:#x}");
    }
    // A string that is not wholly valid UTF-8 is read wholly as Windows-1252.
    assert_eq!(decoded(b"\xc3\xa9\xe9\0").unwrap(), "\u{c3}\u{a9}\u{e9}");
}

#[test]
fn undefined_windows_1252_bytes_are_refused() {
    for byte in [0x81, 0x8d, 0x8f, 0x90, 0x9d] {
        assert!(decoded(&[b'n', byte, 0]).is_err(), "{byte:#x}");
        assert!(
            Cabinet::open(fixture([b'n', byte], "", b"x", false, false, None)).is_err(),
            "{byte:#x}"
        );
    }
}

#[test]
fn decoded_name_budget_counts_decoded_bytes() {
    // 0x80 is one stored byte but three bytes once decoded.
    let mut budget = 3;
    assert_eq!(
        parse::Bytes(b"\x80\0")
            .string(0, false, &mut budget)
            .unwrap(),
        "\u{20ac}"
    );
    assert_eq!(budget, 0);
    let mut budget = 2;
    assert!(
        parse::Bytes(b"\x80\0")
            .string(0, false, &mut budget)
            .is_err()
    );
    // The terminator and the 4096 byte cap still apply.
    assert!(decoded(b"caf\xe9").is_err());
    let mut long = vec![0xe9; 4096];
    long.push(0);
    assert!(decoded(&long).is_err());
}

#[test]
fn windows_1252_names_open_and_extract_with_path_checks_intact() {
    let cab = Cabinet::open(fixture(
        b"caf\xe9 \x99.bin",
        b"sub\xe8\\inner",
        b"payload",
        false,
        false,
        None,
    ))
    .unwrap();
    assert_eq!(cab.files()[0].name, "caf\u{e9} \u{2122}.bin");
    assert_eq!(cab.files()[0].directory, "sub\u{e8}/inner");
    let mut output = Vec::new();
    cab.extract_file(0, &mut output).unwrap();
    assert_eq!(output, b"payload");

    for name in [
        &b"\xe9/x"[..],
        b"\xe9\\x",
        b"\xe9:x",
        b"\xe9.",
        b"\xe9 ",
        b"\xe9\x01",
        b"\xe9?",
    ] {
        let result = Cabinet::open(fixture(name, "", b"x", false, false, None));
        assert!(result.is_err(), "{name:?}");
    }
    for dir in [
        &b"\xe9\\..\\b"[..],
        b"..\\\xe9",
        b"\xe9//b",
        b"\\\xe9",
        b"C:\\\xe9",
    ] {
        let result = Cabinet::open(fixture("file", dir, b"x", false, false, None));
        assert!(result.is_err(), "{dir:?}");
    }
}

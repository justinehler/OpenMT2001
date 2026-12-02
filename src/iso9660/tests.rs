use super::*;
use std::io::Cursor;

const BLOCK: usize = SECTOR as usize;

fn put16(bytes: &mut [u8], value: u16) {
    bytes[..2].copy_from_slice(&value.to_le_bytes());
    bytes[2..4].copy_from_slice(&value.to_be_bytes());
}
fn put32(bytes: &mut [u8], value: u32) {
    bytes[..4].copy_from_slice(&value.to_le_bytes());
    bytes[4..8].copy_from_slice(&value.to_be_bytes());
}
fn rec(name: &[u8], block: u32, len: u32, flags: u8) -> Vec<u8> {
    let size = 33 + name.len() + usize::from(name.len().is_multiple_of(2));
    let mut bytes = vec![0; size];
    bytes[0] = size as u8;
    put32(&mut bytes[2..10], block);
    put32(&mut bytes[10..18], len);
    bytes[25] = flags;
    put16(&mut bytes[28..32], 1);
    bytes[32] = name.len() as u8;
    bytes[33..33 + name.len()].copy_from_slice(name);
    bytes
}
fn directory(image: &mut [u8], block: usize, parent: usize, children: &[Vec<u8>]) {
    let mut records = vec![
        rec(&[0], block as u32, BLOCK as u32, 2),
        rec(&[1], parent as u32, BLOCK as u32, 2),
    ];
    records.extend_from_slice(children);
    let mut at = block * BLOCK;
    for record in records {
        image[at..at + record.len()].copy_from_slice(&record);
        at += record.len();
    }
}
fn descriptor(image: &mut [u8], sector: usize, kind: u8, root: usize, joliet_level: u8) {
    let blocks = image.len() / BLOCK;
    let bytes = &mut image[sector * BLOCK..(sector + 1) * BLOCK];
    bytes[0] = kind;
    bytes[1..6].copy_from_slice(b"CD001");
    bytes[6] = 1;
    if kind == 255 {
        return;
    }
    put32(&mut bytes[80..88], blocks as u32);
    put16(&mut bytes[120..124], 1);
    put16(&mut bytes[124..128], 1);
    put16(&mut bytes[128..132], BLOCK as u16);
    if joliet_level != 0 {
        bytes[88..91].copy_from_slice(&[b'%', b'/', joliet_level]);
    }
    let record = rec(&[0], root as u32, BLOCK as u32, 2);
    bytes[156..156 + record.len()].copy_from_slice(&record);
}
fn primary(children: &[Vec<u8>]) -> Vec<u8> {
    let mut image = vec![0; 48 * BLOCK];
    descriptor(&mut image, 16, 1, 20, 0);
    descriptor(&mut image, 17, 255, 0, 0);
    directory(&mut image, 20, 20, children);
    image
}
fn joliet_name(name: &str) -> Vec<u8> {
    name.encode_utf16().flat_map(u16::to_be_bytes).collect()
}
fn bytes(mut file: impl Read) -> Vec<u8> {
    let mut data = Vec::new();
    file.read_to_end(&mut data).unwrap();
    data
}
fn scratch() -> crate::fixtures::ScratchDirectory {
    crate::fixtures::ScratchDirectory::new("ISO9660_TESTS")
}

#[test]
fn primary_nested_lookup_streams_and_provider_handles_are_independent() {
    let mut image = primary(&[
        rec(b"MAX", 21, BLOCK as u32, 2),
        rec(b"DATA1.HDR;1", 22, 6, 0),
        rec(b"DATA1.CAB;1", 23, 5, 0),
        rec(b"DATA2.CAB;1", 24, 5, 0),
    ]);
    directory(&mut image, 21, 20, &[rec(b"README.;1", 25, 4, 0)]);
    image[22 * BLOCK..22 * BLOCK + 6].copy_from_slice(b"header");
    image[23 * BLOCK..23 * BLOCK + 5].copy_from_slice(b"first");
    image[24 * BLOCK..24 * BLOCK + 5].copy_from_slice(b"other");
    image[25 * BLOCK..25 * BLOCK + 4].copy_from_slice(b"text");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    assert!(!iso.uses_joliet());
    assert_eq!(iso.list_dir("").unwrap().len(), 4);
    assert_eq!(iso.lookup("mAx/readme").unwrap().len, 4);
    assert_eq!(bytes(iso.open_file("MAX/ReAdMe").unwrap()), b"text");
    let provider: &dyn FileProvider = &iso;
    let mut first = provider.open("data1.cab").unwrap();
    let mut second = provider.open("DATA2.CAB").unwrap();
    let mut byte = [0];
    first.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"f");
    second.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"o");
    assert_eq!(first.seek(SeekFrom::Current(1)).unwrap(), 2);
    assert_eq!(bytes(first), b"rst");
    assert_eq!(bytes(provider.open("data1.hdr").unwrap()), b"header");
    let mut file = iso.open_file("data1.hdr").unwrap();
    assert_eq!(file.seek(SeekFrom::End(-2)).unwrap(), 4);
    assert_eq!(bytes(&mut file), b"er");
    assert!(file.seek(SeekFrom::Start(u64::MAX)).is_ok());
    assert_eq!(file.read(&mut byte).unwrap(), 0);
    assert!(file.seek(SeekFrom::Current(1)).is_err());
    assert!(file.seek(SeekFrom::End(-7)).is_err());
    assert!(iso.open_file("MAX").is_err());
    assert!(iso.list_dir("data1.hdr").is_err());
    assert_eq!(
        iso.lookup("missing").unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
}

#[test]
fn joliet_is_preferred_with_unicode_long_names_and_highest_level() {
    let long = "A long descriptive directory with Unicode ä";
    let mut image = primary(&[rec(b"PRIMARY.TXT;1", 23, 3, 0)]);
    descriptor(&mut image, 17, 2, 21, b'@');
    descriptor(&mut image, 18, 2, 22, b'E');
    descriptor(&mut image, 19, 255, 0, 0);
    directory(
        &mut image,
        21,
        21,
        &[rec(&joliet_name("lower-level"), 23, 3, 0)],
    );
    directory(
        &mut image,
        22,
        22,
        &[rec(&joliet_name(long), 24, BLOCK as u32, 2)],
    );
    directory(
        &mut image,
        24,
        22,
        &[rec(&joliet_name("Long file name ü.txt;1"), 25, 7, 0)],
    );
    image[25 * BLOCK..25 * BLOCK + 7].copy_from_slice(b"unicode");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    assert!(iso.uses_joliet());
    assert_eq!(iso.list_dir("").unwrap()[0].name, long);
    assert_eq!(
        bytes(
            iso.open_file(&format!("{}/LONG FILE NAME Ü.TXT", long.to_uppercase()))
                .unwrap()
        ),
        b"unicode"
    );
    assert!(iso.lookup("PRIMARY.TXT").is_err());
}

#[test]
fn multi_extent_streams_and_seeks_across_sections() {
    let mut image = primary(&[
        rec(b"LARGE.CAB;1", 22, BLOCK as u32, 128),
        rec(b"LARGE.CAB;1", 26, 4, 0),
    ]);
    image[22 * BLOCK..23 * BLOCK].fill(b'a');
    image[26 * BLOCK..26 * BLOCK + 4].copy_from_slice(b"tail");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    let entry = &iso.list_dir("").unwrap()[0];
    assert_eq!(entry.len, BLOCK as u64 + 4);
    let mut file = iso.open_file("large.cab").unwrap();
    file.seek(SeekFrom::Start(BLOCK as u64 - 2)).unwrap();
    assert_eq!(bytes(file), b"aatail");
    assert_eq!(iso.plan_subtree("").unwrap().total_size(), BLOCK as u64 + 4);
}

#[test]
fn copy_is_preplanned_atomic_and_cancellable() {
    let mut image = primary(&[rec(b"MAX", 21, BLOCK as u32, 2)]);
    directory(
        &mut image,
        21,
        20,
        &[
            rec(b"NESTED", 22, BLOCK as u32, 2),
            rec(b".openmt-file-tmp;1", 24, 3, 0),
            rec(b"EMPTY;1", 24, 0, 0),
        ],
    );
    directory(&mut image, 22, 21, &[rec(b"FILE.BIN;1", 23, 4, 0)]);
    image[23 * BLOCK..23 * BLOCK + 4].copy_from_slice(b"data");
    image[24 * BLOCK..24 * BLOCK + 3].copy_from_slice(b"tmp");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    let plan = iso.plan_subtree("max").unwrap();
    assert_eq!(plan.total_size(), 7);
    assert_eq!(plan.file_count(), 3);
    let root = scratch();
    let destination = root.0.join("output");
    let mut samples = Vec::new();
    plan.copy_to(&destination, |p| {
        assert!(!destination.exists());
        samples.push(p.bytes_copied);
        assert_eq!(p.total_bytes, 7);
        Ok(())
    })
    .unwrap();
    assert_eq!(samples.first(), Some(&0));
    assert_eq!(samples.last(), Some(&7));
    assert!(samples.windows(2).all(|p| p[0] <= p[1]));
    assert_eq!(
        fs::read(destination.join("NESTED/FILE.BIN")).unwrap(),
        b"data"
    );
    assert_eq!(
        fs::read(destination.join(".openmt-file-tmp")).unwrap(),
        b"tmp"
    );
    assert_eq!(fs::metadata(destination.join("EMPTY")).unwrap().len(), 0);
    assert_eq!(
        plan.copy_to(&destination, |_| Ok(())).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    let cancelled = root.0.join("cancelled");
    assert!(
        plan.copy_to(&cancelled, |p| if p.bytes_copied > 0 {
            Err(io::Error::other("cancel"))
        } else {
            Ok(())
        })
        .is_err()
    );
    assert!(!cancelled.exists());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
}

#[test]
fn malformed_descriptors_and_truncated_images_are_errors() {
    let valid = primary(&[]);
    for size in [0, 12, 16 * BLOCK, 16 * BLOCK + 100, valid.len() - 1] {
        assert!(
            IsoImage::new(Cursor::new(valid[..size].to_vec())).is_err(),
            "{size}"
        );
    }
    for (at, value) in [
        (16 * BLOCK + 1, 0),
        (16 * BLOCK + 6, 2),
        (16 * BLOCK + 128, 1),
        (16 * BLOCK + 84, 1),
        (16 * BLOCK + 156, 1),
    ] {
        let mut image = valid.clone();
        image[at] = value;
        assert!(IsoImage::new(Cursor::new(image)).is_err(), "{at}");
    }
    let mut raw = vec![0; 2352 * 20];
    raw[..12].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0]);
    let error = IsoImage::new(Cursor::new(raw)).err().unwrap();
    assert!(error.to_string().contains("2352"));
    let mut no_end = vec![0; (16 + MAX_DESCRIPTORS as usize) * BLOCK];
    for n in 16..16 + MAX_DESCRIPTORS as usize {
        descriptor(&mut no_end, n, 0, 20, 0);
    }
    assert!(IsoImage::new(Cursor::new(no_end)).is_err());
}

#[test]
fn bad_extents_records_names_and_continuations_are_errors() {
    let cases = vec![
        vec![rec(b"OUT;1", 48, 1, 0)],
        vec![rec(b"OUT;1", u32::MAX, u32::MAX, 0)],
        vec![rec(b"DIR", 22, 0, 2)],
        vec![rec(b"MORE;1", 22, BLOCK as u32, 128)],
        vec![rec(b"MORE;1", 22, 3, 128), rec(b"MORE;1", 23, 1, 0)],
        vec![
            rec(b"MORE;1", 22, BLOCK as u32, 128),
            rec(b"OTHER;1", 23, 1, 0),
        ],
        vec![rec(b"A;1", 22, 1, 0), rec(b"a;1", 23, 1, 0)],
        vec![rec(b"BAD/NAME;1", 22, 1, 0)],
        vec![rec(b"BAD\\NAME;1", 22, 1, 0)],
        vec![rec(b"..;1", 22, 1, 0)],
        vec![rec(b"x..y;1", 22, 1, 0)],
        vec![rec(b"C:evil;1", 22, 1, 0)],
        vec![rec(b"NUL.TXT;1", 22, 1, 0)],
        vec![rec(b"BAD\0NAME;1", 22, 1, 0)],
    ];
    for records in cases {
        let iso = IsoImage::new(Cursor::new(primary(&records))).unwrap();
        assert!(iso.list_dir("").is_err(), "{records:?}");
        assert!(iso.plan_subtree("").is_err());
    }
    for mutate in 0..5 {
        let mut record = rec(b"BAD;1", 22, 1, 0);
        match mutate {
            0 => record[26] = 1,
            1 => record[28] = 2,
            2 => record[32] = 255,
            3 => record[6] = 1,
            _ => record[0] = 1,
        }
        let iso = IsoImage::new(Cursor::new(primary(&[record]))).unwrap();
        assert!(iso.list_dir("").is_err(), "mutation {mutate}");
    }
}

#[test]
fn traversal_input_and_directory_loops_are_rejected() {
    let mut image = primary(&[rec(b"CHILD", 21, BLOCK as u32, 2)]);
    directory(&mut image, 21, 20, &[rec(b"LOOP", 20, BLOCK as u32, 2)]);
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    for path in [
        "/CHILD",
        "CHILD/",
        "CHILD//LOOP",
        "../CHILD",
        "CHILD/..",
        "CHILD\\LOOP",
        "C:CHILD",
    ] {
        assert!(iso.lookup(path).is_err(), "{path}");
    }
    assert!(iso.lookup("CHILD/LOOP").is_err());
    assert!(iso.plan_subtree("").is_err());
    assert!(iso.lookup(&vec!["CHILD"; MAX_DEPTH + 1].join("/")).is_err());
    let iso = IsoImage::new(Cursor::new(primary(&[rec(b"ALIAS", 20, BLOCK as u32, 2)]))).unwrap();
    assert!(iso.plan_subtree("").is_err());
}

#[test]
fn malformed_input_mutations_never_panic() {
    let valid = primary(&[rec(b"FILE;1", 22, 4, 0)]);
    for n in 0..512 {
        let mut image = valid.clone();
        let at = if n < 256 {
            16 * BLOCK + n
        } else {
            20 * BLOCK + n - 256
        };
        image[at] ^= (n % 255 + 1) as u8;
        if let Ok(iso) = IsoImage::new(Cursor::new(image)) {
            let _ = iso.list_dir("");
            let _ = iso.plan_subtree("");
        }
    }
}

/// Configure DISTRIBUTION_ISO and EXTRACTED_DISC via the private fixture
/// mechanism. Reads original inputs in place and compares every byte both ways.
#[test]
#[ignore = "requires private distribution ISO and extracted disc fixtures"]
fn original_disc_matches_extracted_tree() {
    let iso = IsoImage::open(crate::fixtures::path("DISTRIBUTION_ISO")).unwrap();
    let extracted = crate::fixtures::path("EXTRACTED_DISC");
    let plan = iso.plan_subtree("").unwrap();
    let mut files = 0;
    let mut directories = 0;
    let mut total = 0;
    let mut iso_paths = HashSet::new();
    for (relative, entry) in &plan.items {
        let key = folded(&relative.to_string_lossy().replace('\\', "/"));
        assert!(iso_paths.insert(key), "duplicate ISO output");
        let mut reference = extracted.clone();
        for part in relative.components() {
            let name = part.as_os_str().to_str().unwrap();
            let matches: Vec<_> = fs::read_dir(&reference)
                .unwrap()
                .map(Result::unwrap)
                .filter(|e| folded(&e.file_name().to_string_lossy()) == folded(name))
                .collect();
            assert_eq!(matches.len(), 1, "reference path {relative:?}");
            reference = matches[0].path();
        }
        let metadata = fs::symlink_metadata(&reference).unwrap();
        assert!(!metadata.file_type().is_symlink());
        if entry.is_dir {
            assert!(metadata.is_dir());
            directories += 1;
            continue;
        }
        assert!(metadata.is_file());
        assert_eq!(metadata.len(), entry.len, "{relative:?}");
        let mut original = File::open(&reference).unwrap();
        let mut disc = IsoFile {
            source: Arc::clone(&plan.source),
            extents: entry.extents.clone(),
            len: entry.len,
            position: 0,
        };
        let mut a = [0; 64 * 1024];
        let mut b = [0; 64 * 1024];
        let mut remaining = entry.len;
        while remaining > 0 {
            let size = remaining.min(a.len() as u64) as usize;
            original.read_exact(&mut a[..size]).unwrap();
            disc.read_exact(&mut b[..size]).unwrap();
            assert!(a[..size] == b[..size], "byte mismatch {relative:?}");
            remaining -= size as u64;
        }
        files += 1;
        total += entry.len;
    }
    let mut reference_paths = HashSet::new();
    let mut stack = vec![extracted.clone()];
    while let Some(directory) = stack.pop() {
        for entry in fs::read_dir(directory).unwrap().map(Result::unwrap) {
            let path = entry.path();
            assert!(!entry.file_type().unwrap().is_symlink());
            reference_paths.insert(folded(
                &path
                    .strip_prefix(&extracted)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            ));
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            }
        }
    }
    assert_eq!(
        iso_paths, reference_paths,
        "ISO and reference inventories differ"
    );
    eprintln!(
        "ISO comparison: {files} files, {directories} directories, {total} bytes; Joliet={}",
        iso.uses_joliet()
    );
}

#[test]
fn bounded_reads_and_truncation_after_open() {
    use std::cell::Cell;
    use std::rc::Rc;
    struct CountingReader {
        data: Cursor<Vec<u8>>,
        read: Rc<Cell<usize>>,
    }
    impl Read for CountingReader {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let count = self.data.read(bytes)?;
            self.read.set(self.read.get() + count);
            Ok(count)
        }
    }
    impl Seek for CountingReader {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            self.data.seek(from)
        }
    }
    let image = primary(&[rec(b"LARGE.CAB;1", 22, 20 * BLOCK as u32, 0)]);
    let count = Rc::new(Cell::new(0));
    let iso = IsoImage::new(CountingReader {
        data: Cursor::new(image),
        read: Rc::clone(&count),
    })
    .unwrap();
    let mut file = iso.open_file("large.cab").unwrap();
    assert!(count.get() <= 12 + 3 * BLOCK);
    let mut one = [0];
    file.seek(SeekFrom::End(-1)).unwrap();
    file.read_exact(&mut one).unwrap();
    assert!(count.get() <= 13 + 3 * BLOCK);
    iso.source
        .lock()
        .unwrap()
        .data
        .get_mut()
        .truncate(22 * BLOCK);
    file.seek(SeekFrom::Start(0)).unwrap();
    assert_eq!(
        file.read(&mut one).unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
}

#[test]
fn resource_limits_bound_directory_counts_sizes_depth_and_extents() {
    let mut iso = IsoImage::new(Cursor::new(primary(&[rec(b"A;1", 22, 1, 0)]))).unwrap();
    assert!(iso.directory(&iso.root, &mut 2).is_err());
    iso.root.len = MAX_DIRECTORY_BYTES + 1;
    assert!(iso.list_dir("").is_err());

    let mut image = vec![0; (24 + MAX_DEPTH) * BLOCK];
    descriptor(&mut image, 16, 1, 20, 0);
    descriptor(&mut image, 17, 255, 0, 0);
    for level in 0..=MAX_DEPTH + 1 {
        let block = 20 + level;
        let children = if level <= MAX_DEPTH {
            vec![rec(b"CHILD", (block + 1) as u32, BLOCK as u32, 2)]
        } else {
            vec![]
        };
        directory(
            &mut image,
            block,
            block.saturating_sub(1).max(20),
            &children,
        );
    }
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    assert!(iso.plan_subtree("").is_err());

    // Pack more continuation records than allowed into a multi-sector directory.
    let mut image = vec![0; 80 * BLOCK];
    descriptor(&mut image, 16, 1, 20, 0);
    descriptor(&mut image, 17, 255, 0, 0);
    let mut at = 20 * BLOCK;
    for i in 0..=MAX_EXTENTS {
        let record = rec(
            b"LARGE.CAB;1",
            70,
            BLOCK as u32,
            if i == MAX_EXTENTS { 0 } else { 128 },
        );
        if at % BLOCK + record.len() > BLOCK {
            at = (at / BLOCK + 1) * BLOCK;
        }
        image[at..at + record.len()].copy_from_slice(&record);
        at += record.len();
    }
    let dir_len = (at - 20 * BLOCK).div_ceil(BLOCK) * BLOCK;
    put32(
        &mut image[16 * BLOCK + 166..16 * BLOCK + 174],
        dir_len as u32,
    );
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    assert!(iso.list_dir("").is_err());
}

#[cfg(unix)]
#[test]
fn copy_rejects_symlink_destinations_and_keeps_source_read_only() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = scratch();
    let source = root.0.join("disc.iso");
    let image = primary(&[rec(b"EMPTY;1", 22, 0, 0)]);
    fs::write(&source, &image).unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o400)).unwrap();
    let iso = IsoImage::open(&source).unwrap();
    let plan = iso.plan_subtree("").unwrap();
    let outside = root.0.join("outside");
    fs::create_dir(&outside).unwrap();
    let link = root.0.join("destination");
    symlink(&outside, &link).unwrap();
    assert_eq!(
        plan.copy_to(&link, |_| Ok(())).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    assert_eq!(fs::read(&source).unwrap(), image);
    let empty = IsoImage::new(Cursor::new(primary(&[]))).unwrap();
    let mut calls = 0;
    empty
        .plan_subtree("")
        .unwrap()
        .copy_to(root.0.join("empty"), |p| {
            assert_eq!(p.bytes_copied, 0);
            assert_eq!(p.total_bytes, 0);
            calls += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(calls, 1);
}

#[test]
fn destination_unicode_aliases_never_overwrite_a_copied_file() {
    let mut image = primary(&[]);
    descriptor(&mut image, 17, 2, 21, b'E');
    descriptor(&mut image, 18, 255, 0, 0);
    directory(
        &mut image,
        21,
        21,
        &[
            rec(&joliet_name("é.bin"), 22, 1, 0),
            rec(&joliet_name("e\u{301}.bin"), 23, 1, 0),
        ],
    );
    image[22 * BLOCK] = b'a';
    image[23 * BLOCK] = b'b';
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    let plan = iso.plan_subtree("").unwrap();
    let root = scratch();
    fs::write(root.0.join("é.bin"), b"probe").unwrap();
    let aliases = root.0.join("e\u{301}.bin").exists();
    let destination = root.0.join("output");
    let result = plan.copy_to(&destination, |_| Ok(()));
    if aliases {
        assert!(result.is_err());
        assert!(!destination.exists());
    } else {
        result.unwrap();
        assert_eq!(fs::read(destination.join("é.bin")).unwrap(), b"a");
        assert_eq!(fs::read(destination.join("e\u{301}.bin")).unwrap(), b"b");
    }
}

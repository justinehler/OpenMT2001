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
    for size in [0, 12, 16 * BLOCK, 16 * BLOCK + 100, 17 * BLOCK] {
        assert!(
            IsoImage::new(Cursor::new(valid[..size].to_vec())).is_err(),
            "{size}"
        );
    }
    for (at, value) in [
        (16 * BLOCK + 1, 0),
        (16 * BLOCK + 6, 2),
        (16 * BLOCK + 128, 1),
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
fn unusable_records_are_skipped_and_reported_without_failing_the_directory() {
    // Each case: the records, the usable names that remain, the reason given.
    type Case<'a> = (Vec<Vec<u8>>, &'a [&'a str], &'a str);
    let cases: Vec<Case> = vec![
        (vec![rec(b"OUT;1", 48, 1, 0)], &[], "extent exceeds"),
        (
            vec![rec(b"OUT;1", u32::MAX, u32::MAX, 0)],
            &[],
            "extent exceeds",
        ),
        (vec![rec(b"DIR", 22, 0, 2)], &[], "directory extent"),
        (
            vec![rec(b"MORE;1", 22, BLOCK as u32, 128)],
            &[],
            "unterminated",
        ),
        (
            vec![rec(b"MORE;1", 22, 3, 128), rec(b"MORE;1", 23, 1, 0)],
            &[],
            "unaligned",
        ),
        (
            vec![
                rec(b"MORE;1", 22, BLOCK as u32, 128),
                rec(b"OTHER;1", 23, 1, 0),
            ],
            &["OTHER"],
            "unterminated",
        ),
        (
            vec![
                rec(b"A;1", 22, 1, 0),
                rec(b"a;1", 23, 1, 0),
                rec(b"B;1", 24, 1, 0),
            ],
            &["B"],
            "ambiguous",
        ),
        (vec![rec(b"BAD/NAME;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"BAD\\NAME;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"..;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"x..y;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"C:evil;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"TRAILING ;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"NUL.TXT;1", 22, 1, 0)], &[], "reserved"),
        (vec![rec(b"COM3;1", 22, 1, 0)], &[], "reserved"),
        (vec![rec(b"BAD\0NAME;1", 22, 1, 0)], &[], "unsafe"),
        (vec![rec(b"\xff\xfeNAME;1", 22, 1, 0)], &[], "non-UTF-8"),
        (vec![rec(b"ASSOC;1", 22, 1, 4)], &[], "associated"),
        (
            vec![rec(b"GOOD;1", 22, 1, 0), rec(b"OUT;1", 48, 9, 0)],
            &["GOOD"],
            "extent",
        ),
    ];
    for (records, usable, reason) in cases {
        let iso = IsoImage::new(Cursor::new(primary(&records))).unwrap();
        let listing = iso.list_dir_with_skipped("").unwrap();
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, usable, "{records:?}");
        assert_eq!(listing.skipped.len(), listing.skipped_total);
        assert!(!listing.skipped.is_empty(), "{records:?}");
        assert!(
            listing.skipped.iter().any(|s| s.reason.contains(reason)),
            "{reason}: {:?}",
            listing.skipped
        );
        assert_eq!(iso.list_dir("").unwrap().len(), usable.len());
        let plan = iso.plan_subtree("").unwrap();
        assert_eq!(plan.file_count(), usable.len());
        assert_eq!(plan.skipped().len(), listing.skipped.len());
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
        let listing = iso.list_dir_with_skipped("").unwrap();
        // Mutation 3 only disturbs the big-endian copy of the extent, which is
        // not consulted; every other mutation leaves the record unusable.
        assert_eq!(listing.entries.len(), usize::from(mutate == 3), "{mutate}");
        assert_eq!(listing.skipped.len(), usize::from(mutate != 3), "{mutate}");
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
        .inner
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
    assert!(iso.scan(&iso.root, &mut 2).is_err());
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
    let listing = iso.list_dir_with_skipped("").unwrap();
    assert!(listing.entries.is_empty());
    assert_eq!(listing.skipped.len(), 1);
    assert_eq!(
        listing.skipped[0].reason,
        "invalid ISO multi-extent sequence"
    );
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

/// Re-encodes a plain image as raw CD-ROM sectors. Everything outside the 2048
/// user bytes is filled with 0xA5, so any read of it shows up as corruption.
fn raw(image: &[u8], stride: usize, mode: u8) -> Vec<u8> {
    assert_eq!(image.len() % BLOCK, 0);
    let data = if mode == 1 { 16 } else { 24 };
    let mut out = Vec::with_capacity(image.len() / BLOCK * stride);
    for (number, sector) in image.chunks(BLOCK).enumerate() {
        let mut physical = vec![0xA5; stride];
        physical[..12].copy_from_slice(&CD_SYNC);
        physical[12..15].copy_from_slice(&[0, 2, number as u8]);
        physical[15] = mode;
        if mode == 2 {
            physical[16..24].copy_from_slice(&[0, 0, 8, 0, 0, 0, 8, 0]);
        }
        physical[data..data + BLOCK].copy_from_slice(sector);
        out.extend(physical);
    }
    out
}

/// A plain image with nested directories, a multi-extent file and a four-sector
/// file whose bytes differ from sector to sector.
fn sample_image() -> Vec<u8> {
    let mut image = primary(&[
        rec(b"MAX", 21, BLOCK as u32, 2),
        rec(b"DATA1.HDR;1", 22, 6, 0),
        rec(b"LARGE.CAB;1", 23, BLOCK as u32, 128),
        rec(b"LARGE.CAB;1", 25, 4, 0),
        rec(b"BIG.BIN;1", 30, 3 * BLOCK as u32 + 100, 0),
    ]);
    directory(&mut image, 21, 20, &[rec(b"README.;1", 26, 4, 0)]);
    image[22 * BLOCK..22 * BLOCK + 6].copy_from_slice(b"header");
    image[23 * BLOCK..24 * BLOCK].fill(b'a');
    image[25 * BLOCK..25 * BLOCK + 4].copy_from_slice(b"tail");
    image[26 * BLOCK..26 * BLOCK + 4].copy_from_slice(b"text");
    for (n, byte) in image[30 * BLOCK..34 * BLOCK].iter_mut().enumerate() {
        *byte = (n * 7 % 251) as u8 ^ 0x5a;
    }
    image
}

#[test]
fn raw_sector_images_read_identically_to_plain_images() {
    let plain = sample_image();
    let reference = IsoImage::new(Cursor::new(plain.clone())).unwrap();
    let names = |iso: &IsoImage<Cursor<Vec<u8>>>| {
        iso.list_dir("")
            .unwrap()
            .iter()
            .map(|e| (e.name.clone(), e.len))
            .collect::<Vec<_>>()
    };
    let whole = bytes(reference.open_file("big.bin").unwrap());
    assert_eq!(whole.len(), 3 * BLOCK + 100);
    for (stride, mode) in [(2352, 1), (2352, 2), (2448, 1), (2448, 2)] {
        let image = raw(&plain, stride, mode);
        let iso = IsoImage::new(Cursor::new(image)).unwrap();
        assert_eq!(names(&iso), names(&reference), "{stride}/{mode}");
        assert_eq!(bytes(iso.open_file("max/readme").unwrap()), b"text");
        assert_eq!(bytes(iso.open_file("data1.hdr").unwrap()), b"header");
        assert_eq!(bytes(iso.open_file("big.bin").unwrap()), whole);
        // Reads that start or end on a sector boundary, or straddle one.
        let mut file = iso.open_file("big.bin").unwrap();
        for start in [0, 1, BLOCK - 1, BLOCK, 2 * BLOCK - 3, 3 * BLOCK + 99] {
            file.seek(SeekFrom::Start(start as u64)).unwrap();
            let mut buffer = vec![0; 3 * BLOCK + 200];
            let mut got = 0;
            while let Ok(n) = file.read(&mut buffer[got..]) {
                if n == 0 {
                    break;
                }
                got += n;
            }
            assert_eq!(
                &buffer[..got],
                &whole[start..],
                "{stride}/{mode} at {start}"
            );
        }
        let mut large = iso.open_file("large.cab").unwrap();
        large.seek(SeekFrom::Start(BLOCK as u64 - 2)).unwrap();
        assert_eq!(bytes(large), b"aatail");
        let plan = iso.plan_subtree("").unwrap();
        assert_eq!(
            plan.total_size(),
            6 + (BLOCK as u64 + 4) + 3 * BLOCK as u64 + 100 + 4
        );
        let root = scratch();
        let destination = root.0.join("output");
        plan.copy_to(&destination, |_| Ok(())).unwrap();
        assert_eq!(fs::read(destination.join("BIG.BIN")).unwrap(), whole);
        assert_eq!(fs::read(destination.join("MAX/README")).unwrap(), b"text");
    }
}

#[test]
fn raw_joliet_images_are_read_through_the_same_adapter() {
    let mut image = primary(&[]);
    descriptor(&mut image, 17, 2, 21, b'E');
    descriptor(&mut image, 18, 255, 0, 0);
    directory(
        &mut image,
        21,
        21,
        &[rec(&joliet_name("Long file name ü.txt;1"), 22, 7, 0)],
    );
    image[22 * BLOCK..22 * BLOCK + 7].copy_from_slice(b"unicode");
    let iso = IsoImage::new(Cursor::new(raw(&image, 2448, 2))).unwrap();
    assert!(iso.uses_joliet());
    assert_eq!(
        bytes(iso.open_file("LONG FILE NAME Ü.TXT").unwrap()),
        b"unicode"
    );
}

#[test]
fn raw_layout_is_found_from_sector_16_and_unsupported_layouts_fail() {
    let plain = sample_image();
    // Dumps often lack sync in the unused system area; sector 16 decides.
    for stride in [2352, 2448] {
        let mut image = raw(&plain, stride, 1);
        image[..12].fill(0);
        let iso = IsoImage::new(Cursor::new(image)).unwrap();
        assert_eq!(bytes(iso.open_file("max/readme").unwrap()), b"text");
    }
    // A sync at sector 0 alone is not an image this reader can interpret.
    let mut only_first = vec![0; 2352 * 20];
    only_first[..12].copy_from_slice(&CD_SYNC);
    let error = IsoImage::new(Cursor::new(only_first)).err().unwrap();
    assert!(error.to_string().contains("2352"), "{error}");
    // MODE0, MODE3, and MODE2 Form 2 sectors cannot carry volume descriptors.
    for (offset, value) in [(15, 0), (15, 3), (18, 0x20)] {
        let mut image = raw(&plain, 2352, 2);
        image[16 * 2352 + offset] = value;
        assert!(IsoImage::new(Cursor::new(image)).is_err(), "{offset}");
    }
    // A sector 16 that is neither plain nor raw is still rejected.
    let mut image = raw(&plain, 2352, 1);
    image[16 * 2352 + 16 + 1] = b'X';
    assert!(IsoImage::new(Cursor::new(image)).is_err());
}

#[test]
fn trimmed_raw_images_keep_every_complete_sector() {
    let mut plain = primary(&[rec(b"LAST.BIN;1", 47, 5, 0), rec(b"FIRST.BIN;1", 22, 5, 0)]);
    plain[47 * BLOCK..47 * BLOCK + 5].copy_from_slice(b"final");
    plain[22 * BLOCK..22 * BLOCK + 5].copy_from_slice(b"first");
    let full = raw(&plain, 2352, 1);
    // Without the last sector's error-correction bytes its user data is intact.
    let iso = IsoImage::new(Cursor::new(full[..full.len() - 100].to_vec())).unwrap();
    assert_eq!(bytes(iso.open_file("last.bin").unwrap()), b"final");
    // Without part of its user data the sector is gone, and only it.
    let iso = IsoImage::new(Cursor::new(full[..full.len() - 300].to_vec())).unwrap();
    assert_eq!(bytes(iso.open_file("first.bin").unwrap()), b"first");
    assert_eq!(
        iso.lookup("last.bin").unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn raw_image_mutations_never_panic() {
    let plain = primary(&[rec(b"FILE;1", 22, 4, 0)]);
    for (stride, mode) in [(2352, 1), (2448, 2)] {
        let valid = raw(&plain, stride, mode);
        for n in 0..600 {
            let mut image = valid.clone();
            let at = if n < 300 {
                16 * stride + n % 40
            } else {
                20 * stride + 16 + n % 80
            };
            image[at] ^= (n % 255 + 1) as u8;
            if let Ok(iso) = IsoImage::new(Cursor::new(image)) {
                let _ = iso.list_dir("");
                let _ = iso.plan_subtree("");
                if let Ok(mut file) = iso.open_file("FILE") {
                    let _ = file.read_to_end(&mut Vec::new());
                }
            }
        }
    }
}

#[test]
fn copy_protection_style_siblings_do_not_break_valid_files() {
    let mut image = primary(&[
        rec(b"GAME.EXE;1", 22, 4, 0),
        rec(b"FAKE.DAT;1", 22, u32::MAX, 0),
        rec(b"..;1", 22, 1, 0),
        rec(b"SPACE ;1", 22, 1, 0),
        rec(b"NUL.TXT;1", 22, 1, 0),
        rec(b"\xff\xfeBAD;1", 22, 1, 0),
        rec(b"DUP;1", 23, 1, 0),
        rec(b"dup;1", 24, 1, 0),
        rec(b"ASSOC;1", 22, 1, 4),
        rec(b"SUB", 21, BLOCK as u32, 2),
        rec(b"DATA.CAB;1", 25, 6, 0),
    ]);
    directory(
        &mut image,
        21,
        20,
        &[rec(b"INNER.BIN;1", 26, 3, 0), rec(b"FAKE;1", 47, 9000, 0)],
    );
    image[22 * BLOCK..22 * BLOCK + 4].copy_from_slice(b"game");
    image[25 * BLOCK..25 * BLOCK + 6].copy_from_slice(b"cabnet");
    image[26 * BLOCK..26 * BLOCK + 3].copy_from_slice(b"in!");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();

    let listing = iso.list_dir_with_skipped("").unwrap();
    let mut names: Vec<_> = listing.entries.iter().map(|e| e.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["DATA.CAB", "GAME.EXE", "SUB"]);
    assert_eq!(listing.skipped_total, 8);
    assert!(listing.skipped.iter().any(|s| s.name.contains('\u{fffd}')));
    assert_eq!(bytes(iso.open_file("game.exe").unwrap()), b"game");
    let provider: &dyn FileProvider = &iso;
    assert_eq!(bytes(provider.open("data.cab").unwrap()), b"cabnet");
    assert_eq!(bytes(iso.open_file("sub/inner.bin").unwrap()), b"in!");

    // Looking an unusable entry up by name fails, and says why.
    for name in ["fake.dat", "dup", "assoc"] {
        let error = iso.lookup(name).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{name}");
    }
    assert!(iso.open_file("fake.dat").is_err());
    assert_eq!(
        iso.lookup("missing").unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    for name in ["..", "space ", "nul.txt", "sub/.."] {
        assert!(iso.lookup(name).is_err(), "{name}");
    }

    // The copy plan leaves the unusable records out and names them.
    let plan = iso.plan_subtree("").unwrap();
    assert_eq!(plan.file_count(), 3);
    assert_eq!(plan.skipped_total(), 9);
    assert!(plan.skipped().iter().any(|s| s.name == "SUB/FAKE;1"));
    let root = scratch();
    let destination = root.0.join("output");
    plan.copy_to(&destination, |_| Ok(())).unwrap();
    let mut copied: Vec<_> = fs::read_dir(&destination)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    copied.sort();
    assert_eq!(copied, ["DATA.CAB", "GAME.EXE", "SUB"]);
    assert_eq!(fs::read(destination.join("SUB/INNER.BIN")).unwrap(), b"in!");
}

#[test]
fn unusable_joliet_names_are_skipped_too() {
    let mut image = primary(&[]);
    descriptor(&mut image, 17, 2, 21, b'E');
    descriptor(&mut image, 18, 255, 0, 0);
    directory(
        &mut image,
        21,
        21,
        &[
            rec(&joliet_name("Game.exe;1"), 22, 4, 0),
            rec(b"odd", 22, 1, 0),
            rec(&0xd800u16.to_be_bytes(), 22, 1, 0),
            rec(&joliet_name("a:b"), 22, 1, 0),
        ],
    );
    image[22 * BLOCK..22 * BLOCK + 4].copy_from_slice(b"game");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    assert!(iso.uses_joliet());
    let listing = iso.list_dir_with_skipped("").unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.skipped_total, 3);
    assert_eq!(bytes(iso.open_file("GAME.EXE").unwrap()), b"game");
}

#[test]
fn skipped_records_are_counted_but_only_a_bounded_number_are_kept() {
    let bad: Vec<_> = (0..MAX_SKIPPED + 200)
        .map(|n| rec(format!("F{n:05}.DAT;1").as_bytes(), 90, u32::MAX, 0))
        .collect();
    let mut records = bad;
    records.push(rec(b"KEEP.BIN;1", 90, 2, 0));
    let mut image = vec![0; 120 * BLOCK];
    descriptor(&mut image, 16, 1, 20, 0);
    descriptor(&mut image, 17, 255, 0, 0);
    let mut at = 20 * BLOCK;
    let mut last = at;
    for record in records
        .iter()
        .chain([&rec(&[0], 20, BLOCK as u32, 2)].into_iter().take(0))
    {
        if at % BLOCK + record.len() > BLOCK {
            at = (at / BLOCK + 1) * BLOCK;
        }
        image[at..at + record.len()].copy_from_slice(record);
        at += record.len();
        last = at;
    }
    let directory_len = (last - 20 * BLOCK).div_ceil(BLOCK) * BLOCK;
    put32(
        &mut image[16 * BLOCK + 166..16 * BLOCK + 174],
        directory_len as u32,
    );
    image[90 * BLOCK..90 * BLOCK + 2].copy_from_slice(b"ok");
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    let listing = iso.list_dir_with_skipped("").unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.skipped_total, MAX_SKIPPED + 200);
    assert_eq!(listing.skipped.len(), MAX_SKIPPED);
    let plan = iso.plan_subtree("").unwrap();
    assert_eq!(plan.skipped().len(), MAX_SKIPPED);
    assert_eq!(plan.skipped_total(), MAX_SKIPPED + 200);
    assert_eq!(bytes(iso.open_file("keep.bin").unwrap()), b"ok");
}

#[test]
fn damaged_directory_sectors_cost_only_their_own_records() {
    // Padding bytes after a zero length are never examined, and a record that
    // would cross its sector abandons only the rest of that sector.
    let mut image = primary(&[rec(b"BEFORE;1", 22, 1, 0)]);
    let used = 34 + 34 + 42;
    let first = 20 * BLOCK;
    image[first + used + 1..first + BLOCK].fill(0xAB);
    let iso = IsoImage::new(Cursor::new(image.clone())).unwrap();
    let listing = iso.list_dir_with_skipped("").unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.skipped_total, 0);

    // Fill the first sector almost to its end, leave a record whose length
    // runs past it, and keep a record in a second sector.
    let fillers: Vec<_> = (0..52)
        .map(|n| rec(format!("F{n:03}").as_bytes(), 22, 1, 0))
        .collect();
    let mut image = primary(&fillers);
    let end = 68 + fillers.iter().map(Vec::len).sum::<usize>();
    assert!(BLOCK - end < 60);
    image[first + end] = 60;
    let second = rec(b"AFTER;1", 22, 1, 0);
    image[first + BLOCK..first + BLOCK + second.len()].copy_from_slice(&second);
    put32(
        &mut image[16 * BLOCK + 166..16 * BLOCK + 174],
        2 * BLOCK as u32,
    );
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    let listing = iso.list_dir_with_skipped("").unwrap();
    assert_eq!(listing.entries.len(), 53);
    assert_eq!(listing.entries[52].name, "AFTER");
    assert_eq!(listing.skipped_total, 1);
    assert_eq!(listing.skipped[0].reason, "corrupt ISO directory record");
}

#[test]
fn version_suffixes_of_any_number_are_removed() {
    let iso = IsoImage::new(Cursor::new(primary(&[
        rec(b"A.TXT;2", 22, 1, 0),
        rec(b"B.TXT;32767", 22, 1, 0),
        rec(b"C.TXT;1", 22, 1, 0),
        rec(b"D;X", 22, 1, 0),
        rec(b"E.TXT;123456", 22, 1, 0),
        rec(b"F.;3", 22, 1, 0),
        rec(b"G.TXT", 22, 1, 0),
    ])))
    .unwrap();
    let names: Vec<_> = iso
        .list_dir("")
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(
        names,
        [
            "A.TXT",
            "B.TXT",
            "C.TXT",
            "D;X",
            "E.TXT;123456",
            "F",
            "G.TXT"
        ]
    );
    assert!(iso.lookup("a.txt").is_ok());
}

#[test]
fn unrecognised_descriptors_and_eccentric_pressings_still_open() {
    // Descriptors of another version or type, a version-2 supplementary
    // descriptor, a volume that is "disc 2 of 3", disagreeing byte-order
    // copies, and a missing terminator all leave the primary tree readable.
    // The record's big-endian extent and size copies are garbage, and its
    // flags carry the record, protection and reserved bits. Only the
    // little-endian values and the flags that matter are used.
    let mut disagreeing = rec(b"BE.BIN;1", 22, 4, 0x79);
    disagreeing[6..10].copy_from_slice(&[0xff; 4]);
    disagreeing[14..18].copy_from_slice(&[0xff; 4]);
    let mut image = primary(&[rec(b"GAME.EXE;1", 22, 4, 0), disagreeing]);
    image[22 * BLOCK..22 * BLOCK + 4].copy_from_slice(b"game");
    descriptor(&mut image, 17, 2, 21, b'E');
    image[17 * BLOCK + 6] = 2;
    descriptor(&mut image, 18, 0x7f, 0, 0);
    descriptor(&mut image, 19, 3, 0, 0);
    put16(&mut image[16 * BLOCK + 120..16 * BLOCK + 124], 3);
    put16(&mut image[16 * BLOCK + 124..16 * BLOCK + 128], 2);
    image[16 * BLOCK + 84] = 0x7f;
    image[20 * BLOCK + 6] = 0x55;
    let iso = IsoImage::new(Cursor::new(image.clone())).unwrap();
    assert!(!iso.uses_joliet());
    assert_eq!(bytes(iso.open_file("game.exe").unwrap()), b"game");
    assert_eq!(bytes(iso.open_file("be.bin").unwrap()), b"game");

    // Only garbage after the primary descriptor: still a usable volume.
    let mut garbage = image.clone();
    garbage[17 * BLOCK..18 * BLOCK].fill(0x41);
    assert!(IsoImage::new(Cursor::new(garbage)).is_ok());

    // A Joliet tree that cannot be opened falls back to the primary tree.
    let mut broken = image;
    broken[17 * BLOCK + 6] = 1;
    broken[17 * BLOCK + 156] = 1;
    let iso = IsoImage::new(Cursor::new(broken)).unwrap();
    assert!(!iso.uses_joliet());
    assert_eq!(bytes(iso.open_file("game.exe").unwrap()), b"game");
}

#[test]
fn trimmed_images_open_with_extents_checked_against_the_real_length() {
    let build = |records: &[Vec<u8>], blocks: usize| {
        let mut image = primary(records);
        image[22 * BLOCK..22 * BLOCK + 4].copy_from_slice(b"fine");
        image[39 * BLOCK..40 * BLOCK].fill(b'e');
        // The volume still declares 48 blocks; fewer were dumped.
        image.truncate(blocks);
        image
    };
    let iso = IsoImage::new(Cursor::new(build(
        &[
            rec(b"INSIDE.BIN;1", 22, 4, 0),
            rec(b"EDGE.BIN;1", 39, BLOCK as u32, 0),
            rec(b"PAST.BIN;1", 39, BLOCK as u32 + 1, 0),
            rec(b"BEYOND.BIN;1", 45, 10, 0),
            rec(b"LATE", 45, BLOCK as u32, 2),
            rec(b"FAKE.BIN;1", 5000, 10, 0),
            rec(b"HUGE.BIN;1", 22, u32::MAX, 0),
        ],
        40 * BLOCK,
    )))
    .unwrap();
    let listing = iso.list_dir_with_skipped("").unwrap();
    let mut names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["EDGE.BIN", "INSIDE.BIN"]);
    assert_eq!(listing.skipped_total, 5);
    assert_eq!(bytes(iso.open_file("inside.bin").unwrap()), b"fine");
    assert_eq!(bytes(iso.open_file("edge.bin").unwrap()), vec![b'e'; BLOCK]);
    for missing in ["past.bin", "beyond.bin", "late", "fake.bin"] {
        let error = iso.lookup(missing).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{missing}");
        assert!(
            error.to_string().contains("exceeds image bounds"),
            "{error}"
        );
    }
    // A trimmed image that stops mid-sector keeps what lies before the cut.
    let image = build(&[rec(b"INSIDE.BIN;1", 22, 4, 0)], 33 * BLOCK + 700);
    let iso = IsoImage::new(Cursor::new(image)).unwrap();
    assert_eq!(bytes(iso.open_file("inside.bin").unwrap()), b"fine");
}

#[test]
fn images_missing_much_of_their_volume_were_cut_short_and_are_refused() {
    let records = [rec(b"INSIDE.BIN;1", 22, 4, 0)];
    // 48 declared blocks: sixteen may be missing, seventeen may not.
    assert_eq!(trim_allowance(48 * SECTOR), 16 * SECTOR);
    assert_eq!(trim_allowance(1_000_000 * SECTOR), 10_000 * SECTOR);
    let image = primary(&records);
    assert!(IsoImage::new(Cursor::new(image[..32 * BLOCK].to_vec())).is_ok());
    for blocks in [31, 30, 20, 18] {
        let error = IsoImage::new(Cursor::new(image[..blocks * BLOCK].to_vec()))
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{blocks}");
        assert!(
            error.to_string().contains("exceeds image bounds"),
            "{error}"
        );
    }
    // Too short to hold the descriptors and a root directory is not an image.
    assert!(IsoImage::new(Cursor::new(image[..17 * BLOCK + 5].to_vec())).is_err());
}

fn cue_fixture() -> (crate::fixtures::ScratchDirectory, PathBuf) {
    let root = scratch();
    let disc = root.0.join("disc");
    fs::create_dir(&disc).unwrap();
    fs::write(disc.join("game.bin"), b"data").unwrap();
    fs::write(root.0.join("outside.bin"), b"outside").unwrap();
    (root, disc)
}

fn resolved(disc: &Path, cue: &str) -> Option<PathBuf> {
    let path = disc.join("disc.cue");
    fs::write(&path, cue).unwrap();
    resolve_cue_sheet_data_path(&path)
}

#[test]
fn cue_sheets_resolve_the_data_file_beside_them() {
    let (_root, disc) = cue_fixture();
    let expected = disc.join("game.bin").canonicalize().unwrap();
    for cue in [
        "FILE \"game.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        "FILE game.bin BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\n",
        "\u{feff}REM GENRE Game\r\nfile \"game.bin\" binary\r\n  track 01 mode1/2352\r\n",
        "FILE \"game.bin\" BINARY\n",
        "  FILE   \"game.bin\"   BINARY  \n",
        "FILE \"./game.bin\" BINARY\n  TRACK 01 MODE1/2352\n",
        // Names from Windows differ in case and separators.
        "FILE \"GAME.BIN\" BINARY\n  TRACK 01 MODE1/2352\n",
    ] {
        assert_eq!(resolved(&disc, cue), Some(expected.clone()), "{cue:?}");
    }
    // Spaces in names, subdirectories, and the first data file of several.
    fs::write(disc.join("My Game (Disc 1).bin"), b"x").unwrap();
    fs::create_dir(disc.join("tracks")).unwrap();
    fs::write(disc.join("tracks").join("t2.bin"), b"y").unwrap();
    assert_eq!(
        resolved(
            &disc,
            "FILE \"My Game (Disc 1).bin\" BINARY\n  TRACK 01 MODE1/2352\n"
        ),
        Some(disc.join("My Game (Disc 1).bin").canonicalize().unwrap())
    );
    for name in ["tracks/t2.bin", "tracks\\t2.bin", "Tracks\\T2.BIN"] {
        assert_eq!(
            resolved(
                &disc,
                &format!("FILE \"{name}\" BINARY\n  TRACK 01 MODE1/2352\n")
            ),
            Some(disc.join("tracks").join("t2.bin").canonicalize().unwrap()),
            "{name}"
        );
    }
    fs::write(disc.join("audio.bin"), b"a").unwrap();
    assert_eq!(
        resolved(
            &disc,
            "FILE \"clip.wav\" WAVE\n  TRACK 01 AUDIO\nFILE \"audio.bin\" BINARY\n  TRACK 02 AUDIO\n\
             FILE \"game.bin\" BINARY\n  TRACK 03 MODE1/2352\nFILE \"tracks/t2.bin\" BINARY\n  TRACK 04 MODE1/2352\n"
        ),
        Some(expected)
    );
}

#[test]
fn cue_sheets_never_resolve_outside_their_directory_or_to_unusable_files() {
    let (_root, disc) = cue_fixture();
    let outside = disc.parent().unwrap().join("outside.bin");
    fs::create_dir(disc.join("sub")).unwrap();
    for name in [
        "../outside.bin",
        "..\\outside.bin",
        "sub/../../outside.bin",
        "sub\\..\\..\\outside.bin",
        "sub/../game.bin",
        "..",
        "/etc/passwd",
        "\\outside.bin",
        "\\\\server\\share\\game.bin",
        "C:\\game.bin",
        "C:game.bin",
        "game.bin:stream",
        "sub",
        "",
        "missing.bin",
    ] {
        assert_eq!(
            resolved(
                &disc,
                &format!("FILE \"{name}\" BINARY\n  TRACK 01 MODE1/2352\n")
            ),
            None,
            "{name:?}"
        );
    }
    assert_eq!(
        resolved(&disc, &format!("FILE \"{}\" BINARY\n", outside.display())),
        None
    );
    for cue in [
        "",
        "REM nothing here\n",
        "FILE \"game.bin\" WAVE\n  TRACK 01 AUDIO\n",
        "FILE \"game.bin\" MOTOROLA\n  TRACK 01 AUDIO\n",
        "FILE \"game.bin\" BINARY\n  TRACK 01 AUDIO\n",
        "FILE \"game.bin BINARY\n",
        "FILE\n",
        "FILE \"game.bin\"\n",
        "TRACK 01 MODE1/2352\n",
    ] {
        assert_eq!(resolved(&disc, cue), None, "{cue:?}");
    }
    // The first data file is the answer; a later one is not a fallback.
    assert_eq!(
        resolved(
            &disc,
            "FILE \"nope.bin\" BINARY\n  TRACK 01 MODE1/2352\nFILE \"game.bin\" BINARY\n  TRACK 02 MODE1/2352\n"
        ),
        None
    );
    assert_eq!(resolve_cue_sheet_data_path(&disc.join("absent.cue")), None);
    assert_eq!(resolve_cue_sheet_data_path(&disc), None);
    let huge = format!(
        "{}FILE \"game.bin\" BINARY\n",
        " ".repeat(MAX_CUE_BYTES as usize)
    );
    assert_eq!(resolved(&disc, &huge), None);
}

#[cfg(unix)]
#[test]
fn cue_sheet_symlinks_cannot_leave_the_directory() {
    use std::os::unix::fs::symlink;
    let (_root, disc) = cue_fixture();
    symlink("../outside.bin", disc.join("escape.bin")).unwrap();
    symlink(disc.parent().unwrap(), disc.join("up")).unwrap();
    symlink("game.bin", disc.join("alias.bin")).unwrap();
    assert_eq!(
        resolved(&disc, "FILE \"escape.bin\" BINARY\n  TRACK 01 MODE1/2352\n"),
        None
    );
    assert_eq!(
        resolved(
            &disc,
            "FILE \"up/outside.bin\" BINARY\n  TRACK 01 MODE1/2352\n"
        ),
        None
    );
    assert_eq!(
        resolved(&disc, "FILE \"alias.bin\" BINARY\n  TRACK 01 MODE1/2352\n"),
        Some(disc.join("game.bin").canonicalize().unwrap())
    );
}

#[test]
fn cue_name_matching_prefers_exact_names_and_refuses_ambiguity() {
    let (_root, disc) = cue_fixture();
    fs::write(disc.join("Alias.bin"), b"x").unwrap();
    let case_sensitive = !disc.join("ALIAS.BIN").exists();
    if case_sensitive {
        fs::write(disc.join("ALIAS.BIN"), b"y").unwrap();
        let exact = resolved(&disc, "FILE \"ALIAS.BIN\" BINARY\n  TRACK 01 MODE1/2352\n");
        assert_eq!(exact, Some(disc.join("ALIAS.BIN").canonicalize().unwrap()));
        assert_eq!(
            resolved(&disc, "FILE \"alias.bin\" BINARY\n  TRACK 01 MODE1/2352\n"),
            None
        );
    }
}

#[test]
fn companion_images_are_found_beside_clonecd_and_alcohol_descriptors() {
    let (_root, disc) = cue_fixture();
    fs::write(disc.join("Game.ccd"), b"[CloneCD]").unwrap();
    fs::write(disc.join("Game.img"), b"raw").unwrap();
    fs::write(disc.join("Game.mds"), b"MEDIA DESCRIPTOR").unwrap();
    assert_eq!(
        resolve_companion_image_path(&disc.join("Game.ccd")),
        Some(disc.join("Game.img").canonicalize().unwrap())
    );
    assert_eq!(resolve_companion_image_path(&disc.join("Game.mds")), None);
    fs::write(disc.join("game.mdf"), b"raw").unwrap();
    assert_eq!(
        resolve_companion_image_path(&disc.join("Game.mds")),
        Some(disc.join("game.mdf").canonicalize().unwrap())
    );
    assert_eq!(resolve_companion_image_path(&disc.join("disc.cue")), None);
    assert_eq!(
        resolve_companion_image_path(&disc.join("missing.ccd")),
        None
    );
    assert_eq!(resolve_companion_image_path(&disc.join("game.bin")), None);
}

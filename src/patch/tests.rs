use super::*;
use md5::{Digest, Md5};
use std::io::Write;

fn put16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}
fn put32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn put64(bytes: &mut [u8], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}
fn common(bytes: &mut [u8]) {
    put32(bytes, 0, 0x28635349);
    put32(bytes, 4, 0x0100600c);
}
fn string(bytes: &mut Vec<u8>, text: &str) -> u32 {
    let offset = bytes.len();
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
    offset as u32
}

// Entirely made-up IS6 metadata and data, with one file per component. There
// are no executable instructions in either the fake launcher or the payload.
fn inner() -> Vec<(String, Vec<u8>)> {
    inner_with(("", "mc.exe", vec![17; 70000]))
}
fn inner_with(essential: (&str, &str, Vec<u8>)) -> Vec<(String, Vec<u8>)> {
    let regional = if essential.2.starts_with(b"MZ") {
        b"synthetic edit".as_slice()
    } else {
        b"synthetic translation".as_slice()
    };
    let records = [
        ("Essential", essential.0, essential.1, essential.2),
        (
            "US",
            "language\\usa",
            "tycoon.bin",
            b"synthetic text".to_vec(),
        ),
        ("EURO1", "language\\f", "tycoon.bin", regional.to_vec()),
        ("Installer/Support", "", "support.dll", b"unused".to_vec()),
    ];
    let mut descriptor = vec![0; 4096];
    put32(&mut descriptor, 12, 4096);
    put32(&mut descriptor, 28, records.len() as u32);
    put32(&mut descriptor, 40, records.len() as u32);
    put32(&mut descriptor, 44, (records.len() * 4) as u32);
    let mut table = vec![0; records.len() * (4 + 87)];
    let mut volume = vec![0; 84];
    common(&mut volume);
    put32(&mut volume, 32, (records.len() - 1) as u32);
    for (i, (group, directory, name, payload)) in records.iter().enumerate() {
        let node = 0x300 + i * 12;
        let comp_node = 0x350 + i * 12;
        let group_at = 0x400 + i * 40;
        let component_at = 0x700 + i * 128;
        let name_at = 0xa00 + i * 64;
        let group_list = 0xc00 + i * 4;
        if i == 0 {
            put32(&mut descriptor, 0x3e, node as u32);
            put32(&mut descriptor, 0x15a, comp_node as u32);
        } else {
            put32(&mut descriptor, node - 4, node as u32);
            put32(&mut descriptor, comp_node - 4, comp_node as u32);
        }
        put32(&mut descriptor, node + 4, group_at as u32);
        put32(&mut descriptor, comp_node + 4, component_at as u32);
        put32(&mut descriptor, group_at, name_at as u32);
        put32(&mut descriptor, group_at + 22, i as u32);
        put32(&mut descriptor, group_at + 26, i as u32);
        descriptor[name_at..name_at + group.len()].copy_from_slice(group.as_bytes());
        put32(&mut descriptor, component_at, name_at as u32);
        put16(&mut descriptor, component_at + 0x6f, 1);
        put32(&mut descriptor, component_at + 0x71, group_list as u32);
        put32(&mut descriptor, group_list, name_at as u32);
        let directory_at = string(&mut table, directory);
        put32(&mut table, i * 4, directory_at);
        let name_at = string(&mut table, name);
        let record = records.len() * 4 + i * 87;
        put64(&mut table, record + 2, payload.len() as u64);
        put64(&mut table, record + 10, payload.len() as u64);
        put64(&mut table, record + 18, volume.len() as u64);
        table[record + 26..record + 42].copy_from_slice(&Md5::digest(payload));
        put32(&mut table, record + 58, name_at);
        put16(&mut table, record + 62, i as u16);
        put16(&mut table, record + 85, 1);
        volume.extend_from_slice(payload);
    }
    put32(&mut descriptor, 20, table.len() as u32);
    put32(&mut descriptor, 24, table.len() as u32);
    let mut header = vec![0; 512];
    common(&mut header);
    put32(&mut header, 12, 512);
    put32(&mut header, 16, descriptor.len() as u32);
    header.extend(descriptor);
    header.extend(table);
    vec![("data1.hdr".into(), header), ("data1.cab".into(), volume)]
}
fn outer(
    objects: &[(String, Vec<u8>)],
    prefix: &str,
    compression: cab::CompressionType,
) -> Vec<u8> {
    let mut builder = cab::CabinetBuilder::new();
    let folder = builder.add_folder(compression);
    for (name, _) in objects {
        // Even executable-flagged members are only bytes to this library.
        folder.add_file(format!("{prefix}{name}")).set_is_exec(true);
    }
    let mut writer = builder.build(Cursor::new(Vec::new())).unwrap();
    let mut index = 0;
    while let Some(mut file) = writer.next_file().unwrap() {
        file.write_all(&objects[index].1).unwrap();
        index += 1;
    }
    writer.finish().unwrap().into_inner()
}
fn exe(cab: &[u8]) -> Vec<u8> {
    let mut exe = b"MZ synthetic launcher MSCF literal, never code".to_vec();
    exe.extend_from_slice(cab);
    exe.extend_from_slice(b"trailer");
    exe
}
pub(crate) fn synthetic_patch(path: &Path) {
    // Extraction parser tests above remain arbitrary bytes; setup needs a
    // structurally valid, entirely authored PE fixture.
    // Build a fresh cabinet so its checksums cover the authored headers.
    let inputs = inner_with((
        "",
        "mc.exe",
        crate::player_config::validation::tests::bytes("mc.exe"),
    ));
    std::fs::write(path, exe(&outer(&inputs, "", cab::CompressionType::MsZip))).unwrap();
}
/// As `synthetic_patch`, but its one `Essential` file is `directory\name`.
pub(crate) fn synthetic_patch_adding(path: &Path, directory: &str, name: &str) {
    let payload = if name.eq_ignore_ascii_case("DeepRed.tga") {
        crate::player_config::validation::tests::bytes(name)
    } else {
        b"synthetic addition".to_vec()
    };
    let files = inner_with((directory, name, payload));
    std::fs::write(path, exe(&outer(&files, "", cab::CompressionType::MsZip))).unwrap();
}
fn source(root: &Path, bytes: &[u8]) -> PathBuf {
    let source = root.join("patch.exe");
    std::fs::write(&source, bytes).unwrap();
    source
}
fn all() -> Selection<'static> {
    Selection {
        components: installshield::Selection::All,
        languages: &[],
    }
}

#[test]
fn lists_extracts_selects_and_never_changes_source() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_TESTS");
    for compression in [cab::CompressionType::None, cab::CompressionType::MsZip] {
        for prefix in ["", "\\", "\\Disk1\\"] {
            let bytes = exe(&outer(&inner(), prefix, compression));
            let path = source(&scratch.0, &bytes);
            let patch = Patch::open(&path).unwrap();
            assert_eq!(patch.list().len(), 3);
            assert_eq!(patch.components().len(), 4);
            assert_eq!(patch.plan(Selection::default()).unwrap().files.len(), 1);
            assert_eq!(patch.list()[0].relative_path, Path::new("mc.exe"));
            let selection = Selection {
                components: installshield::Selection::Components(&["Essential", "US", "EURO1"]),
                languages: &["USA"],
            };
            let plan = patch.plan(selection).unwrap();
            assert_eq!(plan.files.len(), 2);
            let destination = scratch.0.join("output");
            let mut last = (0, 0);
            patch
                .extract_to(&destination, selection, |p| {
                    assert!(p.completed_bytes >= last.0 && p.completed_files >= last.1);
                    last = (p.completed_bytes, p.completed_files);
                    true
                })
                .unwrap();
            assert_eq!(last, (plan.total_bytes, 2));
            assert_eq!(
                std::fs::read(destination.join("mc.exe")).unwrap(),
                vec![17; 70000]
            );
            assert_eq!(
                std::fs::read(destination.join("US/language/usa/tycoon.bin")).unwrap(),
                b"synthetic text"
            );
            assert!(!destination.join("Essential").exists());
            assert!(!destination.join("_Support_English_Files").exists());
            assert!(!destination.join("EURO1").exists());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            assert!(patch.extract_to(&scratch.0, all(), |_| true).is_err());
            std::fs::remove_dir_all(destination).unwrap();
        }
    }
}

#[test]
fn cancellation_retry_bad_inner_checksum_and_limits() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_TESTS");
    let bytes = exe(&outer(&inner(), "\\Disk1\\", cab::CompressionType::MsZip));
    let path = source(&scratch.0, &bytes);
    let patch = Patch::open(&path).unwrap();
    let out = scratch.0.join("output");
    let error = patch.extract_to(&out, all(), |_| false).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert!(!out.exists());
    assert_eq!(
        patch
            .extract_to(&out, all(), |p| p.completed_bytes < 100)
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    patch.extract_to(&out, all(), |_| true).unwrap();
    assert!(
        Patch::with_limits(
            &path,
            Limits {
                max_source_bytes: 10,
                ..Limits::default()
            }
        )
        .is_err()
    );
    assert!(
        Patch::with_limits(
            &path,
            Limits {
                max_outer_bytes: 100,
                ..Limits::default()
            }
        )
        .is_err()
    );
    assert!(
        Patch::with_limits(
            &path,
            Limits {
                inner: installshield::Limits {
                    max_file_bytes: 100,
                    ..Limits::default().inner
                },
                ..Limits::default()
            }
        )
        .is_err()
    );
    assert!(
        patch
            .plan(Selection {
                languages: &["missing"],
                ..all()
            })
            .is_err()
    );
    let mut corrupt = inner();
    corrupt[1].1[100] ^= 1;
    let path = source(
        &scratch.0,
        &exe(&outer(&corrupt, "", cab::CompressionType::None)),
    );
    let patch = Patch::open(path).unwrap();
    assert!(
        patch
            .extract_to(scratch.0.join("corrupt"), all(), |_| true)
            .is_err()
    );
    assert!(!scratch.0.join("corrupt/mc.exe").exists());
}

#[test]
fn rejects_unsafe_outer_names_duplicate_sets_and_invalid_cab_structure() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_TESTS");
    for name in [
        "../data1.cab",
        "/data1.cab",
        "C:\\data1.cab",
        "\\\\server\\data1.cab",
        "dir\\..\\data1.cab",
        "CON/data1.cab",
        "a//data1.cab",
    ] {
        let mut objects = inner();
        objects[1].0 = name.into();
        let path = source(
            &scratch.0,
            &exe(&outer(&objects, "", cab::CompressionType::None)),
        );
        assert!(Patch::open(path).is_err(), "{name}");
    }
    let valid = outer(&inner(), "", cab::CompressionType::MsZip);
    for mutate in 0..9 {
        let mut bytes = valid.clone();
        match mutate {
            0 => {
                bytes.pop();
            }
            1 => put32(&mut bytes, 8, u32::MAX),
            2 => put32(&mut bytes, 16, 20),
            3 => put16(&mut bytes, 26, u16::MAX),
            4 => put32(&mut bytes, 44 + 4, u32::MAX),
            5 => put32(&mut bytes, 36, 1),
            6 => put16(&mut bytes, 40, u16::MAX),
            7 => {
                bytes.extend_from_slice(&valid);
            }
            8 => {
                let last = bytes.len() - 1;
                bytes[last] ^= 42;
            }
            _ => unreachable!(),
        }
        assert!(
            Patch::open(source(&scratch.0, &exe(&bytes))).is_err(),
            "mutation {mutate}"
        );
    }
    assert!(
        Patch::open(source(&scratch.0, b"MZ unknown patch"))
            .err()
            .unwrap()
            .to_string()
            .contains("unknown patch")
    );
    let mut objects = inner();
    objects.push(("DATA1.CAB".into(), objects[1].1.clone()));
    assert!(
        Patch::open(source(
            &scratch.0,
            &exe(&outer(&objects, "", cab::CompressionType::None))
        ))
        .is_err()
    );
    let mut objects = inner();
    objects[1].0 = "second/data1.cab".into();
    assert!(
        Patch::open(source(
            &scratch.0,
            &exe(&outer(&objects, "", cab::CompressionType::None))
        ))
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn rejects_destination_symlinks_and_preserves_targets() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_TESTS");
    let path = source(
        &scratch.0,
        &exe(&outer(&inner(), "", cab::CompressionType::MsZip)),
    );
    let patch = Patch::open(&path).unwrap();
    let outside = scratch.0.join("outside");
    let output = scratch.0.join("output");
    std::fs::create_dir(&outside).unwrap();
    std::fs::create_dir(&output).unwrap();
    std::os::unix::fs::symlink(&outside, output.join("US")).unwrap();
    assert!(patch.extract_to(&output, all(), |_| true).is_err());
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    std::fs::remove_file(output.join("US")).unwrap();
    std::fs::remove_file(output.join("mc.exe")).unwrap();
    std::os::unix::fs::symlink(&path, output.join("mc.exe")).unwrap();
    assert!(patch.extract_to(&output, all(), |_| true).is_err());
}

/// Private fixture names are supplied through fixtures::path overrides; neither
/// archives nor extracted comparison data are included in the repository/CI.
#[test]
#[ignore = "requires player-supplied patches and preserved extracted payloads"]
fn original_patch_payloads_match_preserved_files() {
    for version in ["12", "13", "14"] {
        let patch = Patch::open(crate::fixtures::path(&format!("PATCH{version}"))).unwrap();
        let expected = crate::fixtures::path(&format!("PATCH{version}_PAYLOAD"));
        let scratch = crate::fixtures::ScratchDirectory::new("PATCH_ORIGINAL_TESTS");
        let destination = scratch.0.join("output");
        patch.extract_to(&destination, all(), |_| true).unwrap();
        let mut expected_count = 0;
        for group in patch
            .file_groups()
            .iter()
            .filter(|group| runtime(&patch.cabinet, group))
        {
            let mut pending = vec![expected.join(&group.name)];
            while let Some(directory) = pending.pop() {
                for entry in std::fs::read_dir(directory).unwrap() {
                    let entry = entry.unwrap();
                    if entry.file_type().unwrap().is_dir() {
                        pending.push(entry.path());
                    } else {
                        expected_count += 1;
                    }
                }
            }
        }
        assert_eq!(patch.list().len(), expected_count);
        for entry in patch.list() {
            let stored = if entry.group == "Essential" {
                expected.join("Essential").join(&entry.relative_path)
            } else {
                expected.join(&entry.relative_path)
            };
            let left = std::fs::read(destination.join(&entry.relative_path)).unwrap();
            let right = std::fs::read(stored).unwrap();
            assert!(left == right, "extracted payload differs");
        }
        eprintln!("compared {} payload files", expected_count);
    }
}

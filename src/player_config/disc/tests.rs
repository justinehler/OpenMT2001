use super::*;
use crate::content_path::ContentPath;
use md5::Md5;
use std::collections::BTreeMap;

fn put16(b: &mut [u8], at: usize, n: u16) {
    b[at..at + 2].copy_from_slice(&n.to_le_bytes());
}
fn put32(b: &mut [u8], at: usize, n: u32) {
    b[at..at + 4].copy_from_slice(&n.to_le_bytes());
}
fn put64(b: &mut [u8], at: usize, n: u64) {
    b[at..at + 8].copy_from_slice(&n.to_le_bytes());
}
fn string(b: &mut Vec<u8>, s: &str) -> u32 {
    let offset = b.len() as u32;
    b.extend_from_slice(s.as_bytes());
    b.push(0);
    offset
}
fn common(b: &mut [u8]) {
    put32(b, 0, 0x28635349);
    put32(b, 4, 0x0100600c);
}

/// Entirely made-up cabinet and ISO payloads, generated rather than shipped.
pub(crate) fn synthetic(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut expected = BTreeMap::new();
    let listed: &[(&str, &[&str])] = &[
        (
            "Standard",
            &[
                "Screens/DeepRed.tga",
                "infogrames.mpg",
                "sound/high/spot_any_ui_lightclick.wav",
                "fonts/example.tab",
                "fonts/tahoma12bldnoantip.tab",
                "fonts/tahoma10bldnoantip.tab",
            ],
        ),
        (
            "US",
            &[
                "language/usa/tycoon.off",
                "language/usa/tycoon.bin",
                "language/usa/Warning.tga",
                "language/usa/loading.tga",
            ],
        ),
        (
            "parameters",
            &[
                "parameter.prm",
                "timetable.prm",
                "1930.prm",
                "1940.prm",
                "1950.prm",
                "1960.prm",
                "1970.prm",
                "1980.prm",
                "1990.prm",
                "2000.prm",
            ],
        ),
        (
            "scripts",
            &[
                "MAPS/intromap.lua",
                "FLYBY1/hub.lua",
                "DEFAULT/ai.lua",
                "DEFAULT/auctioncamera.lua",
                "DEFAULT/blocksettings.lua",
                "DEFAULT/buildingsettings.lua",
                "DEFAULT/businesssettings.lua",
                "DEFAULT/commoditysettings.lua",
                "DEFAULT/default.lua",
                "DEFAULT/general.lua",
                "DEFAULT/hub.lua",
                "DEFAULT/sound.lua",
            ],
        ),
        ("Installer", &["never-run.exe"]),
    ];
    let mut groups: Vec<(String, Vec<String>)> = listed
        .iter()
        .map(|(group, files)| {
            (
                (*group).to_owned(),
                files.iter().map(|file| (*file).to_owned()).collect(),
            )
        })
        .collect();
    // Everything else the engine reads at startup and city load.
    for item in crate::player_config::content::engine_content() {
        let Some((group, name)) = item.path.split_once('/') else {
            continue;
        };
        if let Some((_, files)) = groups.iter_mut().find(|(known, _)| known == group)
            && !files.iter().any(|file| file.eq_ignore_ascii_case(name))
        {
            files.push(name.to_owned());
        }
    }
    let count: usize = groups.iter().map(|(_, files)| files.len()).sum();
    let records = count * 4;
    let mut table = vec![0; records + count * 87];
    let mut descriptor = vec![0; 4096];
    put32(&mut descriptor, 12, 4096);
    put32(&mut descriptor, 28, count as u32);
    put32(&mut descriptor, 40, count as u32);
    put32(&mut descriptor, 44, records as u32);
    put32(&mut descriptor, 0x3e, 0x300);
    let mut volume = vec![0; 84];
    common(&mut volume);
    put32(&mut volume, 32, count as u32 - 1);
    let mut index = 0;
    for (group_index, (group, names)) in groups.iter().enumerate() {
        let link = 0x300 + group_index * 12;
        let desc = 0x500 + group_index * 64;
        let name_at = 0x800 + group_index * 64;
        let group = group.as_str();
        put32(&mut descriptor, link + 4, desc as u32);
        if group_index + 1 < groups.len() {
            put32(&mut descriptor, link + 8, (link + 12) as u32);
        }
        put32(&mut descriptor, desc, name_at as u32);
        descriptor[name_at..name_at + group.len()].copy_from_slice(group.as_bytes());
        put32(&mut descriptor, desc + 22, index as u32);
        put32(&mut descriptor, desc + 26, (index + names.len() - 1) as u32);
        for name in names {
            let (directory, leaf) = name.rsplit_once('/').unwrap_or(("", name));
            let path = format!("{group}/{name}");
            let payload = crate::player_config::validation::tests::bytes(&path);
            let directory_at = string(&mut table, directory);
            put32(&mut table, index * 4, directory_at);
            let name_at = string(&mut table, leaf);
            let at = records + index * 87;
            put64(&mut table, at + 2, payload.len() as u64);
            put64(&mut table, at + 10, payload.len() as u64);
            put64(&mut table, at + 18, volume.len() as u64);
            table[at + 26..at + 42].copy_from_slice(&Md5::digest(&payload));
            put32(&mut table, at + 58, name_at);
            put16(&mut table, at + 62, index as u16);
            put16(&mut table, at + 85, 1);
            volume.extend_from_slice(&payload);
            if group != "Installer" {
                expected.insert(path, payload);
            }
            index += 1;
        }
    }
    put32(&mut descriptor, 20, table.len() as u32);
    put32(&mut descriptor, 24, table.len() as u32);
    let mut header = vec![0; 512];
    common(&mut header);
    put32(&mut header, 12, 512);
    put32(&mut header, 16, descriptor.len() as u32);
    header.extend(descriptor);
    header.extend(table);
    let disc = root.join("monopoly tycoon");
    fs::create_dir_all(&disc).unwrap();
    fs::write(disc.join("data1.hdr"), header).unwrap();
    fs::write(disc.join("data1.cab"), volume).unwrap();
    for path in [
        "mc.exe",
        "max/archive.DIR",
        "max/archive.bin",
        "max/BuildEditorModels/BuildFile.dat",
    ] {
        let payload = crate::player_config::validation::tests::bytes(path);
        let output = disc.join(path);
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(output, &payload).unwrap();
        expected.insert(path.into(), payload);
    }
    fs::write(disc.join("setup.exe"), b"never execute this synthetic file").unwrap();
    expected
}
fn walk(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn recurse(root: &Path, at: &Path, result: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                recurse(root, &path, result);
            } else {
                result.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace('\\', "/"),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut result = BTreeMap::new();
    recurse(root, root, &mut result);
    result
}
/// The files of a finished copy, minus the engine's own marker, which must be
/// there: it is what lets a later setup clear the copy away and no other folder.
fn without_marker(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = walk(root);
    assert_eq!(
        files.remove(crate::player_config::staging::MANAGED_MARKER),
        Some(Vec::new()),
        "the copy is not marked as the engine's"
    );
    assert!(
        !files.contains_key(".incomplete"),
        "the copy is still marked incomplete"
    );
    files
}
fn both16(b: &mut [u8], n: u16) {
    b[..2].copy_from_slice(&n.to_le_bytes());
    b[2..4].copy_from_slice(&n.to_be_bytes());
}
fn both32(b: &mut [u8], n: u32) {
    b[..4].copy_from_slice(&n.to_le_bytes());
    b[4..8].copy_from_slice(&n.to_be_bytes());
}
fn rec(name: &[u8], block: usize, size: usize, directory: bool) -> Vec<u8> {
    let len = 33 + name.len() + usize::from(name.len().is_multiple_of(2));
    let mut bytes = vec![0; len];
    bytes[0] = len as u8;
    both32(&mut bytes[2..10], block as u32);
    both32(&mut bytes[10..18], size as u32);
    bytes[25] = if directory { 2 } else { 0 };
    both16(&mut bytes[28..32], 1);
    bytes[32] = name.len() as u8;
    bytes[33..33 + name.len()].copy_from_slice(name);
    bytes
}
pub(crate) fn synthetic_iso(folder: &Path, path: &Path) {
    let files = walk(folder);
    let mut directories = BTreeMap::from([(String::new(), 20usize)]);
    for file in files.keys() {
        for parent in Path::new(file).ancestors().skip(1) {
            if parent.as_os_str().is_empty() {
                break;
            }
            let next = directories.len() + 20;
            directories
                .entry(parent.to_str().unwrap().into())
                .or_insert(next);
        }
    }
    let mut next = 20 + directories.len();
    let mut blocks = BTreeMap::new();
    for (name, contents) in &files {
        blocks.insert(name.clone(), next);
        next += contents.len().div_ceil(2048).max(1);
    }
    let mut image = vec![0; next * 2048];
    for (sector, kind) in [(16, 1), (17, 255)] {
        let bytes = &mut image[sector * 2048..(sector + 1) * 2048];
        bytes[0] = kind;
        bytes[1..6].copy_from_slice(b"CD001");
        bytes[6] = 1;
        if kind == 1 {
            both32(&mut bytes[80..88], next as u32);
            both16(&mut bytes[120..124], 1);
            both16(&mut bytes[124..128], 1);
            both16(&mut bytes[128..132], 2048);
            let record = rec(&[0], 20, 2048, true);
            bytes[156..156 + record.len()].copy_from_slice(&record);
        }
    }
    for (dir, block) in &directories {
        let parent = Path::new(dir).parent().and_then(Path::to_str).unwrap_or("");
        let mut records = vec![
            rec(&[0], *block, 2048, true),
            rec(&[1], directories[parent], 2048, true),
        ];
        for (child, child_block) in &directories {
            if !child.is_empty()
                && Path::new(child).parent().and_then(Path::to_str) == Some(dir.as_str())
            {
                records.push(rec(
                    Path::new(child)
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .as_bytes(),
                    *child_block,
                    2048,
                    true,
                ));
            }
        }
        for (file, contents) in &files {
            if Path::new(file).parent().and_then(Path::to_str) == Some(dir.as_str()) {
                records.push(rec(
                    format!(
                        "{};1",
                        Path::new(file).file_name().unwrap().to_str().unwrap()
                    )
                    .as_bytes(),
                    blocks[file],
                    contents.len(),
                    false,
                ));
            }
        }
        let mut at = block * 2048;
        for record in records {
            assert!(at + record.len() <= (block + 1) * 2048);
            image[at..at + record.len()].copy_from_slice(&record);
            at += record.len();
        }
    }
    for (file, contents) in files {
        let at = blocks[&file] * 2048;
        image[at..at + contents.len()].copy_from_slice(&contents);
    }
    fs::write(path, image).unwrap();
}
fn plan(path: &Path) -> Box<DiscPlan> {
    match detect(path).unwrap() {
        Detected::Disc(plan) => plan,
        _ => panic!("expected disc"),
    }
}
#[test]
fn disc_folder_and_iso_detection_plan_extract_verify_and_save_config() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP");
    let folder = scratch.0.join("source");
    let expected = synthetic(&folder);
    let originals = walk(&folder);
    let iso = scratch.0.join("disc.iso");
    synthetic_iso(&folder, &iso);
    for source in [&folder, &folder.join("monopoly tycoon"), &iso] {
        let plan = plan(source);
        assert_eq!(
            plan.total_bytes,
            expected.values().map(|b| b.len() as u64).sum::<u64>()
        );
        assert_eq!(plan.file_count(), expected.len());
        let data = scratch.0.join(format!(
            "data-{}",
            source.file_name().unwrap().to_string_lossy()
        ));
        let mut observed = Vec::new();
        let staged = plan
            .extract(
                &data,
                |_| Ok(plan.total_bytes),
                |p| {
                    observed.push(p.completed_bytes);
                    true
                },
            )
            .unwrap();
        let mut config = Config::parse(r#"{"version":1,"engine":{"example":true}}"#).unwrap();
        let config_file = scratch.0.join("config/config.json");
        let paths = staged.save(&mut config, &config_file).unwrap();
        assert_eq!(without_marker(&paths.assets), expected);
        assert!(
            paths
                .assets
                .canonicalize()
                .unwrap()
                .starts_with(data.canonicalize().unwrap())
        );
        assert!(!paths.assets.starts_with(config_file.parent().unwrap()));
        assert_eq!(Config::load(&config_file).unwrap().game, Some(paths));
        assert_eq!(config.extensions["engine"]["example"], true);
        assert_eq!(observed.first(), Some(&0));
        assert_eq!(observed.last(), Some(&plan.total_bytes));
        assert!(observed.windows(2).all(|pair| pair[0] <= pair[1]));
    }
    assert_eq!(walk(&folder), originals);
}
#[test]
fn cancellation_and_crash_leftovers_redo_without_half_config() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP");
    let folder = scratch.0.join("source");
    let expected = synthetic(&folder);
    let plan = plan(&folder);
    let data = scratch.0.join("data");
    let config_file = scratch.0.join("config/config.json");
    let error = plan
        .extract(&data, |_| Ok(u64::MAX), |p| p.completed_bytes < 60)
        .err()
        .unwrap();
    assert!(error.contains("cancelled"));
    assert!(!config_file.exists());
    assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
    let leftover = data.join("disc-crashed");
    fs::create_dir_all(&leftover).unwrap();
    fs::write(leftover.join(".incomplete"), b"").unwrap();
    fs::write(leftover.join("mc.exe"), b"partial").unwrap();
    assert!(plan.description(&data).contains("copy was interrupted"));
    let staged = plan.extract(&data, |_| Ok(u64::MAX), |_| true).unwrap();
    let paths = staged.save(&mut Config::default(), &config_file).unwrap();
    assert_eq!(without_marker(&paths.assets), expected);
    assert_eq!(fs::read(leftover.join("mc.exe")).unwrap(), b"partial");
}
#[test]
fn no_space_invalid_sources_and_config_failure_never_publish() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP");
    let folder = scratch.0.join("source");
    synthetic(&folder);
    let plan = plan(&folder);
    let data = scratch.0.join("data");
    assert!(
        plan.extract(
            &data,
            |_| Ok(plan.total_bytes - 1),
            |_| panic!("no extraction after no-space")
        )
        .err()
        .unwrap()
        .contains("Not enough free disk space")
    );
    assert!(!data.exists());
    assert!(
        plan.extract(&folder.join("inside-source"), |_| Ok(u64::MAX), |_| true)
            .is_err()
    );
    assert!(!folder.join("inside-source").exists());
    let staged = plan.extract(&data, |_| Ok(u64::MAX), |_| true).unwrap();
    let output = staged.paths.assets.clone();
    let bad_config = scratch.0.join("not-a-directory");
    fs::write(&bad_config, b"unchanged").unwrap();
    assert!(
        staged
            .save(&mut Config::default(), &bad_config.join("config.json"))
            .is_err()
    );
    assert!(!output.exists());
    assert_eq!(fs::read(bad_config).unwrap(), b"unchanged");
    fs::remove_file(folder.join("monopoly tycoon/max/archive.bin")).unwrap();
    let incomplete = detect(&folder).err().unwrap();
    assert!(
        incomplete
            .message
            .contains("missing a game file: archive.bin"),
        "{}",
        incomplete.message
    );
    assert!(
        incomplete
            .technical
            .contains("Incomplete disc: missing max/archive.bin")
    );
    let iso = scratch.0.join("broken.iso");
    fs::write(&iso, b"not an ISO").unwrap();
    let broken = detect(&iso).err().unwrap();
    assert!(
        broken.message.contains("not a game disc image"),
        "{}",
        broken.message
    );
    assert!(!broken.message.contains("buffer"));
}
#[cfg(unix)]
#[test]
fn source_symlinks_and_destination_aliases_cannot_modify_the_disc() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP_SAFETY");
    let folder = scratch.0.join("source");
    synthetic(&folder);
    let plan = plan(&folder);
    let alias = scratch.0.join("alias");
    std::os::unix::fs::symlink(&folder, &alias).unwrap();
    for destination in [
        alias.join("inside"),
        scratch.0.join("missing/../alias/inside"),
    ] {
        assert!(
            plan.extract(&destination, |_| Ok(u64::MAX), |_| true)
                .is_err()
        );
    }
    assert!(!folder.join("inside").exists());
    let payload = folder.join("monopoly tycoon/max/archive.bin");
    fs::remove_file(&payload).unwrap();
    std::os::unix::fs::symlink(scratch.0.join("unrelated"), &payload).unwrap();
    assert!(detect(&folder).is_err());
}
#[test]
fn required_file_keys_use_portable_separators() {
    assert_eq!(
        path_key(&Path::new("Standard").join("Screens").join("DeepRed.tga")),
        "standard/screens/deepred.tga"
    );
}
#[test]
fn data_locations_are_separate_from_config() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP_LOCATIONS");
    let root = &scratch.0;
    let env = |name: &str| {
        Some(root.join(match name {
            "LOCALAPPDATA" => "local",
            "XDG_DATA_HOME" => "data",
            _ => "home/player",
        }))
    };
    assert_eq!(
        data_directory_for("windows", env).unwrap(),
        root.join("local/OpenMT2001/game-data")
    );
    assert_eq!(
        data_directory_for("linux", env).unwrap(),
        root.join("data/OpenMT2001/game-data")
    );
    assert_eq!(
        data_directory_for("macos", env).unwrap(),
        root.join("home/player/Library/Application Support/OpenMT2001/game-data")
    );
}
#[test]
#[ignore = "requires EXTRACTED_DISC, DISTRIBUTION_ISO and INSTALLER private fixtures"]
fn original_disc_folder_and_iso_match_every_preserved_engine_file() {
    let expected = crate::fixtures::path("INSTALLER");
    let disc = crate::fixtures::path("EXTRACTED_DISC");
    let iso = crate::fixtures::path("DISTRIBUTION_ISO");
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP_ORIGINAL");
    for (index, source) in [&disc, &iso].into_iter().enumerate() {
        let plan = plan(source);
        let staged = plan
            .extract(&scratch.0.join(index.to_string()), available_space, |_| {
                true
            })
            .unwrap();
        staged.paths.validate().unwrap();
        let root = &staged.paths.assets;
        let mut compared = 0;
        for group in ["Standard", "US", "parameters", "scripts"] {
            let mut pending = vec![expected.join(group)];
            while let Some(at) = pending.pop() {
                for entry in fs::read_dir(at).unwrap() {
                    let input = entry.unwrap().path();
                    if input.is_dir() {
                        pending.push(input);
                    } else {
                        let output = root.join(input.strip_prefix(&expected).unwrap());
                        assert_eq!(
                            hash(&output).unwrap(),
                            hash(&input).unwrap(),
                            "{}",
                            output.display()
                        );
                        compared += 1;
                    }
                }
            }
        }
        // Compare all selected entries too, catching additions/wrong layouts.
        for item in &plan.items {
            let original = match &item.input {
                Input::Cabinet(_) => expected.join(&item.path),
                Input::Loose(_) => disc.content_join("monopoly tycoon").join(&item.path),
            };
            assert_eq!(
                hash(&root.join(&item.path)).unwrap(),
                hash(&original).unwrap(),
                "{}",
                item.path.display()
            );
        }
        assert_eq!(
            super::super::discovery::executable_version(
                &super::super::discovery::digest(&staged.paths.executable).unwrap()
            ),
            "1.0"
        );
        eprintln!(
            "disc source {index}: verified {} planned files, {} bytes, {compared} preserved cabinet files",
            plan.file_count(),
            plan.total_bytes
        );
    }
}

#[test]
fn published_config_sync_failure_keeps_the_import_it_names() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_PUBLICATION_SYNC_FAULT");
    let source = scratch.0.join("source");
    synthetic(&source);
    let Detected::Disc(plan) = detect(&source).unwrap() else {
        panic!("disc fixture")
    };
    let staged = plan
        .extract(&scratch.0.join("data"), |_| Ok(u64::MAX), |_| true)
        .unwrap();
    let paths = staged.paths.clone();
    let file = scratch.0.join("settings/config.json");
    crate::durable_write::fail_next_post_publication_sync();
    let error = staged.save(&mut Config::default(), &file).unwrap_err();
    assert!(error.contains("published"), "{error}");
    assert_eq!(Config::load(&file).unwrap().game, Some(paths.clone()));
    assert!(
        paths.assets.is_dir(),
        "a published configuration must not point at deleted imported files"
    );
    paths.validate().unwrap();
}
#[test]
fn bad_folder_is_explained_in_plain_words_and_keeps_the_technical_detail_for_the_log() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("invented downloads");
    fs::create_dir(&folder).unwrap();
    let problem = detect(&folder).err().unwrap();
    let text = &problem.message;
    assert!(
        text.starts_with("You chose 'invented downloads'."),
        "{text}"
    );
    assert!(
        text.contains("does not look like Monopoly Tycoon"),
        "{text}"
    );
    assert!(text.contains("installed"), "{text}");
    for developer in [
        "data1.hdr",
        "Folder check",
        "Disc/image check",
        "2048-byte-sector",
    ] {
        assert!(!text.contains(developer), "{developer}: {text}");
    }
    assert!(problem.technical.contains("data1.hdr was not found"));
    assert!(problem.technical.contains("Folder check:"));
    assert_eq!(
        text.matches("invented downloads").count(),
        1,
        "the name is said once"
    );
}
#[test]
fn an_installed_folder_without_its_scene_archive_is_called_a_minimum_install() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("Tycoon install");
    fs::create_dir_all(&folder).unwrap();
    crate::player_config::discovery::tests::tree(&folder);
    // A complete installed folder is accepted.
    assert!(matches!(detect(&folder), Ok(Detected::Installed(_))));
    // Not one file of the scene archive is there, as the Minimum setup type
    // leaves it: the cause is named, not three file names.
    fs::remove_dir_all(folder.join("max")).unwrap();
    let problem = detect(&folder).err().unwrap();
    let text = &problem.message;
    assert!(text.starts_with("You chose 'Tycoon install'."), "{text}");
    assert!(
        text.contains("This looks like a Minimum install: the original installer left part of the game on the disc."),
        "{text}"
    );
    assert!(
        text.contains("Choose your game disc or its ISO file instead (it has everything)."),
        "{text}"
    );
    for developer in ["archive", "BuildFile", "missing"] {
        assert!(!text.contains(developer), "{developer}: {text}");
    }
    assert!(
        problem.technical.contains("archive.DIR"),
        "{}",
        problem.technical
    );
    assert!(
        super::problem::tests_support::lines(text, 28) <= 11,
        "{text}"
    );
    // The scene folder is there but one file is not: the same words.
    crate::player_config::discovery::tests::tree(&folder);
    fs::remove_file(folder.join("max/archive.bin")).unwrap();
    let one = detect(&folder).err().unwrap();
    assert!(one.message.contains("Minimum install"), "{}", one.message);
    // Something else gone as well: the plain list of files, no guess.
    fs::remove_file(folder.join("scripts/DEFAULT/hub.lua")).unwrap();
    let both = detect(&folder).err().unwrap();
    assert!(!both.message.contains("Minimum"), "{}", both.message);
    assert!(
        both.message.contains("missing 2 game files"),
        "{}",
        both.message
    );
}
#[test]
fn copy_confirmation_uses_player_words_and_readable_space_units() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("invented disc");
    synthetic(&folder);
    let plan = plan(&folder);
    let text = plan.description(&temp.path().join("engine data"));
    assert!(text.contains("copy"));
    assert!(text.contains("MB"));
    assert!(text.contains("original files stay unchanged"));
    assert!(!text.contains("five game paths"));
    assert!(!text.contains("exactly"));
}

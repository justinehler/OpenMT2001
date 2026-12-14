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

type Groups<'a> = &'a [(&'a str, &'a [&'a str])];

/// The files the engine reads from the top of the game folder.
const SCENE: [&str; 4] = [
    "mc.exe",
    "max/archive.DIR",
    "max/archive.bin",
    "max/BuildEditorModels/BuildFile.dat",
];
/// The language of a disc made for one region: inside the regional group.
const REGIONAL: Groups = &[(
    "US",
    &[
        "language/usa/tycoon.off",
        "language/usa/tycoon.bin",
        "language/usa/Warning.tga",
        "language/usa/loading.tga",
    ],
)];
/// A disc in several languages: one group for each, under a name of its own,
/// and no legal-notice picture. English is deliberately not the first group.
const BY_LANGUAGE: Groups = &[
    (
        "Invented Second Tongue",
        &[
            "language/f/tycoon.off",
            "language/f/tycoon.bin",
            "language/f/loading.tga",
        ],
    ),
    (
        "Invented First Tongue",
        &[
            "language/gb/tycoon.off",
            "language/gb/tycoon.bin",
            "language/gb/loading.tga",
        ],
    ),
    (
        "Invented Third Tongue",
        &[
            "language/hol/tycoon.off",
            "language/hol/tycoon.bin",
            "language/hol/loading.tga",
        ],
    ),
];

/// How a made-up disc is laid out.
#[derive(Clone, Copy)]
pub(crate) struct Layout<'a> {
    /// The groups that hold language files.
    pub languages: Groups<'a>,
    /// Further groups: installer support groups (`<...>`) setup must leave on
    /// the disc, and any other game data.
    pub more: Groups<'a>,
    /// The folder of the source that holds `data1.hdr`.
    pub folder: &'a str,
    /// The folder that holds the program and the scene archive loose; none
    /// when the edition packs them into the cabinet (put them in `more`).
    pub loose: Option<&'a str>,
    /// Whether the publisher movie is on the disc.
    pub movie: bool,
}
impl<'a> Layout<'a> {
    pub(crate) const REGIONAL: Layout<'static> = Layout {
        languages: REGIONAL,
        more: &[],
        folder: "monopoly tycoon",
        loose: Some("monopoly tycoon"),
        movie: true,
    };
}

/// Entirely made-up cabinet and ISO payloads, generated rather than shipped.
pub(crate) fn synthetic(root: &Path) -> BTreeMap<String, Vec<u8>> {
    synthetic_with(root, Layout::REGIONAL)
}
/// The same made-up disc in several languages (see `BY_LANGUAGE`).
pub(crate) fn synthetic_by_language(root: &Path) -> BTreeMap<String, Vec<u8>> {
    synthetic_with(
        root,
        Layout {
            languages: BY_LANGUAGE,
            ..Layout::REGIONAL
        },
    )
}
/// Returns the files a copy must hold, by their place in the copy.
pub(crate) fn synthetic_with(root: &Path, layout: Layout) -> BTreeMap<String, Vec<u8>> {
    let mut expected = BTreeMap::new();
    let shared: Groups = &[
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
        ("<Support>Installer", &["never-run.exe"]),
    ];
    let mut groups: Vec<(String, Vec<String>)> = shared
        .iter()
        .chain(layout.languages)
        .chain(layout.more)
        .map(|(group, files)| {
            (
                (*group).to_owned(),
                files
                    .iter()
                    .filter(|file| layout.movie || !file.ends_with(".mpg"))
                    .map(|file| (*file).to_owned())
                    .collect(),
            )
        })
        .collect();
    // Everything else the engine reads at startup and city load.
    for item in crate::player_config::content::engine_content() {
        let Some((group, name)) = item.path.split_once('/') else {
            continue;
        };
        if !layout.movie && item.optional {
            continue;
        }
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
            // Groups the installer reserves for itself start with `<`; every
            // other group is game data.
            if !group.starts_with('<') {
                // A program or scene file packed into the cabinet is copied to
                // the place the engine reads it.
                let packed = SCENE.iter().find(|place| place.eq_ignore_ascii_case(name));
                expected.insert(packed.map_or(path, |place| (*place).to_owned()), payload);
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
    let disc = root.join(layout.folder);
    fs::create_dir_all(&disc).unwrap();
    fs::write(disc.join("data1.hdr"), header).unwrap();
    fs::write(disc.join("data1.cab"), volume).unwrap();
    if let Some(loose) = layout.loose {
        let loose = root.join(loose);
        for path in SCENE {
            let payload = crate::player_config::validation::tests::bytes(path);
            let output = loose.join(path);
            fs::create_dir_all(output.parent().unwrap()).unwrap();
            fs::write(output, &payload).unwrap();
            expected.insert(path.into(), payload);
        }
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

/// Copies the plan to a private place and returns the files it holds there,
/// without the marker of an unfinished copy.
fn copied(plan: &DiscPlan, scratch: &Path, name: &str) -> (StagedGame, BTreeMap<String, Vec<u8>>) {
    let staged = plan
        .extract(&scratch.join(name), |_| Ok(u64::MAX), |_| true)
        .unwrap();
    let mut files = walk(&staged.paths.assets);
    assert!(files.remove(".incomplete").is_some(), "not published yet");
    assert!(
        files
            .remove(crate::player_config::staging::MANAGED_MARKER)
            .is_some(),
        "the copy is marked as the engine's"
    );
    (staged, files)
}
fn english() -> crate::player_config::language::Pretend {
    crate::player_config::language::Pretend::computer_speaks("en_US")
}

#[test]
fn a_disc_in_several_languages_copies_each_one_and_starts_in_english() {
    let _english = english();
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_BY_LANGUAGE");
    let folder = scratch.0.join("source");
    let expected = synthetic_by_language(&folder);
    let originals = walk(&folder);
    let iso = scratch.0.join("disc.iso");
    synthetic_iso(&folder, &iso);
    for (index, source) in [&folder, &iso].into_iter().enumerate() {
        let plan = plan(source);
        // English first although its group is not the first on the disc, then
        // the others by folder name.
        assert_eq!(plan.locales(), ["gb", "f", "hol"]);
        assert_eq!(plan.file_count(), expected.len());
        let (staged, files) = copied(&plan, &scratch.0, &format!("data-{index}"));
        // Every group is copied as the cabinet names it; a language is found
        // by its files, not by the name of the group that holds it.
        assert_eq!(files, expected);
        assert_eq!(
            staged.paths.language,
            staged
                .paths
                .assets
                .join("Invented First Tongue/language/gb")
        );
        // No language here shows the legal notice, so the copy is complete
        // without that picture.
        assert!(!expected.keys().any(|name| name.contains("Warning")));
        staged.paths.validate().unwrap();
        assert!(crate::player_config::content::missing(&staged.paths, false).is_empty());
        // Finished, the copy is itself a folder setup accepts.
        fs::remove_file(staged.paths.assets.join(".incomplete")).unwrap();
        let Detected::Installed(again) = detect(&staged.paths.assets).ok().unwrap() else {
            panic!("a finished copy is an installed folder");
        };
        assert_eq!(again.language, staged.paths.language);
    }
    assert_eq!(walk(&folder), originals);
}
/// A plain image written as raw CD sectors (sync, header, data, padding).
fn as_raw_sectors(plain: &[u8]) -> Vec<u8> {
    const SYNC: [u8; 12] = [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0];
    let mut raw = Vec::new();
    for (number, sector) in plain.chunks(2048).enumerate() {
        let mut physical = vec![0u8; 2352];
        physical[..12].copy_from_slice(&SYNC);
        physical[12..16].copy_from_slice(&[0, 2, number as u8, 1]);
        physical[16..16 + sector.len()].copy_from_slice(sector);
        raw.extend(physical);
    }
    raw
}
#[test]
fn a_cue_sheet_or_descriptor_opens_the_disc_it_describes() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_DESCRIPTORS");
    let folder = scratch.0.join("source");
    let expected = synthetic_by_language(&folder);
    let plain = scratch.0.join("plain.iso");
    synthetic_iso(&folder, &plain);
    let raw = as_raw_sectors(&fs::read(&plain).unwrap());
    let cases = [
        (
            "Game.bin",
            "Game.cue",
            "FILE \"game.BIN\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        ),
        ("Game.img", "Game.ccd", "[CloneCD]\nVersion=3\n"),
        ("Game.mdf", "Game.mds", "MEDIA DESCRIPTOR"),
    ];
    for (index, (data, descriptor, text)) in cases.into_iter().enumerate() {
        let place = scratch.0.join(format!("disc-{index}"));
        fs::create_dir_all(&place).unwrap();
        fs::write(place.join(data), &raw).unwrap();
        fs::write(place.join(descriptor), text).unwrap();
        // The description opens the disc, and so does the data file.
        for source in [place.join(descriptor), place.join(data)] {
            let plan = plan(&source);
            assert_eq!(plan.file_count(), expected.len(), "{descriptor}");
            let (_, files) = copied(&plan, &scratch.0, &format!("raw-{index}"));
            assert_eq!(files, expected, "{descriptor}");
        }
    }
    // A sheet that names nothing beside it is refused in plain words.
    let lost = scratch.0.join("lost");
    fs::create_dir_all(&lost).unwrap();
    fs::write(lost.join("Lost.cue"), "FILE \"gone.bin\" BINARY\n").unwrap();
    let error = DiscPlan::open(&lost.join("Lost.cue")).err().unwrap();
    assert!(error.to_string().contains("disc image file"), "{error}");
}
#[test]
fn the_language_the_computer_speaks_is_the_default_when_the_disc_has_it() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_OS_LANGUAGE");
    let folder = scratch.0.join("source");
    synthetic_by_language(&folder);
    for (tag, first) in [
        ("fr_CA.UTF-8", "f"),
        ("nl-NL", "hol"),
        ("en_GB", "gb"),
        // Languages the disc lacks leave English.
        ("de_DE", "gb"),
        ("ja_JP", "gb"),
    ] {
        let _computer = crate::player_config::language::Pretend::computer_speaks(tag);
        let plan = plan(&folder);
        assert_eq!(plan.locales()[0], first, "{tag}");
        assert_eq!(plan.locales().len(), 3, "{tag}");
        let (staged, _) = copied(&plan, &scratch.0, &format!("data-{tag}"));
        assert_eq!(
            staged.paths.language.file_name().unwrap().to_string_lossy(),
            first,
            "{tag}"
        );
    }
}
#[test]
fn a_disc_for_one_region_keeps_its_layout_and_its_one_language() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("source");
    let expected = synthetic(&folder);
    let plan = plan(&folder);
    assert_eq!(plan.locales(), ["usa"]);
    assert!(expected.contains_key("US/language/usa/Warning.tga"));
    assert_eq!(plan.file_count(), expected.len());
}
#[test]
fn any_folder_with_both_text_banks_is_a_language_whatever_it_is_called() {
    let _english = english();
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("source");
    let more: Groups = &[
        (
            "Euro Pack",
            &[
                "Language/Nederlands/TYCOON.OFF",
                "Language/Nederlands/Tycoon.Bin",
                "Language/Nederlands/loading.tga",
            ],
        ),
        // One bank is not a language; neither is a folder too deep.
        ("Half", &["language/zz/tycoon.bin"]),
        (
            "Deep",
            &[
                "language/ita/more/tycoon.off",
                "language/ita/more/tycoon.bin",
            ],
        ),
        // A group the installer keeps for itself.
        (
            "<Support>Languages",
            &["language/spa/tycoon.off", "language/spa/tycoon.bin"],
        ),
    ];
    let expected = synthetic_with(
        &folder,
        Layout {
            more,
            ..Layout::REGIONAL
        },
    );
    let plan = plan(&folder);
    assert_eq!(plan.locales(), ["usa", "Nederlands"]);
    assert_eq!(plan.file_count(), expected.len());
    let (staged, files) = copied(&plan, temp.path(), "data");
    assert_eq!(files, expected);
    assert!(!files.keys().any(|name| name.contains("spa/")));
    // Setup reads the copy's languages the same way. The unknown name is only
    // a label; a folder named for a language the game shipped in (`ita`) is
    // kept as one a patch may still fill in, but a folder with one bank and
    // an unknown name (`zz`) is not a language.
    let names: Vec<String> = crate::player_config::language::folders(&staged.paths.assets, None)
        .iter()
        .map(|folder| folder.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["usa", "ita", "Nederlands"]);
}
#[test]
fn the_installer_header_may_be_a_few_folders_down_with_the_program_above_it() {
    let _english = english();
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_NESTED");
    for (name, layout, found) in [
        // An installer in its own folder, the program and scene at the top.
        (
            "setup",
            Layout {
                folder: "Setup/Disk1",
                loose: Some(""),
                ..Layout::REGIONAL
            },
            true,
        ),
        // A short 8.3 name three folders down.
        (
            "short",
            Layout {
                folder: "Game/Disc/MONOPO~1",
                loose: Some("Game/Disc/MONOPO~1"),
                ..Layout::REGIONAL
            },
            true,
        ),
        // Four folders down is too far.
        (
            "deep",
            Layout {
                folder: "a/b/c/d",
                loose: Some("a/b/c/d"),
                ..Layout::REGIONAL
            },
            false,
        ),
    ] {
        let folder = scratch.0.join(name);
        let expected = synthetic_with(&folder, layout);
        let iso = scratch.0.join(format!("{name}.iso"));
        synthetic_iso(&folder, &iso);
        for source in [&folder, &iso] {
            match (found, detect(source)) {
                (true, Ok(Detected::Disc(plan))) => {
                    assert_eq!(plan.file_count(), expected.len(), "{name}");
                    let (_, files) = copied(&plan, &scratch.0, &format!("{name}-data"));
                    assert_eq!(files, expected, "{name}");
                }
                (false, Err(problem)) => {
                    assert!(
                        problem.technical.contains("data1.hdr was not found"),
                        "{}",
                        problem.technical
                    );
                }
                (_, other) => panic!("{name}: {:?}", other.err().map(|p| p.technical)),
            }
        }
    }
}
#[test]
fn the_folder_named_for_the_game_wins_over_a_neighbouring_installer() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_NEIGHBOURS");
    let folder = scratch.0.join("source");
    let expected = synthetic_with(
        &folder,
        Layout {
            folder: "Monopoly Tycoon Disc",
            loose: Some("Monopoly Tycoon Disc"),
            ..Layout::REGIONAL
        },
    );
    // Another installer's header beside it, as bad as can be.
    fs::create_dir_all(folder.join("Aaa Other Game")).unwrap();
    fs::write(folder.join("Aaa Other Game/data1.hdr"), b"not a header").unwrap();
    let plan = plan(&folder);
    assert_eq!(plan.file_count(), expected.len());
}
#[test]
fn an_edition_that_packs_the_program_and_scene_files_into_the_cabinet_is_copied_whole() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_PACKED");
    let folder = scratch.0.join("source");
    let more: Groups = &[(
        "Program Files",
        &[
            "mc.exe",
            "max/archive.DIR",
            "max/archive.bin",
            "max/BuildEditorModels/BuildFile.dat",
        ],
    )];
    let expected = synthetic_with(
        &folder,
        Layout {
            more,
            loose: None,
            ..Layout::REGIONAL
        },
    );
    for name in SCENE {
        assert!(expected.contains_key(name), "{name}");
    }
    let iso = scratch.0.join("disc.iso");
    synthetic_iso(&folder, &iso);
    for (index, source) in [&folder, &iso].into_iter().enumerate() {
        let plan = plan(source);
        let (staged, files) = copied(&plan, &scratch.0, &format!("data-{index}"));
        assert_eq!(files, expected);
        staged.paths.validate().unwrap();
        // The program can be read in place from the cabinet to name its release.
        #[cfg(feature = "native")]
        assert_eq!(plan.release(), "unrecognized");
    }
}
#[test]
fn a_disc_without_the_publisher_movie_is_as_good_as_an_installed_folder_without_it() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_NO_MOVIE");
    let folder = scratch.0.join("source");
    let expected = synthetic_with(
        &folder,
        Layout {
            movie: false,
            ..Layout::REGIONAL
        },
    );
    assert!(!expected.keys().any(|name| name.ends_with(".mpg")));
    let iso = scratch.0.join("disc.iso");
    synthetic_iso(&folder, &iso);
    for (index, source) in [&folder, &iso].into_iter().enumerate() {
        let plan = plan(source);
        let (staged, files) = copied(&plan, &scratch.0, &format!("data-{index}"));
        assert_eq!(files, expected);
        staged.paths.validate().unwrap();
        // The report says so, and does not call the copy broken.
        let gaps = crate::player_config::content::missing(&staged.paths, false);
        assert_eq!(gaps.len(), 1);
        assert!(!gaps[0].fatal);
        assert_eq!(gaps[0].files, ["Standard/infogrames.mpg"]);
    }
}
#[test]
fn a_disc_that_holds_the_game_already_unpacked_is_copied_without_an_installer() {
    let _english = english();
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_UNPACKED");
    let tree = scratch.0.join("source/Monopoly Tycoon");
    let paths = crate::player_config::discovery::tests::tree(&tree);
    // What an uninstaller and a player leave beside the game stays behind.
    fs::create_dir_all(tree.join("save")).unwrap();
    fs::write(tree.join("save/slot1.sav"), b"invented").unwrap();
    fs::write(
        tree.join("unins000.exe"),
        b"never execute this synthetic file",
    )
    .unwrap();
    // A group's own language folder is kept too.
    let group = tree.join("English/language/gb");
    fs::create_dir_all(&group).unwrap();
    for name in ["tycoon.off", "tycoon.bin", "loading.tga"] {
        fs::write(group.join(name), b"invented").unwrap();
    }
    let originals = walk(&scratch.0.join("source"));
    let iso = scratch.0.join("disc.iso");
    synthetic_iso(&scratch.0.join("source"), &iso);
    let Detected::Disc(plan) = detect(&iso).ok().unwrap() else {
        panic!("an image holding an unpacked game is a disc to copy");
    };
    assert_eq!(plan.locales(), ["usa", "gb"]);
    let (staged, files) = copied(&plan, &scratch.0, "data");
    assert!(files.contains_key("mc.exe"));
    assert!(files.contains_key("gamedata/infogrames.mpg"));
    assert!(files.contains_key("English/language/gb/tycoon.bin"));
    assert!(
        files
            .keys()
            .all(|name| !name.starts_with("save/") && !name.contains("unins"))
    );
    assert_eq!(files.len(), walk(&paths.assets).len() - 2);
    staged.paths.validate().unwrap();
    assert!(crate::player_config::content::missing(&staged.paths, false).is_empty());
    assert_eq!(walk(&scratch.0.join("source")), originals);
}
#[test]
fn a_folder_setup_unpacked_before_or_an_extractor_made_is_accepted_but_not_a_half_copy() {
    let _english = english();
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_UNSHIELD");
    let folder = scratch.0.join("source");
    synthetic_by_language(&folder);
    let plan = plan(&folder);
    let (staged, files) = copied(&plan, &scratch.0, "data");
    // While copying, the folder is marked unfinished and is not a game.
    let unfinished = detect(&staged.paths.assets).err().unwrap();
    assert!(
        unfinished.technical.contains("did not finish"),
        "{}",
        unfinished.technical
    );
    fs::remove_file(staged.paths.assets.join(".incomplete")).unwrap();
    let Detected::Installed(found) = detect(&staged.paths.assets).ok().unwrap() else {
        panic!("a finished copy is a game folder");
    };
    assert_eq!(found.assets, staged.paths.assets.canonicalize().unwrap());
    assert!(found.validate().is_ok());
    assert_eq!(files.len(), plan.file_count());
    // Installer or patch pieces without the parameters and scripts are not.
    let pieces = scratch.0.join("pieces");
    fs::create_dir_all(pieces.join("Standard")).unwrap();
    assert!(
        detect(&pieces)
            .err()
            .unwrap()
            .technical
            .contains("installer or patch pieces")
    );
}
#[test]
fn stray_files_in_a_disc_folder_do_not_stop_setup_reading_the_rest() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_STRAY");
    let folder = scratch.0.join("source");
    let expected = synthetic(&folder);
    let disc = folder.join("monopoly tycoon");
    // Two names that differ only in letter case.
    let _ = fs::write(disc.join("README.TXT"), b"x");
    let _ = fs::write(disc.join("readme.txt"), b"y");
    // The marker a folder with a custom icon holds, a trailing-dot name, a
    // Windows-reserved name, a non-Unicode name and symlinks. Created only on
    // Unix: Win32 path normalisation silently strips the trailing dot from
    // `Thumbs.db.` and creates an ordinary `Thumbs.db` file instead.
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let _ = fs::write(disc.join("Icon\r"), b"");
        let _ = fs::write(disc.join("max/Thumbs.db."), b"x");
        let _ = fs::write(disc.join("max/CON.txt"), b"x");
        let odd = disc.join(std::ffi::OsStr::from_bytes(b"max/\xff\xfe broken"));
        let _ = fs::write(odd, b"x");
        std::os::unix::fs::symlink("/", disc.join("Applications")).unwrap();
        std::os::unix::fs::symlink(disc.join("setup.exe"), disc.join("max/shortcut")).unwrap();
    }
    let plan = plan(&folder);
    assert_eq!(plan.file_count(), expected.len());
    let (staged, files) = copied(&plan, &scratch.0, "data");
    assert_eq!(files, expected);
    staged.paths.validate().unwrap();
    // A link in the place of something the game needs is still named.
    #[cfg(unix)]
    {
        fs::remove_file(disc.join("mc.exe")).unwrap();
        std::os::unix::fs::symlink(disc.join("setup.exe"), disc.join("mc.exe")).unwrap();
        let problem = detect(&folder).err().unwrap();
        assert!(problem.message.contains("mc.exe"), "{}", problem.message);
        assert!(
            problem.message.to_lowercase().contains("shortcut")
                || problem.message.to_lowercase().contains("link"),
            "{}",
            problem.message
        );
    }
}
#[test]
fn a_drive_the_system_will_not_resolve_is_still_a_source() {
    fn refuses(_: &Path) -> io::Result<PathBuf> {
        Err(io::Error::from_raw_os_error(1))
    }
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_DRIVE_ROOT");
    let folder = scratch.0.join("source");
    synthetic(&folder);
    // The disc's root is a folder the system refuses to canonicalize, as the
    // root of an optical drive can be on Windows.
    let media = Media::open_with(&folder, refuses).unwrap();
    assert!(
        media
            .list("monopoly tycoon")
            .unwrap()
            .iter()
            .any(|entry| entry.name == "data1.hdr")
    );
    assert!(media.open_file("monopoly tycoon/mc.exe").is_ok());
}
#[test]
fn a_disc_without_a_complete_language_says_which_file_is_missing() {
    let temp = tempfile::tempdir().unwrap();
    // No language at all: the text bank is what is missing.
    let none = temp.path().join("none");
    synthetic_with(
        &none,
        Layout {
            languages: &[],
            ..Layout::REGIONAL
        },
    );
    let problem = detect(&none).err().unwrap();
    assert!(
        problem
            .technical
            .contains("Incomplete disc: missing language/usa/tycoon.bin"),
        "{}",
        problem.technical
    );
    assert!(!problem.message.contains("usa/"), "{}", problem.message);
    // The language the copy would start in lacks its loading picture.
    let partial = temp.path().join("partial");
    let short: Groups = &[(
        "Invented Only Tongue",
        &["language/ger/tycoon.off", "language/ger/tycoon.bin"],
    )];
    synthetic_with(
        &partial,
        Layout {
            languages: short,
            ..Layout::REGIONAL
        },
    );
    let problem = detect(&partial).err().unwrap();
    assert!(
        problem
            .technical
            .contains("Incomplete disc: missing language/loading.tga"),
        "{}",
        problem.technical
    );
    assert!(
        problem.message.contains("loading.tga"),
        "{}",
        problem.message
    );
    // The legal notice is asked only of the language that shows it.
    let notice = temp.path().join("notice");
    let american: Groups = &[(
        "US",
        &[
            "language/usa/tycoon.off",
            "language/usa/tycoon.bin",
            "language/usa/loading.tga",
        ],
    )];
    synthetic_with(
        &notice,
        Layout {
            languages: american,
            ..Layout::REGIONAL
        },
    );
    let problem = detect(&notice).err().unwrap();
    assert!(
        problem.technical.contains("missing language/Warning.tga"),
        "{}",
        problem.technical
    );
    // A language that is whole is offered even beside one that is not.
    let mixed = temp.path().join("mixed");
    let both: Groups = &[
        (
            "Whole",
            &[
                "language/gb/tycoon.off",
                "language/gb/tycoon.bin",
                "language/gb/loading.tga",
            ],
        ),
        ("Cut", &["language/f/tycoon.off", "language/f/tycoon.bin"]),
    ];
    synthetic_with(
        &mixed,
        Layout {
            languages: both,
            ..Layout::REGIONAL
        },
    );
    assert_eq!(plan(&mixed).locales(), ["gb"]);
}

/// Puts a made-up patch on a made-up disc, two folders down beside the game.
#[cfg(feature = "native")]
pub(crate) fn carry_patch(disc: &Path, name: &str) -> PathBuf {
    let folder = disc.join("invented bonus/updates");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    crate::patch::tests::synthetic_patch(&path);
    path
}
#[cfg(feature = "native")]
#[test]
fn the_patches_a_disc_carries_are_copied_out_to_be_read_and_nothing_else_is() {
    let scratch = crate::fixtures::ScratchDirectory::new("DISC_CARRIED_PATCH");
    let folder = scratch.0.join("source");
    synthetic_by_language(&folder);
    assert!(
        plan(&folder)
            .copy_carried_patches(&scratch.0.join("none"))
            .is_empty(),
        "a disc without a patch has none"
    );
    let first = carry_patch(&folder, "invented-patch-1.exe");
    let second = carry_patch(&folder, "Invented-Patch-2.exe");
    carry_patch(&folder, "invented-patch-0.exe");
    // Not patches by name, size or place.
    let updates = folder.join("invented bonus/updates");
    fs::write(updates.join("patch notes.txt"), vec![7; 4096]).unwrap();
    fs::write(updates.join("tiny patch.exe"), b"small").unwrap();
    fs::write(updates.join("installer.exe"), vec![7; 4096]).unwrap();
    let deep = updates.join("too/deep");
    fs::create_dir_all(&deep).unwrap();
    fs::copy(&first, deep.join("zz-patch-9.exe")).unwrap();
    let originals = walk(&folder);
    let iso = scratch.0.join("disc.iso");
    synthetic_iso(&folder, &iso);
    for (index, source) in [&folder, &iso].into_iter().enumerate() {
        let out = scratch.0.join(format!("out-{index}"));
        let copies = plan(source).copy_carried_patches(&out);
        // The two whose names sort last, the later one first, each a whole copy.
        let names: Vec<_> = copies
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Invented-Patch-2.exe", "invented-patch-1.exe"]);
        assert_eq!(fs::read(&copies[0]).unwrap(), fs::read(&second).unwrap());
        assert_eq!(fs::read(&copies[1]).unwrap(), fs::read(&first).unwrap());
        assert!(copies.iter().all(|path| path.starts_with(&out)));
        for copy in &copies {
            crate::patch::Patch::open(copy).unwrap();
        }
    }
    // The game itself is planned exactly as without them.
    assert_eq!(plan(&folder).locales(), ["gb", "f", "hol"]);
    assert_eq!(walk(&folder), originals);
}

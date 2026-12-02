use super::*;

/// Authored file-format headers and tiny payloads, containing no game data or
/// executable instructions. Shared by setup/extraction transaction fixtures.
pub(crate) fn bytes(name: &str) -> Vec<u8> {
    let name = name.replace('\\', "/").to_ascii_lowercase();
    if name.ends_with(".exe") {
        let mut bytes = vec![17; 70000];
        bytes[..160].fill(0);
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
        bytes[64..68].copy_from_slice(b"PE\0\0");
        bytes[68..70].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[84..86].copy_from_slice(&32u16.to_le_bytes());
        bytes[88..90].copy_from_slice(&0x10bu16.to_le_bytes());
        return bytes;
    }
    if name.ends_with("tycoon.off") {
        return vec![14, 0];
    }
    if name.ends_with("tycoon.bin") {
        return b"synthetic text".to_vec();
    }
    if name.ends_with("archive.dir") {
        return invented_archive().0;
    }
    if name.ends_with("archive.bin") {
        return invented_archive().1;
    }
    if name.ends_with("buildfile.dat") {
        let mut bytes = vec![0; 100];
        bytes[..4].copy_from_slice(b"fBmL");
        bytes[4..8].copy_from_slice(&9u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&100u32.to_le_bytes());
        return bytes;
    }
    if name.ends_with(".tab") {
        let mut bytes = vec![0; 48];
        bytes[..4].copy_from_slice(&1u32.to_le_bytes());
        return bytes;
    }
    if name.ends_with(".wav") {
        let mut bytes = vec![0; 46];
        bytes[..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&38u32.to_le_bytes());
        bytes[8..16].copy_from_slice(b"WAVEfmt ");
        bytes[16..20].copy_from_slice(&16u32.to_le_bytes());
        bytes[20..22].copy_from_slice(&1u16.to_le_bytes());
        bytes[22..24].copy_from_slice(&1u16.to_le_bytes());
        bytes[24..28].copy_from_slice(&22050u32.to_le_bytes());
        bytes[28..32].copy_from_slice(&44100u32.to_le_bytes());
        bytes[32..34].copy_from_slice(&2u16.to_le_bytes());
        bytes[34..36].copy_from_slice(&16u16.to_le_bytes());
        bytes[36..40].copy_from_slice(b"data");
        bytes[40..44].copy_from_slice(&2u32.to_le_bytes());
        return bytes;
    }
    if name.ends_with(".tga") {
        let mut bytes = vec![0; 18];
        bytes[2] = 2;
        bytes[12] = 1;
        bytes[14] = 1;
        bytes[16] = 24;
        bytes.extend([37, 83, 149]);
        return bytes;
    }
    b"synthetic".to_vec()
}

#[test]
fn corrupt_present_startup_files_are_rejected_by_runtime_parsers() {
    for name in [
        "mc.exe",
        "language/usa/tycoon.off",
        "language/usa/tycoon.bin",
        "max/archive.DIR",
        "max/archive.bin",
        "max/BuildEditorModels/BuildFile.dat",
        "gamedata/fonts/tahoma12bldnoantip.tab",
        "scripts/DEFAULT/general.lua",
        "scripts/MAPS/intromap.lua",
        "gamedata/sound/high/spot_any_ui_lightclick.wav",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let paths = crate::player_config::discovery::tests::tree(temp.path());
        paths.validate().unwrap();
        let path = temp.path().join(name);
        fs::write(&path, []).unwrap();
        let message = paths.validate().unwrap_err();
        assert!(
            message.contains(name.rsplit('/').next().unwrap()),
            "{message}"
        );
        assert!(message.contains("Re-copy"), "{message}");
        assert!(message.contains("another installed game"), "{message}");
    }
}

#[cfg(feature = "native")]
#[test]
fn corrupt_loading_images_are_rejected_before_setup_is_saved() {
    let temp = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(temp.path());
    fs::write(paths.language.join("loading.tga"), b"invalid").unwrap();
    assert!(paths.validate().unwrap_err().contains("loading.tga"));
}

#[test]
fn spaces_unicode_and_long_paths_preserve_the_exact_file_and_remedy() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp
        .path()
        .join("A player's café 東京")
        .join("long-path-".repeat(20))
        .join("another folder");
    let paths = crate::player_config::discovery::tests::tree(&root);
    paths.validate().unwrap();
    fs::write(&paths.executable, b"broken").unwrap();
    let message = paths.validate().unwrap_err();
    assert!(message.contains(&paths.executable.display().to_string()));
    assert!(message.contains("Re-copy"));
}

#[cfg(feature = "native")]
#[test]
fn saved_corrupt_source_is_preserved_and_returns_to_setup() {
    let temp = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
    let file = temp.path().join("config.json");
    let config = crate::player_config::Config {
        game: Some(paths.clone()),
        ..Default::default()
    };
    config.save(&file).unwrap();
    let previous = fs::read(&file).unwrap();
    fs::write(&paths.executable, []).unwrap();
    let mut messages = Vec::new();
    let recovered = crate::player_config::Config::load_for_setup(&file, |message| {
        messages.push(message.to_owned())
    })
    .unwrap();
    assert!(recovered.game.is_none());
    assert_eq!(fs::read(&file).unwrap(), previous);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("open setup again"));
    let backup = fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("config.invalid-source-")
        })
        .unwrap();
    assert_eq!(fs::read(backup.join("config.json")).unwrap(), previous);
}

#[cfg(feature = "native")]
#[test]
fn cancelling_saved_source_checks_does_not_preserve_or_rewrite_settings() {
    let temp = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
    let file = temp.path().join("config.json");
    crate::player_config::Config {
        game: Some(paths.clone()),
        ..Default::default()
    }
    .save(&file)
    .unwrap();
    let original = fs::read(&file).unwrap();
    fs::write(&paths.executable, []).unwrap();
    let count = fs::read_dir(temp.path()).unwrap().count();
    let cancelled = crate::player_config::Config::load_for_setup_with_recovery(
        &file,
        |_| panic!("cancelled checks must not request repair"),
        |_| Ok(None),
    )
    .unwrap();
    assert!(cancelled.is_none());
    assert_eq!(fs::read(&file).unwrap(), original);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), count);
}

#[cfg(feature = "native")]
#[test]
fn downstream_failure_requests_setup_until_new_settings_are_saved() {
    let temp = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
    let file = temp.path().join("config.json");
    let config = crate::player_config::Config {
        game: Some(paths),
        ..Default::default()
    };
    config.save(&file).unwrap();
    let original = fs::read(&file).unwrap();
    crate::player_config::request_source_repair(&file).unwrap();
    for _ in 0..2 {
        assert!(
            crate::player_config::Config::load_for_setup(&file, |_| {})
                .unwrap()
                .game
                .is_none()
        );
        assert_eq!(fs::read(&file).unwrap(), original);
    }
    config.save(&file).unwrap();
    assert!(
        crate::player_config::Config::load_for_setup(&file, |_| {})
            .unwrap()
            .game
            .is_some()
    );
}

#[test]
fn blocked_settings_destination_reports_storage_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let blocker = temp.path().join("blocked");
    fs::write(&blocker, b"keep").unwrap();
    let error = crate::player_config::Config::default()
        .save(&blocker.join("config.json"))
        .unwrap_err();
    assert!(error.contains("Free some disk space"));
    assert!(error.contains("writable"));
    assert_eq!(fs::read(blocker).unwrap(), b"keep");
}

#[cfg(feature = "native")]
#[test]
fn malformed_saved_acknowledgements_offer_setup_without_losing_settings() {
    let temp = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
    let file = temp.path().join("config.json");
    let mut config = crate::player_config::Config {
        game: Some(paths),
        ..Default::default()
    };
    config
        .extensions
        .insert("acknowledged_inputs".into(), serde_json::json!(false));
    config.save(&file).unwrap();
    let original = fs::read(&file).unwrap();
    let recovered = crate::player_config::Config::load_for_setup(&file, |_| {}).unwrap();
    assert!(recovered.game.is_none());
    assert!(!recovered.extensions.contains_key("acknowledged_inputs"));
    assert_eq!(fs::read(&file).unwrap(), original);
}

fn invented_textures() -> Vec<u8> {
    let mut bytes = 300u32.to_le_bytes().to_vec();
    for _ in 0..300 {
        let mut header = [0u32; 14];
        header[1] = 1;
        header[2] = 1;
        header[3] = 1f32.to_bits();
        header[4] = 1f32.to_bits();
        for word in header {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend([37, 83, 149, 255]);
    }
    bytes
}
fn invented_panel() -> Vec<u8> {
    let parts = 12usize;
    let texture = b"qz8-fixture/elm72.gtd\0";
    let mut bytes = vec![0; 164];
    bytes[..2].copy_from_slice(&3u16.to_le_bytes());
    bytes[2..4].copy_from_slice(&(parts as u16).to_le_bytes());
    bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
    bytes[6..8].copy_from_slice(&(texture.len() as u16).to_le_bytes());
    bytes[8..12].copy_from_slice(&(parts as u32).to_le_bytes());
    for point in [[0f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]] {
        for value in point {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes.extend([0; 3 * 8 + 3 * 12]);
    for part in 0..parts {
        let mut region = [0u8; 35];
        let name = format!("invented_control_{part}");
        region[..name.len()].copy_from_slice(name.as_bytes());
        region[33] = part as u8;
        bytes.extend(region);
    }
    for _ in 0..parts {
        let mut header = [0u8; 20];
        header[6..8].copy_from_slice(&3u16.to_le_bytes());
        header[16..20].copy_from_slice(&2u32.to_le_bytes());
        bytes.extend(header);
    }
    bytes.extend((parts as u32 * 3).to_le_bytes());
    for _ in 0..parts {
        for index in 0..3u16 {
            bytes.extend(index.to_le_bytes());
        }
    }
    bytes.extend(texture);
    bytes
}
fn invented_archive() -> (Vec<u8>, Vec<u8>) {
    let mut directory = vec![0; 32];
    directory[..4].copy_from_slice(&3u32.to_le_bytes());
    let files = [
        (
            "gamedata2/GenericTextures640/textures.gtd",
            invented_textures(),
        ),
        ("gamedata2/font640/textures.gtd", invented_textures()),
        ("qz8-fixture/elm72.gtd", invented_textures()),
        (
            "gamedata2/brand_new_panels/login_select.tm",
            invented_panel(),
        ),
        (
            "gamedata2/brand_new_panels/confirm_panel.tm",
            invented_panel(),
        ),
    ];
    directory[4..8].copy_from_slice(&(files.len() as u32).to_le_bytes());
    let mut archive = Vec::new();
    for (name, bytes) in files {
        let mut record = [0u8; 308];
        record[..name.len()].copy_from_slice(name.as_bytes());
        record[260..264].copy_from_slice(&(archive.len() as u32).to_le_bytes());
        record[264..268].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        directory.extend(record);
        archive.extend(bytes);
    }
    (directory, archive)
}

#[test]
fn corrupt_profile_resources_inside_a_present_archive_fail_before_save() {
    use std::io::{Seek, Write};
    let temp = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(temp.path());
    let directory = read(&paths.scene_root.join("archive.DIR")).unwrap();
    let archive = paths.scene_root.join("archive.bin");
    let index =
        crate::archive::ArchiveIndex::parse(&directory, fs::metadata(&archive).unwrap().len())
            .unwrap();
    for entry in &index.entries {
        fs::write(&archive, bytes("archive.bin")).unwrap();
        let mut file = fs::OpenOptions::new().write(true).open(&archive).unwrap();
        file.seek(SeekFrom::Start(entry.offset)).unwrap();
        file.write_all(&[255; 4]).unwrap();
        let error = paths.validate().unwrap_err();
        assert!(error.contains("archive.bin"), "{error}");
        assert!(error.contains("Re-copy"), "{error}");
    }
}

#[test]
#[ignore = "requires private INSTALLER, ARCHIVE_DIR, EXE, INTRO_MAP and LANGUAGE fixtures"]
fn supplied_startup_resources_pass_the_same_preflight() {
    let paths = GamePaths {
        assets: crate::fixtures::path("INSTALLER"),
        scene_root: crate::fixtures::path("ARCHIVE_DIR")
            .parent()
            .unwrap()
            .into(),
        executable: crate::fixtures::path("EXE"),
        intro_map: crate::fixtures::path("INTRO_MAP"),
        language: crate::fixtures::path("LANGUAGE"),
    };
    paths.validate().unwrap();
}

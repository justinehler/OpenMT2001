use super::*;

pub(crate) use crate::fixtures::setup_media::bytes;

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

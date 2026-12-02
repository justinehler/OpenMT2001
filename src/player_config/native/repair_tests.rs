use super::*;
struct RepairUi {
    choice: Option<PathBuf>,
    picks: usize,
    warnings: Vec<String>,
}
impl Dialogs for RepairUi {
    fn configuration_warning(&mut self, message: &str) {
        self.warnings.push(message.into());
    }
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.picks += 1;
        self.choice.take()
    }
    fn retry(&mut self, _: &str) -> bool {
        true
    }
    fn continue_version(&mut self, _: &str) -> bool {
        true
    }
}
#[test]
fn valid_legacy_defaults_do_not_reopen_setup_after_saving_acknowledgements() {
    let root = tempfile::tempdir().unwrap();
    let defaults = crate::player_config::discovery::tests::tree(&root.path().join("source"));
    let file = root.path().join("settings/config.json");
    let mut ui = RepairUi {
        choice: None,
        picks: 0,
        warnings: vec![],
    };
    for _ in 0..2 {
        assert!(
            resolve_setup_at(false, &file, defaults.clone(), &mut ui)
                .unwrap()
                .is_some()
        );
        assert_eq!(ui.picks, 0);
        assert!(Config::load(&file).unwrap().game.is_none());
    }
}
#[test]
fn selected_parent_does_not_block_settings_outside_the_detected_installation() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(&root.path().join("invented-install"));
    let file = root.path().join("settings/config.json");
    protect_detected_source(
        root.path(),
        &super::super::disc::Detected::Installed(paths.clone()),
    )
    .unwrap();
    let source = SourceSpec::inspect(root.path(), &paths, true).unwrap();
    let mut config = Config {
        game: Some(paths.clone()),
        ..Default::default()
    };
    config
        .extensions
        .insert("setup_source".into(), serde_json::to_value(source).unwrap());
    config.save(&file).unwrap();
    let saved = Config::load(&file).unwrap();
    assert_eq!(
        saved.extensions["setup_source"]["path"],
        paths.assets.canonicalize().unwrap().to_str().unwrap()
    );
    assert!(paths.executable.is_file());
    assert!(!paths.assets.join("Standard").exists());
}
#[test]
fn corrupt_saved_source_opens_picker_even_with_valid_working_directory_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let tree = crate::player_config::discovery::tests::tree;
    let old = tree(&temp.path().join("old"));
    let replacement = tree(&temp.path().join("replacement"));
    let defaults = tree(&temp.path().join("defaults"));
    let file = temp.path().join("settings/config.json");
    Config {
        game: Some(old.clone()),
        ..Default::default()
    }
    .save(&file)
    .unwrap();
    std::fs::write(old.executable, []).unwrap();
    let original = std::fs::read(&file).unwrap();
    let mut ui = RepairUi {
        choice: None,
        picks: 0,
        warnings: vec![],
    };
    assert!(
        resolve_setup_at(false, &file, defaults.clone(), &mut ui)
            .unwrap()
            .is_none()
    );
    assert_eq!(ui.picks, 1);
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert!(ui.warnings[0].contains("open setup again"));
    ui.choice = Some(replacement.assets.clone());
    let chosen = resolve_setup_at(false, &file, defaults, &mut ui)
        .unwrap()
        .unwrap();
    assert_eq!(chosen.executable, replacement.executable);
    assert_eq!(ui.picks, 2);
}

#[test]
fn path_override_can_repair_one_corrupt_saved_file_without_losing_other_paths() {
    let temp = tempfile::tempdir().unwrap();
    let original = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
    let file = temp.path().join("settings/config.json");
    Config {
        game: Some(original.clone()),
        ..Default::default()
    }
    .save(&file)
    .unwrap();
    std::fs::write(&original.executable, b"broken").unwrap();
    let replacement = temp.path().join("repaired.exe");
    std::fs::write(
        &replacement,
        crate::player_config::validation::tests::bytes("mc.exe"),
    )
    .unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let repaired = resolve_flags(
        &[("--executable".into(), replacement.clone())],
        || Ok(file.clone()),
        GamePaths::default(),
        |_| {},
    )
    .unwrap();
    assert_eq!(repaired.executable, replacement);
    assert_eq!(repaired.assets, original.assets);
    assert_eq!(repaired.language, original.language);
    assert_eq!(std::fs::read(file).unwrap(), bytes);
}

#[test]
fn published_patch_sync_failure_keeps_the_prepared_game_files() {
    struct PatchUi {
        folder: Option<PathBuf>,
        patch: Option<PathBuf>,
        errors: Vec<String>,
    }
    impl Dialogs for PatchUi {
        fn pick_folder(&mut self) -> Option<PathBuf> {
            self.folder.take()
        }
        fn pick_patch(&mut self, _: &str) -> PatchChoice {
            self.patch
                .take()
                .map(PatchChoice::File)
                .unwrap_or(PatchChoice::Skip)
        }
        fn retry(&mut self, message: &str) -> bool {
            self.errors.push(message.into());
            false
        }
        fn continue_version(&mut self, _: &str) -> bool {
            true
        }
    }
    let root = tempfile::tempdir().unwrap();
    let paths = crate::player_config::discovery::tests::tree(&root.path().join("source"));
    std::fs::write(paths.assets.join("parameters/example.prm"), b"qz8-elm72").unwrap();
    let patch = root.path().join("patch.exe");
    crate::patch::tests::synthetic_patch(&patch);
    let file = root.path().join("settings/config.json");
    Config::default().save(&file).unwrap();
    let mut ui = PatchUi {
        folder: Some(paths.assets),
        patch: Some(patch),
        errors: vec![],
    };
    crate::durable_write::fail_next_post_publication_sync();
    let error = resolve_setup_with_data(true, &file, GamePaths::default(), &mut ui, || {
        Ok(root.path().join("data"))
    })
    .unwrap_err();
    assert!(error.starts_with(publication::UNCERTAIN), "{error}");
    assert!(
        error.contains("saved new settings") && error.contains("game files are kept"),
        "{error}"
    );
    assert!(
        ui.errors.is_empty(),
        "a published setup must not restart source selection"
    );
    let selected = Config::load(&file).unwrap().game.unwrap();
    assert!(selected.assets.is_dir());
    selected.validate().unwrap();
}

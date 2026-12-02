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

//! Native launcher UI. Called on the main thread, before winit/media startup.
use super::{Config, GamePaths, config_path, discover, version_notice};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::path::{Path, PathBuf};

fn retry(message: &str) -> bool {
    MessageDialog::new()
        .set_title("OpenMT2001 setup")
        .set_level(MessageLevel::Error)
        .set_description(format!(
            "{message}\n\nChoose OK to select a game folder again, or Cancel to quit."
        ))
        .set_buttons(MessageButtons::OkCancel)
        .show()
        == MessageDialogResult::Ok
}
pub fn show_error(message: &str) {
    MessageDialog::new()
        .set_title("OpenMT2001")
        .set_level(MessageLevel::Error)
        .set_description(message)
        .set_buttons(MessageButtons::Ok)
        .show();
}
/// Modal errors belong only to a double-click launch or a setup flow that
/// actually opened a picker. Console/automation launches keep stderr + exit code.
#[derive(Debug)]
pub struct Launch {
    interactive: bool,
    picker_opened: bool,
}
impl Launch {
    pub fn new(has_arguments: bool, stderr_is_terminal: bool) -> Self {
        Self {
            interactive: !has_arguments && !stderr_is_terminal,
            picker_opened: false,
        }
    }
    pub fn show_fatal_dialog(&self) -> bool {
        self.interactive || self.picker_opened
    }
    fn opened_picker(&mut self) {
        self.picker_opened = true;
    }
}

trait Dialogs {
    fn pick_folder(&mut self) -> Option<PathBuf>;
    fn retry(&mut self, message: &str) -> bool;
    fn continue_version(&mut self, message: &str) -> bool;
}
struct NativeDialogs<'a> {
    launch: &'a mut Launch,
}
impl Dialogs for NativeDialogs<'_> {
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.launch.opened_picker();
        FileDialog::new()
            .set_title("Select your installed Monopoly Tycoon game folder")
            .pick_folder()
    }
    fn retry(&mut self, message: &str) -> bool {
        retry(message)
    }
    fn continue_version(&mut self, message: &str) -> bool {
        MessageDialog::new()
            .set_title("OpenMT2001 game version")
            .set_level(MessageLevel::Warning)
            .set_description(message)
            .set_buttons(MessageButtons::OkCancel)
            .show()
            == MessageDialogResult::Ok
    }
}
fn finish(
    mut paths: GamePaths,
    config: &mut Config,
    file: &Path,
    save_game: bool,
    dialogs: &mut impl Dialogs,
) -> Result<Option<GamePaths>, String> {
    paths.validate()?;
    let mut changed = save_game;
    if let Some(notice) = version_notice(&paths)? {
        let acknowledged = config
            .extensions
            .get("acknowledged_inputs")
            .and_then(|v| v.as_array())
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|v| v.as_str() == Some(&notice.fingerprint))
            });
        if !acknowledged {
            if !dialogs.continue_version(&notice.message) {
                return Ok(None);
            }
            let items = config
                .extensions
                .entry("acknowledged_inputs".to_owned())
                .or_insert_with(|| serde_json::json!([]));
            if !items.is_array() {
                return Err(
                    "Invalid acknowledged_inputs in configuration (expected an array)".into(),
                );
            }
            if let Some(items) = items.as_array_mut() {
                items.push(notice.fingerprint.into());
            }
            changed = true;
        }
    }
    super::asset_view::prepare(
        &mut paths,
        file.parent().ok_or("Configuration parent missing")?,
    )?;
    let paths = paths.absolute()?;
    if save_game {
        config.game = Some(paths.clone());
    }
    if changed {
        config.save(file)?;
    }
    Ok(Some(paths))
}

const PATH_FLAGS: [&str; 5] = [
    "--assets",
    "--scene-root",
    "--executable",
    "--intro-map",
    "--language",
];

/// Path-flag launches never enter native UI and never write configuration or
/// asset aliases. Supplying all five paths also bypasses config *location* and
/// loading entirely, including malformed or future configuration files.
/// `None` means interactive setup was cancelled; exit successfully.
pub fn resolve(
    overrides: &[(String, PathBuf)],
    setup: bool,
    launch: &mut Launch,
) -> Result<Option<GamePaths>, String> {
    if !overrides.is_empty() || (!launch.interactive && !setup) {
        return resolve_flags(overrides, config_path, GamePaths::default(), |notice| {
            eprintln!("{notice}")
        })
        .map(Some);
    }
    resolve_setup_at(
        setup,
        &config_path()?,
        GamePaths::default(),
        &mut NativeDialogs { launch },
    )
}

fn resolve_flags(
    overrides: &[(String, PathBuf)],
    locate_config: impl FnOnce() -> Result<PathBuf, String>,
    defaults: GamePaths,
    mut notice: impl FnMut(&str),
) -> Result<GamePaths, String> {
    let all_paths = PATH_FLAGS
        .iter()
        .all(|flag| overrides.iter().any(|(given, _)| given == flag));
    let mut paths = if all_paths {
        defaults
    } else {
        Config::load(&locate_config()?)?.game.unwrap_or(defaults)
    };
    for (flag, value) in overrides {
        paths.set_path(flag, value.clone());
    }
    let paths = paths.absolute()?;
    // Preserve the pre-setup CLI contract: only five path/file kinds are checked.
    // Version inspection is advisory and cannot reject an otherwise valid run.
    super::super::player_startup::validate_paths(
        &paths.assets,
        &paths.scene_root,
        &paths.executable,
        &paths.intro_map,
        &paths.language,
    )
    .map_err(|error| error.to_string())?;
    match version_notice(&paths) {
        Ok(Some(version)) => notice(
            version
                .message
                .trim_end_matches("\n\nContinue with this copy?"),
        ),
        Ok(None) => {}
        Err(error) => notice(&format!("Could not inspect game version: {error}")),
    }
    Ok(paths)
}

fn resolve_setup_at(
    setup: bool,
    path: &Path,
    defaults: GamePaths,
    dialogs: &mut impl Dialogs,
) -> Result<Option<GamePaths>, String> {
    let mut config = Config::load(path)?;
    if !setup {
        let paths = config.game.clone().unwrap_or(defaults);
        match paths.validate() {
            Ok(()) => return finish(paths, &mut config, path, false, dialogs),
            Err(error) if config.game.is_some() && !dialogs.retry(&error) => return Ok(None),
            Err(_) => {}
        }
    }
    loop {
        let Some(folder) = dialogs.pick_folder() else {
            return Ok(None);
        };
        let paths = match discover(&folder, None) {
            Ok(paths) => paths,
            Err(error) => {
                if dialogs.retry(&error) {
                    continue;
                }
                return Ok(None);
            }
        };
        match finish(paths, &mut config, path, true, dialogs) {
            Ok(paths) => return Ok(paths),
            Err(error) => {
                if !dialogs.retry(&error) {
                    return Ok(None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    struct Ui {
        folders: VecDeque<PathBuf>,
        errors: Vec<String>,
        warnings: usize,
        picks: usize,
        accept: bool,
    }
    impl Ui {
        fn new(folders: Vec<PathBuf>) -> Self {
            Self {
                folders: folders.into(),
                errors: vec![],
                warnings: 0,
                picks: 0,
                accept: true,
            }
        }
    }
    impl Dialogs for Ui {
        fn pick_folder(&mut self) -> Option<PathBuf> {
            self.picks += 1;
            self.folders.pop_front()
        }
        fn retry(&mut self, message: &str) -> bool {
            self.errors.push(message.into());
            !self.folders.is_empty()
        }
        fn continue_version(&mut self, _: &str) -> bool {
            self.warnings += 1;
            self.accept
        }
    }
    fn install(root: &Path) -> GamePaths {
        super::super::discovery::tests::tree(root)
    }
    fn missing(root: &Path) -> GamePaths {
        GamePaths {
            assets: root.join("missing"),
            ..GamePaths::default()
        }
    }
    #[test]
    fn first_run_retries_bad_choice_and_saves_then_next_launch_uses_config() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        install(&root.join("game"));
        std::fs::create_dir(root.join("bad")).unwrap();
        let mut ui = Ui::new(vec![root.join("bad"), root.join("game")]);
        let config = root.join("config/config.json");
        let paths = resolve_setup_at(false, &config, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        assert_eq!(ui.picks, 2);
        assert_eq!(ui.errors.len(), 1);
        assert_eq!(ui.warnings, 1);
        assert_eq!(Config::load(&config).unwrap().game, Some(paths.clone()));
        let again = resolve_setup_at(false, &config, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        assert_eq!(again, paths);
        assert_eq!(ui.picks, 2);
        assert_eq!(ui.warnings, 1);
    }
    #[test]
    fn saved_paths_that_disappear_return_to_picker_and_setup_always_picks() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let paths = install(&root.join("first"));
        let config = root.join("config/config.json");
        Config {
            game: Some(paths),
            ..Config::default()
        }
        .save(&config)
        .unwrap();
        std::fs::remove_dir_all(root.join("first")).unwrap();
        install(&root.join("second"));
        let mut ui = Ui::new(vec![root.join("second")]);
        let paths = resolve_setup_at(false, &config, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        assert_eq!(
            paths.executable,
            std::fs::canonicalize(root.join("second/mc.exe")).unwrap()
        );
        assert_eq!(ui.errors.len(), 1);
        let mut ui = Ui::new(vec![root.join("second")]);
        assert!(
            resolve_setup_at(true, &config, missing(root), &mut ui)
                .unwrap()
                .is_some()
        );
        assert_eq!(ui.picks, 1);
    }
    #[test]
    fn cancelling_picker_or_version_notice_does_not_save_setup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let config = root.join("config/config.json");
        let mut ui = Ui::new(vec![]);
        assert!(
            resolve_setup_at(false, &config, missing(root), &mut ui)
                .unwrap()
                .is_none()
        );
        install(&root.join("game"));
        let mut ui = Ui::new(vec![root.join("game")]);
        ui.accept = false;
        assert!(
            resolve_setup_at(true, &config, missing(root), &mut ui)
                .unwrap()
                .is_none()
        );
        assert!(!config.exists());
    }
    #[test]
    fn valid_legacy_defaults_skip_picker() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let config = root.join("config/config.json");
        let defaults = install(&root.join("game"));
        let mut ui = Ui::new(vec![]);
        assert!(
            resolve_setup_at(false, &config, defaults, &mut ui)
                .unwrap()
                .is_some()
        );
        assert_eq!(ui.picks, 0);
        assert!(Config::load(&config).unwrap().game.is_none());
    }

    #[test]
    fn fatal_dialog_decision_excludes_console_and_argument_launches() {
        assert!(Launch::new(false, false).show_fatal_dialog());
        for (has_arguments, terminal) in [(false, true), (true, false), (true, true)] {
            let mut launch = Launch::new(has_arguments, terminal);
            assert!(!launch.show_fatal_dialog());
            launch.opened_picker();
            assert!(launch.show_fatal_dialog());
        }
    }
    fn all_flags(paths: &GamePaths) -> Vec<(String, PathBuf)> {
        [
            ("--assets", &paths.assets),
            ("--scene-root", &paths.scene_root),
            ("--executable", &paths.executable),
            ("--intro-map", &paths.intro_map),
            ("--language", &paths.language),
        ]
        .into_iter()
        .map(|(flag, path)| (flag.into(), path.clone()))
        .collect()
    }
    #[test]
    fn all_five_flags_skip_even_config_location_and_keep_legacy_validation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let paths = GamePaths {
            assets: root.join("assets"),
            scene_root: root.join("max"),
            executable: root.join("mc.exe"),
            intro_map: root.join("intromap.lua"),
            language: root.join("language"),
        };
        for directory in [&paths.assets, &paths.scene_root, &paths.language] {
            std::fs::create_dir(directory).unwrap();
        }
        for file in [&paths.executable, &paths.intro_map] {
            std::fs::write(file, b"synthetic").unwrap();
        }
        // Deliberately lacks archives, language banks, Standard and script trees:
        // these were not part of the old five-path startup validation.
        let mut notices = Vec::new();
        for text in ["not json", r#"{"version":99}"#] {
            let config = root.join("config.json");
            std::fs::write(&config, text).unwrap();
            let actual = resolve_flags(
                &all_flags(&paths),
                || panic!("complete flags must not locate/read config"),
                missing(root),
                |s| notices.push(s.to_owned()),
            )
            .unwrap();
            assert_eq!(actual, paths.absolute().unwrap());
            assert_eq!(std::fs::read_to_string(config).unwrap(), text);
        }
        assert!(!notices.is_empty());
        assert!(
            notices
                .iter()
                .all(|s| !s.contains("Continue with this copy?"))
        );
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 6);
    }
    #[test]
    fn partial_flags_read_saved_paths_but_never_write_or_create_asset_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let defaults = install(&root.join("game"));
        let config = root.join("settings/config.json");
        Config {
            game: Some(defaults.clone()),
            ..Config::default()
        }
        .save(&config)
        .unwrap();
        let original = std::fs::read(&config).unwrap();
        let other = root.join("other.exe");
        std::fs::write(&other, b"other synthetic executable").unwrap();
        let mut notices = Vec::new();
        let paths = resolve_flags(
            &[("--executable".into(), other.clone())],
            || Ok(config.clone()),
            missing(root),
            |s| notices.push(s.to_owned()),
        )
        .unwrap();
        assert_eq!(paths.executable, other);
        assert_eq!(paths.assets, defaults.assets);
        assert_eq!(std::fs::read(&config).unwrap(), original);
        assert_eq!(
            std::fs::read_dir(config.parent().unwrap()).unwrap().count(),
            1
        );
        assert!(!notices.is_empty());
    }
    #[test]
    fn invalid_flag_paths_return_the_existing_error_without_setup() {
        let temp = tempfile::tempdir().unwrap();
        let paths = missing(temp.path());
        let error = resolve_flags(
            &all_flags(&paths),
            || panic!("no config lookup"),
            GamePaths::default(),
            |_| panic!("version notices follow path validation"),
        )
        .unwrap_err();
        assert!(error.contains("--assets"));
    }

    #[test]
    #[ignore = "requires player-supplied extracted installer, scene and patch fixtures; opens no UI"]
    fn supplied_extracted_fixture_paths_bypass_config_and_emit_no_notices() {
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
        let resolved = resolve_flags(
            &all_flags(&paths),
            || panic!("fixture flag run must not access config"),
            GamePaths::default(),
            |notice| panic!("unexpected fixture notice: {notice}"),
        )
        .unwrap();
        assert_eq!(resolved, paths.absolute().unwrap());
    }
}

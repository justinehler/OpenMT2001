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
trait Dialogs {
    fn pick_folder(&mut self) -> Option<PathBuf>;
    fn retry(&mut self, message: &str) -> bool;
    fn continue_version(&mut self, message: &str) -> bool;
}
struct NativeDialogs;
impl Dialogs for NativeDialogs {
    fn pick_folder(&mut self) -> Option<PathBuf> {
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

/// CLI overrides are session-only; setup saves only folder-derived paths.
/// `None` means the user cancelled; callers should exit successfully.
pub fn resolve(overrides: &[(String, PathBuf)], setup: bool) -> Result<Option<GamePaths>, String> {
    resolve_at(
        overrides,
        setup,
        &config_path()?,
        GamePaths::default(),
        &mut NativeDialogs,
    )
}
fn resolve_at(
    overrides: &[(String, PathBuf)],
    setup: bool,
    path: &Path,
    defaults: GamePaths,
    dialogs: &mut impl Dialogs,
) -> Result<Option<GamePaths>, String> {
    let mut config = Config::load(path)?;
    if !setup {
        let mut paths = config.game.clone().unwrap_or(defaults);
        for (flag, value) in overrides {
            paths.set_path(flag, value.clone());
        }
        if !overrides.is_empty() {
            return finish(paths, &mut config, path, false, dialogs);
        }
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
            Ok(Some(mut paths)) => {
                if overrides.is_empty() {
                    return Ok(Some(paths));
                }
                for (flag, value) in overrides {
                    paths.set_path(flag, value.clone());
                }
                return finish(paths, &mut config, path, false, dialogs);
            }
            Ok(None) => return Ok(None),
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
        let paths = resolve_at(&[], false, &config, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        assert_eq!(ui.picks, 2);
        assert_eq!(ui.errors.len(), 1);
        assert_eq!(ui.warnings, 1);
        assert_eq!(Config::load(&config).unwrap().game, Some(paths.clone()));
        let again = resolve_at(&[], false, &config, missing(root), &mut ui)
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
        let paths = resolve_at(&[], false, &config, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        assert_eq!(
            paths.executable,
            std::fs::canonicalize(root.join("second/mc.exe")).unwrap()
        );
        assert_eq!(ui.errors.len(), 1);
        let mut ui = Ui::new(vec![root.join("second")]);
        assert!(
            resolve_at(&[], true, &config, missing(root), &mut ui)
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
            resolve_at(&[], false, &config, missing(root), &mut ui)
                .unwrap()
                .is_none()
        );
        install(&root.join("game"));
        let mut ui = Ui::new(vec![root.join("game")]);
        ui.accept = false;
        assert!(
            resolve_at(&[], true, &config, missing(root), &mut ui)
                .unwrap()
                .is_none()
        );
        assert!(!config.exists());
    }
    #[test]
    fn valid_legacy_defaults_skip_picker_and_cli_override_is_not_saved() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let config = root.join("config/config.json");
        let defaults = install(&root.join("game"));
        let mut ui = Ui::new(vec![]);
        assert!(
            resolve_at(&[], false, &config, defaults.clone(), &mut ui)
                .unwrap()
                .is_some()
        );
        assert_eq!(ui.picks, 0);
        assert!(Config::load(&config).unwrap().game.is_none());
        let other = root.join("other.exe");
        std::fs::write(&other, b"another synthetic executable").unwrap();
        let paths = resolve_at(
            &[("--executable".into(), other.clone())],
            false,
            &config,
            defaults.clone(),
            &mut ui,
        )
        .unwrap()
        .unwrap();
        assert_eq!(paths.executable, other);
        assert_eq!(paths.language, defaults.language);
        assert!(Config::load(&config).unwrap().game.is_none());
        assert_eq!(ui.picks, 0);
    }
}

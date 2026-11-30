//! Native launcher UI. Called on the main thread, before winit/media startup.
use super::{Config, GamePaths, config_path, version_notice};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use std::path::{Path, PathBuf};

fn retry(message: &str) -> bool {
    MessageDialog::new()
        .set_title("OpenMT2001 setup")
        .set_level(MessageLevel::Error)
        .set_description(format!(
            "{message}\n\nChoose OK to select a game source again, or Cancel to quit."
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
    automation: bool,
}
#[derive(Clone, Copy, Debug)]
enum Console {
    #[cfg(any(windows, test))]
    Windows { attached_processes: u32 },
    #[cfg(any(not(windows), test))]
    Other { stderr_is_terminal: bool },
}
impl Launch {
    /// Inspect the original launch context before any macOS log redirection.
    /// Tests and CI never infer an interactive launch from a private console.
    pub fn from_process() -> Self {
        Self::new(
            std::env::args_os().nth(1).is_some(),
            cfg!(test) || std::env::var_os("CI").is_some(),
            console(),
        )
    }
    fn new(has_arguments: bool, automation: bool, console: Console) -> Self {
        let launched_from_desktop = match console {
            #[cfg(any(windows, test))]
            Console::Windows { attached_processes } => attached_processes <= 1,
            #[cfg(any(not(windows), test))]
            Console::Other { stderr_is_terminal } => !stderr_is_terminal,
        };
        Self {
            interactive: !has_arguments && !automation && launched_from_desktop,
            picker_opened: false,
            automation,
        }
    }
    fn use_setup(&self, requested: bool, has_path_flags: bool) -> bool {
        !self.automation && !has_path_flags && (requested || self.interactive)
    }
    pub fn show_fatal_dialog(&self) -> bool {
        self.interactive || self.picker_opened
    }
    fn opened_picker(&mut self) {
        self.picker_opened = true;
    }
}
#[cfg(windows)]
fn console() -> Console {
    let mut process = 0;
    // The API returns the total required count when this one-entry buffer is
    // too small. A failed query (including no attached console) returns zero.
    // SAFETY: process is a writable u32 and the supplied buffer length is one.
    let attached_processes =
        unsafe { windows_sys::Win32::System::Console::GetConsoleProcessList(&mut process, 1) };
    Console::Windows { attached_processes }
}
#[cfg(not(windows))]
fn console() -> Console {
    use std::io::IsTerminal;
    Console::Other {
        stderr_is_terminal: std::io::stderr().is_terminal(),
    }
}

enum PatchChoice {
    Skip,
    File(PathBuf),
    Cancel,
}
trait Dialogs {
    fn pick_folder(&mut self) -> Option<PathBuf>;
    fn retry(&mut self, message: &str) -> bool;
    fn pick_patch(&mut self) -> PatchChoice {
        PatchChoice::Skip
    }
    fn extract_patch(
        &mut self,
        plan: &super::patch_overlay::OverlayPlan,
        data: &Path,
    ) -> Result<super::patch_overlay::StagedOverlay, String> {
        plan.extract(data, super::disc::available_space, |_| true)
    }
    fn continue_version(&mut self, message: &str) -> bool;
    fn final_report(&mut self, message: &str, _warning: bool) -> bool {
        self.continue_version(message)
    }
    fn confirm_disc(&mut self, message: &str) -> bool {
        self.continue_version(message)
    }
    fn extract_disc(
        &mut self,
        plan: &super::disc::DiscPlan,
        data: &Path,
    ) -> Result<super::disc::StagedGame, String> {
        plan.extract(data, super::disc::available_space, |_| true)
    }
    fn disc_complete(&mut self, _message: &str) {}
}
struct NativeDialogs<'a> {
    launch: &'a mut Launch,
}
impl Dialogs for NativeDialogs<'_> {
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.launch.opened_picker();
        // Native pickers cannot portably select files and folders together.
        // Choose the source kind, then select exactly one source.
        match MessageDialog::new()
            .set_title("OpenMT2001 setup")
            .set_description("Choose your own installed game folder, a mounted/physical disc or copied disc folder, or an ISO disc image. No installer will be run.")
            .set_buttons(MessageButtons::YesNoCancelCustom("Folder or disc".into(), "ISO file".into(), "Cancel".into()))
            .show()
        {
            MessageDialogResult::Custom(choice) if choice == "Folder or disc" => FileDialog::new().set_title("Select your game folder or disc root").pick_folder(),
            MessageDialogResult::Custom(choice) if choice == "ISO file" => FileDialog::new().set_title("Select your game disc ISO").add_filter("ISO disc image", &["iso"]).pick_file(),
            _ => None,
        }
    }
    fn pick_patch(&mut self) -> PatchChoice {
        match MessageDialog::new()
            .set_title("OpenMT2001 optional patch")
            .set_description("If your copy is older than 1.4 or has missing files, you can supply your own patch file. Setup reads its payload without running it and builds a separate copy under your user data directory. Your source and patch stay unchanged. You can also skip this step.")
            .set_buttons(MessageButtons::YesNoCancelCustom("Choose patch".into(), "Skip patch".into(), "Cancel setup".into()))
            .show()
        {
            MessageDialogResult::Custom(choice) if choice == "Choose patch" => FileDialog::new()
                .set_title("Select your own patch file (read only, never run)")
                .add_filter("Patch archive", &["exe"]).pick_file()
                .map(PatchChoice::File).unwrap_or(PatchChoice::Cancel),
            MessageDialogResult::Custom(choice) if choice == "Skip patch" => PatchChoice::Skip,
            _ => PatchChoice::Cancel,
        }
    }
    fn extract_patch(
        &mut self,
        plan: &super::patch_overlay::OverlayPlan,
        data: &Path,
    ) -> Result<super::patch_overlay::StagedOverlay, String> {
        let mut window = super::disc::progress::ProgressWindow::open()?;
        plan.extract(data, super::disc::available_space, |p| window.update(p))
    }
    fn confirm_disc(&mut self, message: &str) -> bool {
        MessageDialog::new()
            .set_title("OpenMT2001 setup")
            .set_level(MessageLevel::Info)
            .set_description(message)
            .set_buttons(MessageButtons::OkCancel)
            .show()
            == MessageDialogResult::Ok
    }
    fn extract_disc(
        &mut self,
        plan: &super::disc::DiscPlan,
        data: &Path,
    ) -> Result<super::disc::StagedGame, String> {
        let mut window = super::disc::progress::ProgressWindow::open()?;
        plan.extract(data, super::disc::available_space, |progress| {
            window.update(progress)
        })
    }
    fn disc_complete(&mut self, message: &str) {
        MessageDialog::new()
            .set_title("OpenMT2001 setup")
            .set_description(message)
            .set_buttons(MessageButtons::Ok)
            .show();
    }
    fn retry(&mut self, message: &str) -> bool {
        retry(message)
    }
    fn continue_version(&mut self, message: &str) -> bool {
        self.final_report(message, true)
    }
    fn final_report(&mut self, message: &str, warning: bool) -> bool {
        MessageDialog::new()
            .set_title("OpenMT2001 setup report")
            .set_level(if warning {
                MessageLevel::Warning
            } else {
                MessageLevel::Info
            })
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
    summary: Option<&str>,
    dialogs: &mut impl Dialogs,
) -> Result<Option<GamePaths>, String> {
    paths.validate()?;
    if let Some(message) = super::disc::version_blocker(&paths)? {
        if save_game {
            config.game = Some(paths);
            config.save(file)?;
        }
        let message = summary.map_or(message.clone(), |summary| format!("{summary}\n\n{message}"));
        dialogs.disc_complete(&message);
        return Ok(None);
    }
    let mut changed = save_game;
    let mut reported = false;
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
        if !acknowledged || summary.is_some() {
            let message = summary.map_or(notice.message.clone(), |summary| {
                format!("{summary}\n\n{}", notice.message)
            });
            if !dialogs.final_report(&message, true) {
                return Ok(None);
            }
            reported = true;
            if !acknowledged {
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
    }
    if !reported
        && let Some(summary) = summary
        && !dialogs.final_report(&format!("{summary}\n\nContinue with these files?"), false)
    {
        return Ok(None);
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

/// Stage all changes before saving config. Dropping a cancelled/failed stage
/// removes its private files and leaves the previous configuration untouched.
fn optional_patch(
    paths: GamePaths,
    config: &mut Config,
    file: &Path,
    dialogs: &mut impl Dialogs,
    data_directory: &impl Fn() -> Result<PathBuf, String>,
) -> Result<Option<GamePaths>, String> {
    match dialogs.pick_patch() {
        PatchChoice::Cancel => Ok(None),
        PatchChoice::Skip => finish(paths, config, file, true, None, dialogs),
        PatchChoice::File(patch) => {
            let plan = super::patch_overlay::OverlayPlan::open(&paths, &patch)?;
            let data = data_directory()?;
            let staged = dialogs.extract_patch(&plan, &data)?;
            let mut updated = config.clone();
            staged.record(&mut updated);
            let result = finish(
                staged.paths.clone(),
                &mut updated,
                file,
                true,
                Some(&staged.report()),
                dialogs,
            )?;
            // A blocked executable is also saved so setup can be resumed. Keep
            // the view whenever finish successfully published its paths.
            if updated
                .game
                .as_ref()
                .is_some_and(|p| p.assets == staged.paths.assets)
            {
                staged.retain();
                *config = updated;
            }
            Ok(result)
        }
    }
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
    if !launch.use_setup(setup, !overrides.is_empty()) {
        return resolve_console(overrides, config_path, GamePaths::default(), |notice| {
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

fn resolve_console(
    overrides: &[(String, PathBuf)],
    locate_config: impl FnOnce() -> Result<PathBuf, String>,
    defaults: GamePaths,
    notice: impl FnMut(&str),
) -> Result<GamePaths, String> {
    resolve_flags(overrides, locate_config, defaults, notice).map_err(|error| {
        if overrides.is_empty() {
            format!("{error}\nRun with --setup to choose your installed game folder.")
        } else {
            error
        }
    })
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
    resolve_setup_with_data(setup, path, defaults, dialogs, super::disc::data_directory)
}
fn resolve_setup_with_data(
    setup: bool,
    path: &Path,
    defaults: GamePaths,
    dialogs: &mut impl Dialogs,
    data_directory: impl Fn() -> Result<PathBuf, String>,
) -> Result<Option<GamePaths>, String> {
    let mut config = Config::load(path)?;
    if !setup {
        let paths = config.game.clone().unwrap_or(defaults);
        match paths.validate() {
            Ok(()) => {
                return finish(paths, &mut config, path, false, None, dialogs);
            }
            Err(error) if config.game.is_some() && !dialogs.retry(&error) => return Ok(None),
            Err(_) => {}
        }
    }
    loop {
        let Some(folder) = dialogs.pick_folder() else {
            return Ok(None);
        };
        let detected = match super::disc::detect(&folder) {
            Ok(detected) => detected,
            Err(error) => {
                if dialogs.retry(&error) {
                    continue;
                }
                return Ok(None);
            }
        };
        let result = match detected {
            super::disc::Detected::Installed(paths) => {
                let mut updated = config.clone();
                updated.extensions.remove("patch_overlay");
                updated.extensions.remove("disc_import");
                optional_patch(paths, &mut updated, path, dialogs, &data_directory)
            }
            super::disc::Detected::Disc(plan) => {
                let mut import = || -> Result<Option<GamePaths>, String> {
                    let data = data_directory()?;
                    if !dialogs.confirm_disc(&format!(
                        "{}\n\nContinue? Escape or closing the progress window cancels extraction.",
                        plan.description(&data)
                    )) {
                        return Ok(None);
                    }
                    let staged = dialogs.extract_disc(&plan, &data)?;
                    let mut updated = config.clone();
                    updated.extensions.insert(
                        "disc_import".into(),
                        serde_json::json!({"assets": staged.paths.assets}),
                    );
                    updated.extensions.remove("patch_overlay");
                    let result = optional_patch(
                        staged.paths.clone(),
                        &mut updated,
                        path,
                        dialogs,
                        &data_directory,
                    )?;
                    if updated
                        .game
                        .as_ref()
                        .is_some_and(|p| p.assets == staged.paths.assets)
                    {
                        staged.retain();
                    }
                    config = updated;
                    Ok(result)
                };
                import()
            }
        };
        match result {
            Ok(paths) => return Ok(paths),
            Err(error) if error.ends_with("Extraction cancelled; configuration unchanged") => {
                return Ok(None);
            }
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
        patch: Option<PathBuf>,
        patch_picks: usize,
        reports: Vec<String>,
        cancel_patch: bool,
    }
    impl Ui {
        fn new(folders: Vec<PathBuf>) -> Self {
            Self {
                folders: folders.into(),
                errors: vec![],
                warnings: 0,
                picks: 0,
                accept: true,
                patch: None,
                patch_picks: 0,
                reports: Vec::new(),
                cancel_patch: false,
            }
        }
    }
    impl Dialogs for Ui {
        fn pick_patch(&mut self) -> PatchChoice {
            self.patch_picks += 1;
            if self.cancel_patch {
                PatchChoice::Cancel
            } else {
                self.patch
                    .take()
                    .map(PatchChoice::File)
                    .unwrap_or(PatchChoice::Skip)
            }
        }
        fn pick_folder(&mut self) -> Option<PathBuf> {
            self.picks += 1;
            self.folders.pop_front()
        }
        fn retry(&mut self, message: &str) -> bool {
            self.errors.push(message.into());
            !self.folders.is_empty()
        }
        fn final_report(&mut self, message: &str, _: bool) -> bool {
            self.reports.push(message.into());
            self.continue_version(message)
        }
        fn continue_version(&mut self, _: &str) -> bool {
            self.warnings += 1;
            self.accept
        }
    }
    #[test]
    fn patch_setup_repairs_missing_files_and_rerun_replaces_saved_paths() {
        let scratch = crate::fixtures::ScratchDirectory::new("PATCH_SETUP_UI");
        let root = &scratch.0;
        let source = install(&root.join("source"));
        for path in ["parameters/example.prm", "scripts/DEFAULT/example.lua"] {
            std::fs::write(source.assets.join(path), b"synthetic").unwrap();
        }
        std::fs::remove_file(source.language.join("tycoon.bin")).unwrap();
        let patch = root.join("patch.exe");
        crate::patch::tests::synthetic_patch(&patch);
        let file = root.join("config/config.json");
        let mut ui = Ui::new(vec![source.assets.clone()]);
        ui.patch = Some(patch.clone());
        let paths =
            resolve_setup_with_data(
                true,
                &file,
                missing(root),
                &mut ui,
                || Ok(root.join("data")),
            )
            .unwrap()
            .unwrap();
        paths.validate().unwrap();
        assert_eq!(
            ui.reports.len(),
            1,
            "patch result and version notice share one report"
        );
        assert_eq!(ui.warnings, 1, "no separate patch confirmation");
        assert!(ui.reports[0].contains("Verified overlay"));
        assert!(ui.reports[0].contains("Unrecognized executable build"));
        let config = Config::load(&file).unwrap();
        assert_eq!(config.game, Some(paths.clone()));
        assert_eq!(
            config.extensions["patch_overlay"]["patch"],
            serde_json::json!(patch.canonicalize().unwrap())
        );
        assert_eq!(
            config.extensions["patch_overlay"]["source"],
            serde_json::json!(source)
        );
        let saved = std::fs::read(&file).unwrap();
        assert_eq!(
            resolve_setup_with_data(false, &file, missing(root), &mut ui, || panic!(
                "no repeated extraction"
            ))
            .unwrap(),
            Some(paths.clone())
        );
        assert_eq!(ui.patch_picks, 1);
        assert_eq!(std::fs::read(&file).unwrap(), saved);
        ui.folders.push_back(source.assets.clone());
        ui.cancel_patch = true;
        assert!(
            resolve_setup_with_data(true, &file, missing(root), &mut ui, || panic!(
                "no extraction on cancel"
            ))
            .unwrap()
            .is_none()
        );
        assert_eq!(std::fs::read(&file).unwrap(), saved);
        let replacement = install(&root.join("replacement"));
        ui.cancel_patch = false;
        ui.folders.push_back(replacement.assets);
        assert!(
            resolve_setup_with_data(true, &file, missing(root), &mut ui, || panic!(
                "skip needs no data directory"
            ))
            .unwrap()
            .is_some()
        );
        assert!(
            !Config::load(&file)
                .unwrap()
                .extensions
                .contains_key("patch_overlay")
        );
        assert!(
            paths.executable.exists(),
            "previously completed overlay is preserved"
        );
    }
    #[test]
    fn repeated_patch_setup_reports_degraded_inputs_once_without_duplicate_acknowledgments() {
        let scratch = crate::fixtures::ScratchDirectory::new("PATCH_SETUP_REPORT");
        let root = &scratch.0;
        let source = install(&root.join("source"));
        for path in ["parameters/example.prm", "scripts/DEFAULT/example.lua"] {
            std::fs::write(source.assets.join(path), b"synthetic").unwrap();
        }
        let patch = root.join("patch.exe");
        crate::patch::tests::synthetic_patch(&patch);
        let file = root.join("config/config.json");
        let mut ui = Ui::new(vec![source.assets.clone(), source.assets]);
        for count in 1..=2 {
            ui.patch = Some(patch.clone());
            assert!(
                resolve_setup_with_data(true, &file, missing(root), &mut ui, || Ok(
                    root.join("data")
                ))
                .unwrap()
                .is_some()
            );
            assert_eq!(ui.reports.len(), count);
            assert!(ui.reports[count - 1].contains("Verified overlay"));
            assert!(ui.reports[count - 1].contains("older versions are not yet fully supported"));
            assert_eq!(
                Config::load(&file).unwrap().extensions["acknowledged_inputs"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
    }
    #[test]
    fn patch_setup_failure_keeps_existing_config_and_cleans_staging() {
        let scratch = crate::fixtures::ScratchDirectory::new("PATCH_SETUP_UI");
        let root = &scratch.0;
        let source = install(&root.join("source"));
        // The patch cannot supply this required base file.
        std::fs::remove_file(source.scene_root.join("archive.bin")).unwrap();
        let patch = root.join("patch.exe");
        crate::patch::tests::synthetic_patch(&patch);
        let file = root.join("config/config.json");
        Config::default().save(&file).unwrap();
        let before = std::fs::read(&file).unwrap();
        let mut ui = Ui::new(vec![source.assets]);
        ui.patch = Some(patch);
        assert!(
            resolve_setup_with_data(
                true,
                &file,
                missing(root),
                &mut ui,
                || Ok(root.join("data"))
            )
            .unwrap()
            .is_none()
        );
        assert_eq!(ui.errors.len(), 1);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(std::fs::read_dir(root.join("data")).unwrap().count(), 0);
    }
    #[test]
    fn disc_folder_and_iso_use_the_interactive_setup_path_and_private_data_directory() {
        let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP_UI");
        let source = scratch.0.join("source");
        super::super::disc::tests::synthetic(&source);
        let iso = scratch.0.join("disc.iso");
        super::super::disc::tests::synthetic_iso(&source, &iso);
        for (index, selection) in [source, iso].into_iter().enumerate() {
            let config = scratch.0.join(format!("config-{index}/config.json"));
            let data = scratch.0.join(format!("data-{index}"));
            let mut ui = Ui::new(vec![selection]);
            let paths =
                resolve_setup_with_data(true, &config, missing(&scratch.0), &mut ui, || {
                    Ok(data.clone())
                })
                .unwrap()
                .unwrap();
            assert!(
                paths
                    .assets
                    .canonicalize()
                    .unwrap()
                    .starts_with(data.canonicalize().unwrap())
            );
            paths.validate().unwrap();
            assert_eq!(Config::load(&config).unwrap().game, Some(paths.clone()));
            assert!(!paths.assets.join(".incomplete").exists());
            assert_eq!(ui.picks, 1);
            let again =
                resolve_setup_with_data(false, &config, missing(&scratch.0), &mut ui, || {
                    panic!("saved setup must not extract again")
                })
                .unwrap()
                .unwrap();
            assert_eq!(again, paths);
            assert_eq!(ui.picks, 1);
        }
    }
    #[test]
    fn declining_disc_plan_does_not_create_config_or_data() {
        let scratch = crate::fixtures::ScratchDirectory::new("DISC_SETUP_UI");
        let source = scratch.0.join("source");
        super::super::disc::tests::synthetic(&source);
        let config = scratch.0.join("config/config.json");
        let data = scratch.0.join("data");
        let mut ui = Ui::new(vec![source]);
        ui.accept = false;
        assert!(
            resolve_setup_with_data(true, &config, missing(&scratch.0), &mut ui, || Ok(
                data.clone()
            ))
            .unwrap()
            .is_none()
        );
        assert!(!config.exists());
        assert!(!data.exists());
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
    fn desktop_launch_decision_for_each_platform() {
        for (console, interactive) in [
            (
                Console::Windows {
                    attached_processes: 0,
                },
                true,
            ),
            (
                Console::Windows {
                    attached_processes: 1,
                },
                true,
            ),
            (
                Console::Windows {
                    attached_processes: 2,
                },
                false,
            ),
            (
                Console::Windows {
                    attached_processes: 20,
                },
                false,
            ),
            (
                Console::Other {
                    stderr_is_terminal: false,
                },
                true,
            ),
            (
                Console::Other {
                    stderr_is_terminal: true,
                },
                false,
            ),
        ] {
            assert_eq!(
                Launch::new(false, false, console).show_fatal_dialog(),
                interactive,
                "{console:?}"
            );
            for (arguments, automation) in [(true, false), (false, true), (true, true)] {
                let launch = Launch::new(arguments, automation, console);
                assert!(
                    !launch.show_fatal_dialog(),
                    "{console:?}: args={arguments}, CI/test={automation}"
                );
                assert!(!launch.use_setup(false, false));
                if automation {
                    assert!(!launch.use_setup(true, false));
                }
            }
        }
        assert!(
            !Launch::from_process().show_fatal_dialog(),
            "a test harness is never a desktop launch"
        );
    }
    #[test]
    fn terminal_setup_is_explicit_and_path_flags_always_bypass_it() {
        for console in [
            Console::Windows {
                attached_processes: 2,
            },
            Console::Other {
                stderr_is_terminal: true,
            },
        ] {
            let mut launch = Launch::new(true, false, console);
            assert!(!launch.use_setup(false, false));
            assert!(
                launch.use_setup(true, false),
                "--setup works from a terminal"
            );
            assert!(!launch.use_setup(true, true), "path flags never open setup");
            assert!(!launch.show_fatal_dialog());
            launch.opened_picker();
            assert!(launch.show_fatal_dialog());
        }
    }
    #[test]
    fn missing_console_defaults_or_bad_config_explain_how_to_run_setup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let config = root.join("config.json");
        let error = resolve_console(&[], || Ok(config.clone()), missing(root), |_| {}).unwrap_err();
        assert!(error.contains("--assets"));
        assert!(error.contains("Run with --setup"));
        assert!(!config.exists());
        std::fs::write(&config, "not json").unwrap();
        assert!(
            resolve_console(&[], || Ok(config), missing(root), |_| {})
                .unwrap_err()
                .contains("Run with --setup")
        );
        let paths = missing(root);
        let original = resolve_flags(
            &all_flags(&paths),
            || panic!("no config lookup"),
            GamePaths::default(),
            |_| {},
        )
        .unwrap_err();
        let flag_error = resolve_console(
            &all_flags(&paths),
            || panic!("no config lookup"),
            GamePaths::default(),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(flag_error, original, "flag errors keep the previous text");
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

//! Native launcher UI. Called on the main thread, before winit/media startup.
use super::setup_report::{SetupReport, SourceSpec};
use super::{Config, GamePaths, config_path, version_notice};
use backend::{Backend, FileDialog, MessageDialog, SystemBackend};
use found::FoundSource;
use rfd::{MessageButtons, MessageDialogResult, MessageLevel};
mod backend;
use std::path::{Path, PathBuf};
mod cancel;
mod command;
mod destination;
#[cfg(test)]
mod failure_flow_tests;
#[cfg(test)]
mod feedback_tests;
mod found;
mod language;
mod old_copies;
pub(crate) mod onboarding;
mod planning;
mod publication;
#[cfg(test)]
mod repair_tests;
#[cfg(test)]
mod sequence_tests;
mod start_folder;
#[cfg(test)]
mod startup_files_tests;
mod storage;
#[cfg(test)]
mod wording_tests;
pub use command::{Options, SetupFailure, resolve_with_options};

fn retry(backend: &mut impl Backend, message: &str) -> bool {
    MessageDialog::new()
        .set_title("OpenMT2001 setup")
        .set_level(MessageLevel::Error)
        .set_description(format!(
            "{message}\n\nChoose OK to choose again, or Cancel to close setup."
        ))
        .set_buttons(MessageButtons::OkCancel)
        .show(backend)
        == MessageDialogResult::Ok
}
pub fn show_error(message: &str) {
    MessageDialog::new()
        .set_title("OpenMT2001")
        .set_level(MessageLevel::Error)
        .set_description(message)
        .set_buttons(MessageButtons::Ok)
        .show(&mut SystemBackend::default());
}
/// Modal errors belong only to a double-click launch or a setup flow that
/// actually opened a picker. Desktop shortcuts with arguments also need visible
/// errors. Console/automation launches keep stderr + exit code.
#[derive(Debug)]
pub struct Launch {
    interactive: bool,
    desktop: bool,
    picker_opened: bool,
    automation: bool,
    /// The last file or folder the person picked: the next chooser opens beside it.
    last_pick: Option<PathBuf>,
    /// An installed game the search found but setup would refuse (a Minimum
    /// install, or one with files missing): the questions say so (#1527, #1530).
    unusable_install: Option<crate::player_config::locate::Candidate>,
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
            cfg!(test)
                || std::env::var_os("CI").is_some()
                || std::env::args_os().any(|arg| arg == "--non-interactive"),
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
            desktop: launched_from_desktop,
            picker_opened: false,
            automation,
            last_pick: None,
            unusable_install: None,
        }
    }
    fn use_setup(&self, requested: bool, has_path_flags: bool) -> bool {
        !self.automation && !has_path_flags && (requested || self.interactive)
    }
    /// Whether the next launch will open setup by itself. A failed load may
    /// promise "setup will open the next time" only then. A desktop shortcut
    /// that passes arguments still shows error dialogs (`show_fatal_dialog`),
    /// but its next launch skips setup unless `--setup` is given, so the
    /// promise would repeat forever.
    pub fn next_launch_opens_setup(&self) -> bool {
        self.interactive
    }
    pub fn show_fatal_dialog(&self) -> bool {
        !self.automation && (self.desktop || self.picker_opened)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    Use,
    Choose,
    Cancel,
}
/// A copy about to be made: what to tell the person, and what the button that
/// starts it says.
struct CopyOffer<'a> {
    describe: &'a dyn Fn(&Path) -> String,
    accept: &'a str,
    /// A copy made after the game was already copied: the folder chosen for
    /// the first copy is used again and only the size is confirmed.
    patch: bool,
}
enum PatchChoice {
    Skip,
    File(PathBuf),
    Cancel,
    /// The patch did not work and the person has been told: back to choosing
    /// the game, with the attempt undone.
    Restart,
}
/// The error `optional_patch` ends with after a `PatchChoice::Restart`; the
/// workflow asks for the game again without explaining it a second time.
const RESTART: &str = "Setup went back to choosing the game";
trait Dialogs {
    fn storage_info(
        &mut self,
        _file: &Path,
        _paths: &GamePaths,
        _report: &SetupReport,
        _config: &Config,
    ) {
    }
    fn working(&mut self, message: &str) -> Option<super::disc::progress::ProgressWindow> {
        eprintln!("{message}");
        None
    }
    fn configuration_warning(&mut self, message: &str) {
        eprintln!("{message}");
    }
    /// Offered once, before the chooser: a copy of the game that setup found
    /// by itself. Unattended setup never searches.
    fn found_source(&mut self) -> FoundSource {
        FoundSource::Chooser
    }
    fn pick_folder(&mut self) -> Option<PathBuf>;
    fn choose_language(&mut self, _paths: &mut GamePaths) -> Result<bool, String> {
        Ok(true)
    }
    /// The languages a disc holds (folder names, the default first), before
    /// anything is copied: a language asked for that the disc lacks is
    /// refused here, not after the copy.
    fn disc_languages(&mut self, _codes: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn retry(&mut self, message: &str) -> bool;
    /// The technical text behind a failure message: for the terminal and
    /// `setup.log`, never for a dialog.
    fn technical(&mut self, detail: &str) {
        eprintln!("{detail}");
    }
    /// A rejected pick with one safe alternative beside it: use it, choose
    /// again, or close setup. Unattended setup never takes the alternative.
    fn offer(&mut self, message: &str, _alternative: &Path) -> Offer {
        if self.retry(message) {
            Offer::Choose
        } else {
            Offer::Cancel
        }
    }
    fn retry_patch(&mut self, message: &str) -> bool {
        self.retry(message)
    }
    /// A patch file that cannot be used. Stays on the patch step: choose
    /// another file, skip the patch, or cancel setup.
    fn patch_problem(&mut self, message: &str, source: &str) -> PatchChoice {
        if self.retry_patch(message) {
            self.pick_patch(source)
        } else {
            PatchChoice::Cancel
        }
    }
    fn pick_patch(&mut self, _source: &str) -> PatchChoice {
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
    fn data_destination(&mut self, default: &Path, _bytes: u64) -> Result<Option<PathBuf>, String> {
        Ok(Some(default.into()))
    }
    /// Whether the person is asked about a patch for a copy of this version.
    fn offers_patch(&self, _version: &str) -> bool {
        true
    }
    /// Where a copy goes and whether it starts, as one question: the answer is
    /// the folder, or `None` when the person cancels.
    fn copy_place(
        &mut self,
        default: &Path,
        bytes: u64,
        copy: &CopyOffer,
    ) -> Result<Option<PathBuf>, String> {
        let Some(data) = self.data_destination(default, bytes)? else {
            return Ok(None);
        };
        let available = super::disc::available_space(
            &super::disc::existing_ancestor(&data).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(self
            .confirm_disc(&format!(
                "{}\n\n{} free. Continue? Escape or closing the progress window cancels the copy.",
                (copy.describe)(&data),
                super::disc::display_size(available)
            ))
            .then_some(data))
    }
    fn publish_config(&mut self, config: &Config, file: &Path) -> Result<(), String> {
        config.save(file)
    }
    fn save_config(&self) -> bool {
        true
    }
}
struct NativeDialogs<'a, B = SystemBackend> {
    launch: &'a mut Launch,
    backend: B,
    selected_data: Option<PathBuf>,
    storage: Option<storage::StorageInfo>,
}
impl<B: Backend> Dialogs for NativeDialogs<'_, B> {
    fn storage_info(
        &mut self,
        file: &Path,
        paths: &GamePaths,
        report: &SetupReport,
        config: &Config,
    ) {
        self.storage = Some(
            storage::StorageInfo::new(file, paths, &report.source, config)
                .with_report(report.details()),
        );
    }
    fn working(&mut self, message: &str) -> Option<super::disc::progress::ProgressWindow> {
        self.backend.working(message)
    }
    fn data_destination(&mut self, default: &Path, bytes: u64) -> Result<Option<PathBuf>, String> {
        Ok(destination::choose(
            &mut self.backend,
            &mut self.selected_data,
            default,
            bytes,
        ))
    }
    fn offers_patch(&self, version: &str) -> bool {
        // Nothing a patch brings is missing from a copy that is already 1.4.
        version != "1.4"
    }
    fn copy_place(
        &mut self,
        default: &Path,
        bytes: u64,
        copy: &CopyOffer,
    ) -> Result<Option<PathBuf>, String> {
        if copy.patch
            && let Some(folder) = self.selected_data.clone()
            && let Ok(available) = destination::check(&folder, bytes)
        {
            let text = format!(
                "{}\n\nAbout {} needed, {} free.",
                (copy.describe)(&folder),
                super::disc::display_size(bytes),
                super::disc::display_size(available)
            );
            return Ok(self.confirm_disc(&text).then_some(folder));
        }
        Ok(destination::offer(
            &mut self.backend,
            &mut self.selected_data,
            default,
            bytes,
            &destination::Offer {
                describe: copy.describe,
                accept: copy.accept,
            },
        ))
    }
    fn configuration_warning(&mut self, message: &str) {
        eprintln!("{message}");
        MessageDialog::new()
            .set_title("OpenMT2001 configuration recovery")
            .set_level(MessageLevel::Warning)
            .set_description(message)
            .set_buttons(MessageButtons::Ok)
            .show(&mut self.backend);
    }
    fn found_source(&mut self) -> FoundSource {
        let window = self.backend.searching("Looking for your game");
        let found = super::locate::find(window);
        self.offer_found(&found)
    }
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.launch.opened_picker();
        loop {
            let chosen = match MessageDialog::new()
                .set_title("OpenMT2001 setup")
                .set_description(found::first_question(self.launch.unusable_install.as_ref()))
                .set_buttons(MessageButtons::YesNoCancelCustom(
                    "Folder or disc".into(),
                    "ISO file".into(),
                    "Cancel".into(),
                ))
                .show(&mut self.backend)
            {
                MessageDialogResult::Custom(choice) if choice == "Folder or disc" => self
                    .chooser()
                    .set_title(
                        "Choose your installed game folder or the top-level folder of your disc",
                    )
                    .pick_folder(&mut self.backend),
                MessageDialogResult::Custom(choice) if choice == "ISO file" => self
                    .chooser()
                    .set_title("Choose an ISO image of your original game disc")
                    .add_filter("Disc image", &super::disc::IMAGE_EXTENSIONS)
                    .pick_file(&mut self.backend),
                _ => return None,
            };
            if chosen.is_some() {
                self.launch.last_pick.clone_from(&chosen);
            }
            if chosen.is_some() || self.backend.has_failure() {
                return chosen;
            }
        }
    }
    fn choose_language(&mut self, paths: &mut GamePaths) -> Result<bool, String> {
        Ok(language::select(&mut self.backend, paths))
    }

    fn pick_patch(&mut self, _source: &str) -> PatchChoice {
        loop {
            match MessageDialog::new()
            .set_title("OpenMT2001 optional patch")
            .set_description(format!("{_source}\n\nOptional: add your own patch for Monopoly Tycoon, the .exe installer for version 1.2, 1.3 or 1.4. A patch fixes problems and adds later content; most people can skip it. Setup reads the patch without running it and makes a separate patched copy; your files stay unchanged. Choose Skip patch to use your current copy."))
            .set_buttons(MessageButtons::YesNoCancelCustom("Choose patch".into(), "Skip patch".into(), "Cancel setup".into()))
            .show(&mut self.backend)
            {
                MessageDialogResult::Custom(choice) if choice == "Choose patch" => {
                    if let Some(file) = self.choose_patch_file() { return PatchChoice::File(file); }
                    if self.backend.has_failure() { return PatchChoice::Cancel; }
                }
                MessageDialogResult::Custom(choice) if choice == "Skip patch" => return PatchChoice::Skip,
                _ => return PatchChoice::Cancel,
            }
        }
    }
    fn patch_problem(&mut self, message: &str, _source: &str) -> PatchChoice {
        loop {
            match MessageDialog::new()
                .set_title("OpenMT2001 patch")
                .set_level(MessageLevel::Error)
                .set_description(message)
                .set_buttons(MessageButtons::YesNoCancelCustom(
                    "Choose another file".into(),
                    "Skip patch".into(),
                    "Cancel setup".into(),
                ))
                .show(&mut self.backend)
            {
                MessageDialogResult::Custom(choice) if choice == "Choose another file" => {
                    if let Some(file) = self.choose_patch_file() {
                        return PatchChoice::File(file);
                    }
                    if self.backend.has_failure() {
                        return PatchChoice::Cancel;
                    }
                }
                MessageDialogResult::Custom(choice) if choice == "Skip patch" => {
                    return PatchChoice::Skip;
                }
                _ => return PatchChoice::Cancel,
            }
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
            .show(&mut self.backend)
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
    fn retry(&mut self, message: &str) -> bool {
        retry(&mut self.backend, message)
    }
    fn technical(&mut self, detail: &str) {
        eprintln!("{detail}");
        self.backend.log_detail(detail);
    }
    fn offer(&mut self, message: &str, _alternative: &Path) -> Offer {
        match MessageDialog::new()
            .set_title("OpenMT2001 setup")
            .set_level(MessageLevel::Info)
            .set_description(message)
            .set_buttons(MessageButtons::YesNoCancelCustom(
                "Use this one".into(),
                "Choose another".into(),
                "Cancel setup".into(),
            ))
            .show(&mut self.backend)
        {
            MessageDialogResult::Custom(choice) if choice == "Use this one" => Offer::Use,
            MessageDialogResult::Custom(choice) if choice == "Choose another" => Offer::Choose,
            _ => Offer::Cancel,
        }
    }
    fn continue_version(&mut self, message: &str) -> bool {
        self.final_report(message, true)
    }
    fn final_report(&mut self, message: &str, warning: bool) -> bool {
        if let Some(storage) = &self.storage {
            loop {
                match MessageDialog::new()
                    .set_title("OpenMT2001 setup report")
                    .set_level(if warning {
                        MessageLevel::Warning
                    } else {
                        MessageLevel::Info
                    })
                    .set_description(format!(
                        "{message}\n\nStorage details has the full file locations and any differences from 1.4."
                    ))
                    .set_buttons(MessageButtons::YesNoCancelCustom(
                        "Start game".into(),
                        "Storage details".into(),
                        "Cancel setup".into(),
                    ))
                    .show(&mut self.backend)
                {
                    MessageDialogResult::Custom(choice) if choice == "Start game" => return true,
                    MessageDialogResult::Custom(choice) if choice == "Storage details" => {
                        storage.show(&mut self.backend)
                    }
                    _ => return false,
                }
            }
        }
        MessageDialog::new()
            .set_title("OpenMT2001 setup report")
            .set_level(if warning {
                MessageLevel::Warning
            } else {
                MessageLevel::Info
            })
            .set_description(message)
            .set_buttons(MessageButtons::OkCancel)
            .show(&mut self.backend)
            == MessageDialogResult::Ok
    }
}
impl<B: Backend> NativeDialogs<'_, B> {
    /// What the search found, as the one question before the chooser. An
    /// install setup would refuse is only remembered, for the questions' words.
    fn offer_found(&mut self, found: &[crate::player_config::locate::Candidate]) -> FoundSource {
        self.launch.unusable_install = found::unusable_install(found);
        if !found::has_usable(found) {
            return FoundSource::Chooser;
        }
        self.launch.opened_picker();
        found::offer(&mut self.backend, found)
    }
    /// A chooser that opens in a useful folder instead of the empty "Recent"
    /// list: beside the last pick, else Downloads, else home.
    fn chooser(&self) -> FileDialog {
        match start_folder::default_start(self.launch.last_pick.as_deref()) {
            Some(folder) => FileDialog::new().set_directory(folder),
            None => FileDialog::new(),
        }
    }
    fn choose_patch_file(&mut self) -> Option<PathBuf> {
        self.chooser()
            .set_title("Choose your patch file: version 1.2, 1.3 or 1.4 (it will not be run)")
            .add_filter("Patch file (.exe)", &["exe"])
            .pick_file(&mut self.backend)
    }
}
/// The new setup is saved: the copies that earlier setups made and the saved
/// settings no longer use are removed. A failure is logged and never fatal.
fn remove_old_copies(dialogs: &mut impl Dialogs, data: &Path, config: &Config, file: &Path) {
    if !may_clean(data, file) {
        eprintln!(
            "Left the game copies in '{}' alone: these settings are not the player's own",
            data.display()
        );
        return;
    }
    let (removed, failed) = old_copies::remove_unreferenced(data, config);
    for path in removed {
        eprintln!("Removed the earlier game copy '{}'", path.display());
    }
    if !failed.is_empty() {
        dialogs.technical(&format!(
            "Could not remove an earlier game copy: {}",
            failed.join("; ")
        ));
    }
}
/// The player's own game-data folder is only cleaned by a setup that saves the
/// player's own settings file. Any other settings file (a different `--config`)
/// must not delete copies the player's real settings still use, and a test must
/// never reach the real folder at all.
fn may_clean(data: &Path, file: &Path) -> bool {
    let Ok(real) = super::disc::data_directory() else {
        return true;
    };
    if !same_folder(&real, data) {
        return true;
    }
    if cfg!(test) {
        panic!(
            "a test reached the real game-data folder '{}'",
            data.display()
        );
    }
    config_path().is_ok_and(|own| own == file)
}
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
        || matches!((crate::path_resolve::canonicalize(a), crate::path_resolve::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}
/// The game-data folder a settings file belongs to: the player's own folder
/// for the player's own settings file, otherwise a `game-data` folder beside
/// the file. A test therefore never reaches the player's real game copies.
fn data_directory_for_config(file: &Path) -> Result<PathBuf, String> {
    if !cfg!(test) && config_path().is_ok_and(|own| own == file) {
        return super::disc::data_directory();
    }
    file.parent()
        .map(|folder| folder.join("game-data"))
        .ok_or_else(|| "Could not locate the game-data folder beside the settings file".into())
}
/// Shows a failure in plain words and asks whether to choose again. The
/// technical text goes to the log.
fn fail(dialogs: &mut impl Dialogs, error: &str) -> bool {
    let problem = super::problem::Problem::from_error(error);
    dialogs.technical(&problem.technical);
    dialogs.retry(&problem.message)
}
fn finish(
    mut paths: GamePaths,
    config: &mut Config,
    file: &Path,
    save_game: bool,
    mut report: Option<SetupReport>,
    dialogs: &mut impl Dialogs,
) -> Result<Option<GamePaths>, String> {
    let busy = dialogs.working("Checking game files before starting");
    let checked_paths = paths.clone();
    let Some(notice) = planning::run(busy, move || {
        checked_paths
            .validate()
            .and_then(|()| version_notice(&checked_paths))
    })?
    else {
        return Ok(None);
    };
    let mut updated = config.clone();
    let mut changed = save_game;
    let acknowledged = notice.as_ref().is_some_and(|notice| {
        updated
            .extensions
            .get("acknowledged_inputs")
            .and_then(|v| v.as_array())
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|v| v.as_str() == Some(&notice.fingerprint))
            })
    });
    if let Some(report) = &mut report {
        report.findings.extend(
            notice
                .as_ref()
                .and_then(|notice| notice.content_differences.clone()),
        );
        dialogs.storage_info(file, &paths, report, config);
        if !dialogs.final_report(
            &report.description(),
            notice.as_ref().is_some_and(|notice| notice.warning),
        ) {
            return Ok(None);
        }
    } else if let Some(notice) = &notice
        && !acknowledged
        && !dialogs.final_report(&notice.message, true)
    {
        return Ok(None);
    }
    if let Some(notice) = notice
        && !acknowledged
    {
        let items = updated
            .extensions
            .entry("acknowledged_inputs".to_owned())
            .or_insert_with(|| serde_json::json!([]));
        let items = items
            .as_array_mut()
            .ok_or("Invalid acknowledged_inputs in configuration (expected an array)")?;
        items.push(notice.fingerprint.into());
        changed = true;
    }
    config.protect_sources(file)?;
    config.protect_game_paths(&paths, file)?;
    crate::durable_write::source_paths::check(file.parent().ok_or("Configuration parent missing")?)
        .map_err(|e| e.to_string())?;
    super::asset_view::prepare(
        &mut paths,
        file.parent().ok_or("Configuration parent missing")?,
    )?;
    let paths = paths.absolute()?;
    if save_game {
        updated.game = Some(paths.clone());
    }
    if let Some(mut report) = report {
        report.paths = paths.clone();
        updated.extensions.insert(
            "setup_source".into(),
            serde_json::to_value(&report.source).map_err(|e| e.to_string())?,
        );
        updated.extensions.insert(
            "setup_report".into(),
            serde_json::to_value(report).map_err(|e| e.to_string())?,
        );
    }
    if changed && dialogs.save_config() {
        dialogs.publish_config(&updated, file)?;
    }
    *config = updated;
    Ok(Some(paths))
}

/// The languages a game folder holds, the default first (see `language`).
/// A selected patch may repair missing language files, so a folder named for a
/// language the game shipped in counts even before its banks are there: final
/// validation happens after that step; selecting a locale must not preempt it.
fn language_choices(paths: &GamePaths) -> Vec<PathBuf> {
    super::language::folders(&paths.assets, None)
}
/// The detected language folder named `code`, whatever its letter case.
fn language_choice(paths: &GamePaths, code: &str) -> Option<PathBuf> {
    super::language::folder_named(&paths.assets, code)
}
/// Why a language that was asked for cannot be used, naming the ones the
/// source does hold (`codes` are language folder names).
fn language_not_found(code: &str, codes: &[String]) -> String {
    let mut held: Vec<String> = Vec::new();
    for known in codes {
        let name = super::setup_report::language_name(known);
        let entry = if name == known {
            known.clone()
        } else {
            format!("{known} ({name})")
        };
        if !held.contains(&entry) {
            held.push(entry);
        }
    }
    if held.is_empty() {
        format!("Language '{code}' was not found in this source")
    } else {
        format!(
            "Language '{code}' was not found in this source. It has: {}.",
            held.join(", ")
        )
    }
}

/// The patches a disc carries, copied out to a private folder that is removed
/// when the returned guard is dropped, for a disc whose own game program is
/// not a release the engine reads. Such a copy cannot start as it is, and the
/// patch the disc ships beside the game brings it to a release that can, so
/// it is used when the person chooses no other. A disc with a release the
/// engine reads is left to the person's own choice of patch.
fn carried_patches(
    plan: &super::disc::DiscPlan,
    source: &SourceSpec,
) -> Option<(tempfile::TempDir, Vec<PathBuf>)> {
    if source.version != "unrecognized" {
        return None;
    }
    let folder = tempfile::Builder::new()
        .prefix("openmt2001-disc-patch-")
        .tempdir()
        .ok()?;
    let patches = plan.copy_carried_patches(folder.path());
    (!patches.is_empty()).then_some((folder, patches))
}

/// Stage all changes before saving config. Dropping a cancelled/failed stage
/// removes its private files and leaves the previous configuration untouched.
fn optional_patch(
    paths: GamePaths,
    config: &mut Config,
    file: &Path,
    dialogs: &mut impl Dialogs,
    data_directory: &impl Fn() -> Result<PathBuf, String>,
    source: SourceSpec,
    carried: &[PathBuf],
) -> Result<Option<GamePaths>, String> {
    // After a patch fails, the problem dialog hands back the next choice.
    let mut next_choice: Option<PatchChoice> = None;
    let mut carried = carried.iter();
    // The patch in hand is one the disc carries, not one the person chose.
    let mut from_disc = false;
    loop {
        let choice = match next_choice.take() {
            Some(choice) => choice,
            None if dialogs.offers_patch(&source.version) => dialogs.pick_patch(&source.summary()),
            None => PatchChoice::Skip,
        };
        // No patch chosen, and the disc carries one its game needs (see
        // `carried_patches`): that one is used.
        let choice = match choice {
            PatchChoice::Skip => match carried.next() {
                Some(patch) => {
                    from_disc = true;
                    dialogs.technical(&format!(
                        "The game program on this disc is not a version OpenMT2001 reads; using the patch the disc carries ({}).",
                        patch.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    PatchChoice::File(patch.clone())
                }
                None => PatchChoice::Skip,
            },
            choice => {
                from_disc = false;
                choice
            }
        };
        match choice {
            PatchChoice::Cancel => return Ok(None),
            PatchChoice::Restart => return Err(RESTART.into()),
            PatchChoice::Skip => {
                let busy = dialogs.working("Checking files for the setup report");
                let report_paths = paths.clone();
                let report_source = source.clone();
                let Some(report) = planning::run(busy, move || {
                    SetupReport::inspect(report_source, &report_paths)
                })?
                else {
                    return Ok(None);
                };
                return finish(paths.clone(), config, file, true, Some(report), dialogs);
            }
            PatchChoice::File(patch) => {
                let busy = dialogs.working(if from_disc {
                    "Checking the patch on the disc"
                } else {
                    "Checking the selected patch"
                });
                let plan_paths = paths.clone();
                let plan_patch = patch.clone();
                let planned = planning::run(busy, move || {
                    super::patch_overlay::OverlayPlan::open(&plan_paths, &plan_patch)
                });
                let plan = match planned {
                    Ok(Some(plan)) => plan,
                    Ok(None) => return Ok(None),
                    Err(error) => {
                        let problem = super::problem::explain_patch(&patch, &error);
                        dialogs.technical(&problem.technical);
                        // A patch nobody chose is not a problem to put to
                        // them: the copy is used as it is.
                        next_choice = Some(if from_disc {
                            PatchChoice::Skip
                        } else {
                            dialogs.patch_problem(&problem.message, &source.summary())
                        });
                        continue;
                    }
                };
                let describe = |data: &Path| {
                    format!(
                        "Setup will make a separate patched copy of the game in a new folder in:\n{}\nYour game files and the patch stay unchanged.",
                        super::setup_report::compact_path(data)
                    )
                };
                let Some(data) = dialogs.copy_place(
                    &data_directory()?,
                    plan.total_bytes,
                    &CopyOffer {
                        describe: &describe,
                        accept: "Make patched copy",
                        patch: true,
                    },
                )?
                else {
                    return Ok(None);
                };
                let mut staged = match dialogs.extract_patch(&plan, &data) {
                    Ok(staged) => staged,
                    Err(error) if error.ends_with(cancel::EXTRACTION_CANCELLED) => {
                        return Ok(None);
                    }
                    Err(error) => {
                        let problem = super::problem::Problem::from_error(&error);
                        dialogs.technical(&problem.technical);
                        next_choice = Some(if from_disc {
                            PatchChoice::Skip
                        } else {
                            dialogs.patch_problem(&problem.message, &source.summary())
                        });
                        continue;
                    }
                };
                staged.watch_publication(file);
                let mut updated = config.clone();
                if from_disc {
                    staged.record_from_disc(&mut updated);
                } else {
                    staged.record(&mut updated);
                }
                let busy = dialogs.working("Checking files for the setup report");
                let report_paths = staged.paths.clone();
                let report_source = source.clone();
                let Some(mut report) = planning::run(busy, move || {
                    SetupReport::inspect(report_source, &report_paths)
                })?
                else {
                    return Ok(None);
                };
                report.findings.push(if from_disc {
                    staged.report_from_disc()
                } else {
                    staged.report()
                });
                report.patch_applied = true;
                let result = finish(
                    staged.paths.clone(),
                    &mut updated,
                    file,
                    true,
                    Some(report),
                    dialogs,
                );
                return match result {
                    Ok(Some(paths)) => {
                        staged.retain();
                        *config = updated;
                        Ok(Some(paths))
                    }
                    Ok(None) => Ok(None),
                    Err(error) => {
                        if publication::must_retain(file, &staged.paths.assets, &error) {
                            staged.retain();
                            Err(publication::error(&error))
                        } else {
                            Err(error)
                        }
                    }
                };
            }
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

/// Path-flag launches never enter native UI, persist selected paths or create
/// asset aliases. Partial flags can recover a malformed config into a backup.
/// Supplying all five paths bypasses config location and loading entirely,
/// including malformed or future configuration files.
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
    let classic = NativeDialogs {
        launch,
        backend: SystemBackend::default(),
        selected_data: None,
        storage: None,
    };
    if !onboarding::enabled() {
        let mut dialogs = classic;
        let result = resolve_setup_at(setup, &config_path()?, GamePaths::default(), &mut dialogs);
        return cancel::complete(result, &mut dialogs.backend);
    }
    // One window for the whole first run. It opens only when a question needs
    // the player, and the classic dialogs take over if it cannot be shown.
    let mut dialogs = onboarding::Adaptive::new(classic, onboarding::open_window);
    let result = resolve_setup_at(setup, &config_path()?, GamePaths::default(), &mut dialogs);
    dialogs.finish(result)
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
    let saved = if all_paths {
        None
    } else {
        let file = locate_config()?;
        let config = Config::load_for_startup(&file, &mut notice)?;
        config.protect_sources(&file)?;
        Some((config, file))
    };
    let mut paths = saved
        .as_ref()
        .and_then(|(config, _)| config.game.clone())
        .unwrap_or(defaults);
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
    match &saved {
        Some((config, file)) => config.protect_game_paths(&paths, file)?,
        None => {
            crate::durable_write::source_paths::protect_game(&paths).map_err(|e| e.to_string())?
        }
    }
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
    let own_folder = path.to_owned();
    resolve_setup_with_data(setup, path, defaults, dialogs, move || {
        data_directory_for_config(&own_folder)
    })
}
fn resolve_setup_with_data(
    setup: bool,
    path: &Path,
    defaults: GamePaths,
    dialogs: &mut impl Dialogs,
    data_directory: impl Fn() -> Result<PathBuf, String>,
) -> Result<Option<GamePaths>, String> {
    let mut warnings = Vec::new();
    let loaded = Config::load_for_setup_with_recovery(
        path,
        |message| warnings.push(message.to_owned()),
        |game| {
            let busy = dialogs.working("Checking saved game files");
            let game = game.clone();
            planning::run(busy, move || game.validate())
        },
    )?;
    let Some((mut config, recovered)) = loaded else {
        return Ok(None);
    };
    for warning in warnings {
        dialogs.configuration_warning(&warning);
    }
    resolve_workflow(
        setup || recovered,
        path,
        defaults,
        dialogs,
        data_directory,
        &mut config,
        &[],
    )
}
#[allow(clippy::too_many_arguments)]
fn resolve_workflow(
    setup: bool,
    path: &Path,
    defaults: GamePaths,
    dialogs: &mut impl Dialogs,
    data_directory: impl Fn() -> Result<PathBuf, String>,
    config: &mut Config,
    overrides: &[(String, PathBuf)],
) -> Result<Option<GamePaths>, String> {
    if !setup {
        let paths = config.game.clone().unwrap_or(defaults);
        let checked_paths = paths.clone();
        let busy = dialogs.working("Checking game files");
        let Some(validation) = planning::run(busy, move || Ok(checked_paths.validate()))? else {
            return Ok(None);
        };
        match validation {
            Ok(()) => {
                return finish(paths, config, path, false, None, dialogs);
            }
            Err(error) if config.game.is_some() && !fail(dialogs, &error) => return Ok(None),
            Err(_) => {}
        }
    }
    let mut search_first = true;
    // A pick that setup offered in place of the rejected one skips the chooser.
    let mut offered: Option<PathBuf> = None;
    loop {
        let found = if let Some(folder) = offered.take() {
            FoundSource::Use(folder)
        } else if std::mem::take(&mut search_first) {
            dialogs.found_source()
        } else {
            FoundSource::Chooser
        };
        let folder = match found {
            FoundSource::Use(folder) => folder,
            FoundSource::Cancel => return Ok(None),
            FoundSource::Chooser => {
                let Some(folder) = dialogs.pick_folder() else {
                    return Ok(None);
                };
                folder
            }
        };
        let busy = dialogs.working("Checking the selected game files");
        let check_folder = folder.clone();
        let prepared = planning::run(busy, move || -> Result<_, String> {
            let detected = match super::disc::detect_with_hint(&check_folder) {
                Ok(detected) => detected,
                Err(rejected) => return Ok(Err(rejected)),
            };
            let source = match &detected {
                super::disc::Detected::Installed(paths) => {
                    Some(SourceSpec::inspect(&check_folder, paths, true)?)
                }
                super::disc::Detected::Disc(_) => None,
            };
            Ok(Ok((detected, source)))
        });
        let (detected, mut source) = match prepared {
            Ok(Some(Ok(prepared))) => prepared,
            Ok(Some(Err(rejected))) => {
                dialogs.technical(&rejected.problem.technical);
                match rejected.offer {
                    Some(alternative) => {
                        match dialogs.offer(&rejected.problem.message, &alternative) {
                            Offer::Use => {
                                offered = Some(alternative);
                                continue;
                            }
                            Offer::Choose => continue,
                            Offer::Cancel => return Ok(None),
                        }
                    }
                    None => {
                        if dialogs.retry(&rejected.problem.message) {
                            continue;
                        }
                        return Ok(None);
                    }
                }
            }
            Ok(None) => return Ok(None),
            Err(error) => {
                if fail(dialogs, &error) {
                    continue;
                }
                return Ok(None);
            }
        };
        // Discovery accepts a parent containing the installed game. Protect
        // the detected input tree, rather than unrelated settings beside it.
        protect_detected_source(&folder, &detected)?;
        let mut back_to_files = false;
        let result = match detected {
            super::disc::Detected::Installed(mut paths) => {
                let mut source = source.take().ok_or("Missing game-file check result")?;
                for (flag, value) in overrides {
                    paths.set_path(flag, value.clone());
                }
                if !dialogs.choose_language(&mut paths)? {
                    continue;
                }
                let mut updated = config.clone();
                updated.extensions.remove("patch_overlay");
                updated.extensions.remove("disc_import");
                source.locale = paths
                    .language
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into();
                let result = optional_patch(
                    paths,
                    &mut updated,
                    path,
                    dialogs,
                    &data_directory,
                    source,
                    &[],
                );
                if result.as_ref().is_ok_and(|paths| paths.is_some()) {
                    *config = updated;
                }
                result
            }
            super::disc::Detected::Disc(plan) => {
                let mut import = || -> Result<Option<GamePaths>, String> {
                    dialogs.disc_languages(&plan.locales())?;
                    let describe = |data: &Path| plan.description(data);
                    let Some(data) = dialogs.copy_place(
                        &data_directory()?,
                        plan.total_bytes,
                        &CopyOffer {
                            describe: &describe,
                            accept: "Copy game files",
                            patch: false,
                        },
                    )?
                    else {
                        return Ok(None);
                    };
                    let mut staged = dialogs.extract_disc(&plan, &data)?;
                    staged.watch_publication(path);
                    let busy = dialogs.working("Checking the copied game files");
                    let check_folder = folder.clone();
                    let check_paths = staged.paths.clone();
                    let Some(mut source) = planning::run(busy, move || {
                        SourceSpec::inspect(&check_folder, &check_paths, false)
                    })?
                    else {
                        return Ok(None);
                    };
                    for (flag, value) in overrides {
                        staged.paths.set_path(flag, value.clone());
                    }
                    if !dialogs.choose_language(&mut staged.paths)? {
                        back_to_files = true;
                        return Ok(None);
                    }
                    source.locale = staged
                        .paths
                        .language
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into();
                    let mut updated = config.clone();
                    updated.extensions.insert(
                        "disc_import".into(),
                        serde_json::json!({"assets": staged.paths.assets}),
                    );
                    updated.extensions.remove("patch_overlay");
                    let carried = carried_patches(&plan, &source);
                    let result = optional_patch(
                        staged.paths.clone(),
                        &mut updated,
                        path,
                        dialogs,
                        &data_directory,
                        source,
                        carried
                            .as_ref()
                            .map_or(&[], |(_, patches)| patches.as_slice()),
                    );
                    match result {
                        Ok(paths) => {
                            if paths.is_some() && !updated.extensions.contains_key("patch_overlay")
                            {
                                staged.retain();
                            }
                            *config = updated;
                            Ok(paths)
                        }
                        Err(error) => {
                            if publication::must_retain(path, &staged.paths.assets, &error) {
                                staged.retain();
                                Err(publication::error(&error))
                            } else {
                                Err(error)
                            }
                        }
                    }
                };
                import()
            }
        };
        if back_to_files {
            continue;
        }
        match result {
            Ok(paths) => {
                if paths.is_some()
                    && dialogs.save_config()
                    && let Ok(data) = data_directory()
                {
                    remove_old_copies(dialogs, &data, config, path);
                }
                return Ok(paths);
            }
            Err(error) if error.starts_with(publication::UNCERTAIN) => return Err(error),
            Err(error) if error == RESTART => continue,
            Err(error) if error.ends_with(cancel::EXTRACTION_CANCELLED) => {
                return Ok(None);
            }
            Err(error) => {
                if !fail(dialogs, &error) {
                    return Ok(None);
                }
            }
        }
    }
}
fn protect_detected_source(folder: &Path, detected: &super::disc::Detected) -> Result<(), String> {
    let input_root = match detected {
        super::disc::Detected::Installed(paths) => &paths.assets,
        super::disc::Detected::Disc(_) => folder,
    };
    crate::durable_write::source_paths::protect(&[input_root.to_owned()]).map_err(|e| e.to_string())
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
        /// The long report text that "Storage details" shows.
        details: Vec<String>,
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
                details: Vec::new(),
                cancel_patch: false,
            }
        }
    }
    impl Dialogs for Ui {
        fn storage_info(&mut self, _: &Path, _: &GamePaths, report: &SetupReport, _: &Config) {
            self.details.push(report.details());
        }
        fn configuration_warning(&mut self, message: &str) {
            self.errors.push(message.into());
        }
        fn confirm_disc(&mut self, _: &str) -> bool {
            self.accept
        }
        fn pick_patch(&mut self, _source: &str) -> PatchChoice {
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
    /// A folder shaped like an engine-made game copy (what the old-copy
    /// cleanup removes when no settings name it).
    fn decoy_copy(parent: &Path, name: &str) -> PathBuf {
        let folder = parent.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("mc.exe"), b"synthetic").unwrap();
        std::fs::write(folder.join(super::super::staging::MANAGED_MARKER), b"").unwrap();
        folder
    }
    #[test]
    fn setup_in_a_temporary_folder_never_touches_copies_outside_it() {
        let temp = tempfile::tempdir().unwrap();
        let bystander = tempfile::tempdir().unwrap();
        let source = install(&temp.path().join("source"));
        let file = temp.path().join("config/config.json");
        // The folder this setup cleans is beside its own settings file, never
        // the real per-user game-data folder.
        let own = data_directory_for_config(&file).unwrap();
        assert_eq!(own, temp.path().join("config/game-data"));
        if let Ok(real) = super::super::disc::data_directory() {
            assert!(!same_folder(&own, &real));
        }
        let outside = [
            decoy_copy(bystander.path(), "disc-kEep12"),
            decoy_copy(bystander.path(), "patched-kEep12"),
        ];
        let stale = decoy_copy(&own, "disc-stAle1");
        let mut ui = Ui::new(vec![source.assets.clone()]);
        resolve_setup_at(true, &file, source, &mut ui)
            .unwrap()
            .unwrap();
        assert!(!stale.exists(), "the setup's own old copy is removed");
        for kept in outside {
            assert!(kept.join("mc.exe").is_file(), "{}", kept.display());
        }
    }
    #[test]
    #[should_panic(expected = "a test reached the real game-data folder")]
    fn cleanup_refuses_the_real_game_data_folder_in_a_test() {
        // Only compares paths; nothing is read or removed.
        if let Ok(real) = super::super::disc::data_directory() {
            may_clean(&real, Path::new("/invented/config.json"));
        } else {
            panic!("a test reached the real game-data folder (none on this machine)");
        }
    }
    #[test]
    fn corrupt_config_recovery_keeps_bytes_and_allows_setup_and_startup() {
        let temp = tempfile::tempdir().unwrap();
        let source = install(&temp.path().join("source"));
        let file = temp.path().join("config/config.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        for setup in [false, true] {
            let broken = b"{synthetic spill t27";
            std::fs::write(&file, broken).unwrap();
            let mut ui = Ui::new(vec![source.assets.clone()]);
            let paths = resolve_setup_at(setup, &file, source.clone(), &mut ui)
                .unwrap()
                .unwrap();
            paths.validate().unwrap();
            assert_eq!(paths.executable, source.executable);
            assert_eq!(ui.picks, usize::from(setup));
            assert_eq!(ui.errors.len(), 1);
            assert!(ui.errors[0].contains("Invalid configuration"));
            assert!(ui.errors[0].contains("Using default settings"));
            assert_eq!(
                Config::load(&file).unwrap().game,
                setup.then(|| paths.clone())
            );
        }
        let backups: Vec<_> = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("config.json.corrupt-")
            })
            .collect();
        assert_eq!(
            backups.len(),
            2,
            "repeated recovery must preserve both backups"
        );
        for backup in backups {
            assert!(
                backup
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("config.json.corrupt-")
            );
            assert_eq!(
                std::fs::read(backup.join("config.json")).unwrap(),
                b"{synthetic spill t27"
            );
        }
    }

    #[test]
    fn corrupt_config_recovery_preserves_binary_input_when_setup_is_cancelled() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("config.json");
        let broken = [0xff, 0x00, 0xa5];
        std::fs::write(&file, broken).unwrap();
        let mut ui = Ui::new(vec![]);
        assert!(
            resolve_setup_at(true, &file, missing(temp.path()), &mut ui)
                .unwrap()
                .is_none()
        );
        assert!(!file.exists());
        assert_eq!(ui.picks, 1);
        assert_eq!(ui.errors.len(), 1);
        let backup = std::fs::read_dir(temp.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(std::fs::read(backup.join("config.json")).unwrap(), broken);
    }

    #[test]
    fn corrupt_config_recovery_keeps_future_versions_and_io_errors_untouched() {
        let temp = tempfile::tempdir().unwrap();
        let source = install(&temp.path().join("source"));
        let file = temp.path().join("config/config.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let future = br#"{"version":42,"future":{"invented":true}}"#;
        std::fs::write(&file, future).unwrap();
        let mut ui = Ui::new(vec![]);
        assert!(
            resolve_setup_at(true, &file, source.clone(), &mut ui)
                .unwrap_err()
                .contains("Unsupported configuration version 42")
        );
        assert_eq!(std::fs::read(&file).unwrap(), future);
        assert_eq!(
            std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
            1
        );
        let directory = temp.path().join("a-directory");
        std::fs::create_dir(&directory).unwrap();
        assert!(resolve_setup_at(true, &directory, source, &mut ui).is_err());
        assert!(directory.is_dir());
        assert_eq!(ui.picks, 0);
        assert!(ui.errors.is_empty());
    }

    #[test]
    fn corrupt_config_recovery_allows_console_startup_with_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let source = install(&temp.path().join("source"));
        let file = temp.path().join("config.json");
        let broken = br#"{"version":"damaged"}"#;
        std::fs::write(&file, broken).unwrap();
        let mut notices = Vec::new();
        let paths = resolve_flags(
            &[],
            || Ok(file.clone()),
            source.clone(),
            |message| notices.push(message.to_owned()),
        )
        .unwrap();
        assert_eq!(paths, source);
        assert!(
            notices
                .iter()
                .any(|notice| notice.contains("Using default settings"))
        );
        assert!(!file.exists());
        let backup = std::fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("config.json.corrupt-")
            })
            .unwrap();
        assert_eq!(std::fs::read(backup.join("config.json")).unwrap(), broken);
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
        assert!(ui.reports[0].contains("with your patch"));
        assert!(ui.details[0].contains("verified in a private copy"));
        assert!(ui.details[0].contains("version: unrecognized"));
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
        assert!(
            paths.executable.exists(),
            "a cancelled setup keeps the previously completed overlay"
        );
        let replacement = install(&root.join("replacement"));
        ui.cancel_patch = false;
        ui.folders.push_back(replacement.assets);
        assert!(
            resolve_setup_with_data(
                true,
                &file,
                missing(root),
                &mut ui,
                || Ok(root.join("data"))
            )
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
            !paths.executable.exists(),
            "once the replacement is saved, the copy it no longer uses is removed"
        );
        assert!(source.executable.exists(), "the person's own files stay");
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
            assert!(ui.reports[count - 1].contains("with your patch"));
            assert!(ui.details[count - 1].contains("verified in a private copy"));
            assert!(ui.details[count - 1].contains("Rules target version 1.4 for every copy"));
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
        // An empty archive passes the file check, so the failure comes after the
        // patched copy is made and that copy must be cleaned up.
        std::fs::write(source.scene_root.join("archive.bin"), b"").unwrap();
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
    fn setup_finds_base_files_beside_a_partial_gamedata_folder() {
        let scratch = crate::fixtures::ScratchDirectory::new("PARTIAL_GAMEDATA_SETUP");
        let root = &scratch.0;
        let source = install(&root.join("source"));
        std::fs::rename(
            source.assets.join("gamedata"),
            source.assets.join("Standard"),
        )
        .unwrap();
        std::fs::create_dir_all(source.assets.join("US/language")).unwrap();
        std::fs::rename(&source.language, source.assets.join("US/language/usa")).unwrap();
        let added = source.assets.join("gamedata/BuildTextures");
        std::fs::create_dir_all(&added).unwrap();
        std::fs::write(added.join("added.tga"), b"synthetic").unwrap();
        let file = root.join("config/config.json");
        let mut ui = Ui::new(vec![source.assets]);
        let paths = resolve_setup_at(true, &file, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        for name in [
            "Standard/Screens/DeepRed.tga",
            "Standard/BuildTextures/added.tga",
        ] {
            assert!(paths.assets.join(name).is_file(), "{name}");
        }
        assert!(paths.language.ends_with("US/language/usa"));
        // The saved view still finds everything on the next launch.
        let again = resolve_setup_at(false, &file, missing(root), &mut ui)
            .unwrap()
            .unwrap();
        assert_eq!(again, paths);
        assert_eq!(ui.picks, 1);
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
    #[test]
    fn failed_config_publication_keeps_any_prepared_game_referenced_by_saved_settings() {
        struct FailSave {
            ui: Ui,
            published: bool,
            saves: usize,
        }
        impl Dialogs for FailSave {
            fn pick_folder(&mut self) -> Option<PathBuf> {
                self.ui.pick_folder()
            }
            fn pick_patch(&mut self, source: &str) -> PatchChoice {
                self.ui.pick_patch(source)
            }
            fn retry(&mut self, message: &str) -> bool {
                self.ui.errors.push(message.into());
                false
            }
            fn continue_version(&mut self, _: &str) -> bool {
                true
            }
            fn publish_config(&mut self, config: &Config, file: &Path) -> Result<(), String> {
                self.saves += 1;
                if self.published {
                    config.save(file)?;
                }
                Err("injected settings publication failure".into())
            }
        }
        for published in [false, true] {
            for patched in [false, true] {
                let temp = tempfile::tempdir().unwrap();
                let source = temp.path().join("source");
                if patched {
                    install(&source);
                    for path in ["parameters/example.prm", "scripts/DEFAULT/example.lua"] {
                        std::fs::write(source.join(path), b"Rt8_hQ7_p3").unwrap();
                    }
                } else {
                    super::super::disc::tests::synthetic(&source);
                }
                let file = temp.path().join("engine/config.json");
                Config::default().save(&file).unwrap();
                let before = std::fs::read(&file).unwrap();
                let data = temp.path().join("data");
                let mut ui = FailSave {
                    ui: Ui::new(vec![source]),
                    published,
                    saves: 0,
                };
                if patched {
                    let patch = temp.path().join("patch.exe");
                    crate::patch::tests::synthetic_patch(&patch);
                    ui.ui.patch = Some(patch);
                }
                let result =
                    resolve_setup_with_data(true, &file, missing(temp.path()), &mut ui, || {
                        Ok(data.clone())
                    });
                assert_eq!(
                    ui.saves, 1,
                    "every fixture must reach the save boundary: {:?}",
                    ui.ui.errors
                );
                if published {
                    let saved = Config::load(&file).unwrap().game.unwrap();
                    assert!(
                        saved.assets.is_dir(),
                        "published settings must never point at a discarded prepared copy"
                    );
                    assert!(saved.executable.is_file());
                    assert!(result.unwrap_err().starts_with(publication::UNCERTAIN));
                    assert!(
                        ui.ui.errors.is_empty(),
                        "a published save failure must not offer to choose original files again"
                    );
                } else {
                    assert!(result.unwrap().is_none());
                    assert_eq!(std::fs::read(&file).unwrap(), before);
                    assert_eq!(std::fs::read_dir(data).unwrap().count(), 0);
                }
            }
        }
    }
    #[test]
    fn language_back_returns_to_game_files_and_disc_staging_is_cleaned() {
        struct Back(Ui);
        impl Dialogs for Back {
            fn pick_folder(&mut self) -> Option<PathBuf> {
                self.0.pick_folder()
            }
            fn choose_language(&mut self, _: &mut GamePaths) -> Result<bool, String> {
                Ok(false)
            }
            fn retry(&mut self, message: &str) -> bool {
                panic!("Back must not show an error: {message}")
            }
            fn continue_version(&mut self, _: &str) -> bool {
                true
            }
        }
        for disc in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let source = temp.path().join("source");
            if disc {
                super::super::disc::tests::synthetic(&source);
            } else {
                install(&source);
            }
            let file = temp.path().join("config/config.json");
            Config::default().save(&file).unwrap();
            let before = std::fs::read(&file).unwrap();
            let data = temp.path().join("data");
            let mut ui = Back(Ui::new(vec![source]));
            assert!(
                resolve_setup_with_data(true, &file, missing(temp.path()), &mut ui, || Ok(
                    data.clone()
                ))
                .unwrap()
                .is_none()
            );
            assert_eq!(ui.0.picks, 2, "Back must reopen game-file selection");
            assert_eq!(std::fs::read(file).unwrap(), before);
            if disc {
                assert_eq!(std::fs::read_dir(data).unwrap().count(), 0);
            }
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
    fn cancelling_final_report_cleans_disc_stage_and_preserves_previous_setup() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("disc");
        super::super::disc::tests::synthetic(&source);
        let data = temp.path().join("data");
        let file = temp.path().join("config/config.json");
        Config::default().save(&file).unwrap();
        let before = std::fs::read(&file).unwrap();
        struct Decline(Ui);
        impl Dialogs for Decline {
            fn pick_folder(&mut self) -> Option<PathBuf> {
                self.0.pick_folder()
            }
            fn retry(&mut self, message: &str) -> bool {
                self.0.retry(message)
            }
            fn confirm_disc(&mut self, _: &str) -> bool {
                true
            }
            fn continue_version(&mut self, _: &str) -> bool {
                false
            }
        }
        let mut ui = Decline(Ui::new(vec![source]));
        assert!(
            resolve_setup_with_data(true, &file, missing(temp.path()), &mut ui, || Ok(
                data.clone()
            ))
            .unwrap()
            .is_none()
        );
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(std::fs::read_dir(data).unwrap().count(), 0);
    }
    #[test]
    fn malformed_patch_can_be_skipped_in_the_same_source_attempt() {
        let temp = tempfile::tempdir().unwrap();
        let source = install(&temp.path().join("game"));
        let patch = temp.path().join("bad-patch.exe");
        std::fs::write(&patch, b"invented invalid patch").unwrap();
        struct Recover(Ui);
        impl Dialogs for Recover {
            fn pick_folder(&mut self) -> Option<PathBuf> {
                self.0.pick_folder()
            }
            fn retry(&mut self, _: &str) -> bool {
                panic!("must not ask for another source")
            }
            fn retry_patch(&mut self, message: &str) -> bool {
                self.0.errors.push(message.into());
                true
            }
            fn pick_patch(&mut self, source: &str) -> PatchChoice {
                self.0.pick_patch(source)
            }
            fn final_report(&mut self, message: &str, warning: bool) -> bool {
                self.0.final_report(message, warning)
            }
            fn continue_version(&mut self, _: &str) -> bool {
                true
            }
        }
        let mut ui = Recover(Ui::new(vec![source.assets]));
        ui.0.patch = Some(patch);
        let file = temp.path().join("config/config.json");
        assert!(
            resolve_setup_at(true, &file, missing(temp.path()), &mut ui)
                .unwrap()
                .is_some()
        );
        assert_eq!(ui.0.picks, 1);
        assert_eq!(ui.0.patch_picks, 2);
        assert_eq!(ui.0.reports.len(), 1);
        assert_eq!(ui.0.errors.len(), 1);
        assert!(Config::load(&file).unwrap().game.is_some());
    }
    #[test]
    #[ignore = "requires supplied original executable versions; opens no UI"]
    fn setup_accepts_all_known_executable_versions_without_a_version_gate() {
        let temp = tempfile::tempdir().unwrap();
        for (fixture, label) in [
            ("EXE_10", "1.0"),
            ("EXE_12", "1.2"),
            ("EXE_V13", "1.3"),
            ("EXE", "1.4"),
        ] {
            let mut paths = install(&temp.path().join(label));
            paths.executable = crate::fixtures::path(fixture);
            let source = SourceSpec::inspect(&paths.assets, &paths, true).unwrap();
            assert_eq!(source.version, label);
            let report = SetupReport::inspect(source, &paths).unwrap();
            let mut ui = Ui::new(vec![]);
            let file = temp.path().join("storage").join(label).join("config.json");
            assert!(
                finish(
                    paths,
                    &mut Config::default(),
                    &file,
                    true,
                    Some(report),
                    &mut ui
                )
                .unwrap()
                .is_some()
            );
            assert_eq!(ui.reports.len(), 1);
            assert!(ui.reports[0].contains(&format!("version {label}")));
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
                assert_eq!(
                    launch.show_fatal_dialog(),
                    interactive && !automation,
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
            std::fs::read_dir(config.parent().unwrap())
                .unwrap()
                .filter(|entry| entry.as_ref().unwrap().file_name() != ".openmt-write.lock")
                .count(),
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

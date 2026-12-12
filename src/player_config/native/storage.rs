//! Optional storage details before the player commits a setup attempt.
use super::super::setup_report::{compact_path, display_path};
use super::{
    Config, GamePaths, MessageButtons, MessageDialogResult, MessageLevel, SourceSpec,
    backend::{Backend, MessageDialog},
};
use std::path::{Path, PathBuf};

pub(super) struct StorageInfo {
    config: PathBuf,
    game: PathBuf,
    original: PathBuf,
    profiles: PathBuf,
    patch: Option<PathBuf>,
    in_place: bool,
    /// What the report found and will use, kept off the short report dialog.
    report: String,
}
impl StorageInfo {
    pub fn new(file: &Path, paths: &GamePaths, source: &SourceSpec, config: &Config) -> Self {
        Self {
            config: file.into(),
            game: paths.assets.clone(),
            original: source.path.clone(),
            profiles: crate::profile::default_directory().join("profiles"),
            patch: config
                .extensions
                .get("patch_overlay")
                .and_then(|value| value.get("patch"))
                .and_then(|value| value.as_str())
                .map(PathBuf::from),
            in_place: source.kind == "Installed folder" && paths.assets.starts_with(&source.path),
            report: String::new(),
        }
    }
    pub fn with_report(mut self, details: String) -> Self {
        self.report = details;
        self
    }
    pub fn note(&self) -> &'static str {
        if self.in_place {
            "Keep this original game folder available whenever you play."
        } else {
            "Keep this prepared game copy available whenever you play."
        }
    }
    fn details_file(&self) -> PathBuf {
        self.config.with_file_name("setup-details.txt")
    }
    fn full_text(&self) -> String {
        let mut text = format!(
            "{}OpenMT2001 setup preview. These locations belong to the setup attempt whose Storage details you opened. Settings are saved only after Start game.\n\nGame files:\n{}\n\nOriginal copy:\n{}\n\nEngine settings:\n{}\n\nDefault profiles and saves:\n{}\n\n{}\nOlder completed copies stay on disk when you set up another copy.\n",
            self.report_block(),
            display_path(&self.game),
            display_path(&self.original),
            display_path(&self.config),
            display_path(&self.profiles),
            self.note()
        );
        if let Some(patch) = &self.patch {
            text.push_str(&format!("\nPatch file:\n{}\n", display_path(patch)));
        }
        text
    }
    /// The report's own text, followed by a blank line when there is any.
    fn report_block(&self) -> String {
        if self.report.is_empty() {
            String::new()
        } else {
            format!("{}\n\n", self.report)
        }
    }
    fn display_text(&self, saved: bool) -> String {
        let location = if saved {
            format!(
                "Full locations from this attempt are saved in:\n{}",
                compact_path(&self.details_file())
            )
        } else {
            "Could not save the details file. Check that the engine settings folder can be written to.".into()
        };
        format!(
            "{}Game files:\n{}\n\nEngine settings:\n{}\n\nDefault profiles and saves:\n{}\n\n{}\n\n{location}",
            self.report_block(),
            compact_path(&self.game),
            compact_path(&self.config),
            compact_path(&self.profiles),
            self.note()
        )
    }
    pub fn show(&self, backend: &mut impl Backend) {
        let saved =
            match crate::durable_write::write(&self.details_file(), self.full_text().as_bytes()) {
                Ok(()) => true,
                Err(error) => {
                    eprintln!("Could not save setup details: {error}");
                    false
                }
            };
        loop {
            let folder = match MessageDialog::new()
                .set_title("OpenMT2001 storage details")
                .set_description(self.display_text(saved))
                .set_scrollable(true)
                .set_buttons(MessageButtons::YesNoCancelCustom(
                    "Open game files".into(),
                    "Open settings folder".into(),
                    "Back".into(),
                ))
                .show(backend)
            {
                MessageDialogResult::Custom(choice) if choice == "Open game files" => &self.game,
                MessageDialogResult::Custom(choice) if choice == "Open settings folder" => {
                    self.config.parent().unwrap_or(Path::new("."))
                }
                _ => return,
            };
            if let Err(error) = backend.open_folder(folder) {
                MessageDialog::new().set_title("OpenMT2001 folder").set_level(MessageLevel::Error)
                    .set_description(format!("Setup could not ask your desktop to open that folder: {error}. Check that it is available and try again, or choose Back to return to setup."))
                    .set_buttons(MessageButtons::Ok).show(backend);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::backend::tests::FakeBackend;
    use super::*;
    fn source(path: PathBuf) -> SourceSpec {
        SourceSpec {
            path,
            kind: "Installed folder".into(),
            version: "unrecognized".into(),
            executable_sha256: String::new(),
            locale: "usa".into(),
        }
    }
    #[test]
    fn completion_distinguishes_original_folder_dependency_from_a_prepared_copy() {
        let temp = tempfile::tempdir().unwrap();
        let source = source(temp.path().join("invented original"));
        let mut paths = GamePaths {
            assets: source.path.clone(),
            ..GamePaths::default()
        };
        let file = temp.path().join("engine/config.json");
        assert!(
            StorageInfo::new(&file, &paths, &source, &Config::default())
                .note()
                .contains("original game folder")
        );
        paths.assets = temp.path().join("prepared copy");
        assert!(
            StorageInfo::new(&file, &paths, &source, &Config::default())
                .note()
                .contains("prepared game copy")
        );
    }
    #[test]
    fn details_open_the_requested_folders_and_back_preserves_full_locations() {
        let temp = tempfile::tempdir().unwrap();
        let source = source(temp.path().join("invented original"));
        let paths = GamePaths {
            assets: source.path.clone(),
            ..GamePaths::default()
        };
        let file = temp.path().join("engine/config.json");
        let info = StorageInfo::new(&file, &paths, &source, &Config::default());
        let mut backend = FakeBackend {
            replies: [
                MessageDialogResult::Yes,
                MessageDialogResult::No,
                MessageDialogResult::Cancel,
            ]
            .into(),
            ..Default::default()
        };
        info.show(&mut backend);
        assert_eq!(
            backend.opened_folders,
            [source.path.clone(), file.parent().unwrap().to_path_buf()]
        );
        assert_eq!(backend.messages.len(), 3);
        assert!(!file.exists(), "viewing details must not save settings");
        let text = std::fs::read_to_string(info.details_file()).unwrap();
        assert!(text.contains(&display_path(&source.path)));
        assert!(text.contains("Default profiles and saves"));
        assert!(text.contains("only after Start game"));
    }
    #[test]
    fn very_long_unicode_locations_are_short_on_screen_and_complete_in_the_details_file() {
        let temp = tempfile::tempdir().unwrap();
        let source = source(temp.path().join("é—".repeat(1000)).join("invented game"));
        let paths = GamePaths {
            assets: source.path.clone(),
            ..GamePaths::default()
        };
        let info = StorageInfo::new(
            &temp.path().join("engine/config.json"),
            &paths,
            &source,
            &Config::default(),
        );
        assert!(info.display_text(true).chars().count() < 700);
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Cancel].into(),
            ..Default::default()
        };
        info.show(&mut backend);
        assert!(
            std::fs::read_to_string(info.details_file())
                .unwrap()
                .contains(&display_path(&source.path))
        );
    }
    #[test]
    fn returning_from_storage_details_can_start_the_same_setup() {
        use super::super::{Console, Dialogs, Launch, NativeDialogs};
        let temp = tempfile::tempdir().unwrap();
        let source = source(temp.path().join("invented original"));
        let paths = GamePaths {
            assets: source.path.clone(),
            ..GamePaths::default()
        };
        let info = StorageInfo::new(
            &temp.path().join("engine/config.json"),
            &paths,
            &source,
            &Config::default(),
        );
        let mut launch = Launch::new(
            false,
            false,
            Console::Other {
                stderr_is_terminal: false,
            },
        );
        let mut ui = NativeDialogs {
            launch: &mut launch,
            selected_data: None,
            storage: Some(info),
            backend: FakeBackend {
                replies: [
                    MessageDialogResult::No,
                    MessageDialogResult::Cancel,
                    MessageDialogResult::Yes,
                ]
                .into(),
                ..Default::default()
            },
        };
        assert!(ui.final_report("Save setup and start?", false));
        assert_eq!(ui.backend.messages.len(), 3);
        assert!(
            ui.backend.messages[0]
                .description
                .contains("Storage details")
        );
        assert!(
            ui.backend.messages[1]
                .description
                .contains("original game folder")
        );
        assert!(
            ui.backend.messages[1]
                .description
                .contains("Default profiles and saves")
        );
    }
    /// The dialog text is what the real report dialog builds, including the
    /// Windows and macOS button explanation, so a longer caption or hint fails here.
    #[test]
    fn the_report_dialog_text_stays_short_for_every_case_with_button_help() {
        use super::super::super::setup_report::tests::{
            MAX_REPORT_LINES, REPORT_COLUMNS, sample_reports, sample_reports_in, wrapped_lines,
        };
        use super::super::{Console, Dialogs, Launch, NativeDialogs};
        let temp = tempfile::tempdir().unwrap();
        // Copies in a language with its own board add the board line.
        let reports = sample_reports().into_iter().chain(
            ["gb", "ger", "spa"]
                .into_iter()
                .flat_map(|language| sample_reports_in(temp.path(), language)),
        );
        for (name, report) in reports {
            let mut launch = Launch::new(
                false,
                false,
                Console::Other {
                    stderr_is_terminal: false,
                },
            );
            let mut ui = NativeDialogs {
                launch: &mut launch,
                selected_data: None,
                storage: None,
                backend: FakeBackend {
                    replies: [MessageDialogResult::Yes].into(),
                    ..Default::default()
                },
            };
            ui.storage_info(
                &temp.path().join("engine/config.json"),
                &report.paths,
                &report,
                &Config::default(),
            );
            assert!(ui.final_report(&report.description(), true));
            let mut request = ui.backend.messages.pop().unwrap();
            assert!(!request.scrollable);
            // Windows already added "Yes: Start game. No: Storage details. Cancel: ..."
            // when the dialog was built; elsewhere the short text must fit unexplained.
            if !cfg!(windows) {
                let lines = wrapped_lines(&request.description, REPORT_COLUMNS);
                assert!(
                    lines <= MAX_REPORT_LINES,
                    "{name}: {lines} lines:\n{}",
                    request.description
                );
                request.explain_standard_buttons();
            }
            // Windows dialogs are wider, so only a loose bound applies to the longer text.
            let lines = wrapped_lines(&request.description, REPORT_COLUMNS);
            assert!(
                lines <= MAX_REPORT_LINES + 4,
                "{name}: {lines} lines with button help"
            );
        }
    }
    #[test]
    fn storage_details_scroll_and_hold_the_whole_report() {
        use super::super::super::setup_report::tests::sample_reports;
        let temp = tempfile::tempdir().unwrap();
        let (_, report) = sample_reports()
            .into_iter()
            .find(|(_, report)| report.patch_applied)
            .unwrap();
        let info = StorageInfo::new(
            &temp.path().join("engine/config.json"),
            &report.paths,
            &report.source,
            &Config::default(),
        )
        .with_report(report.details());
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Cancel].into(),
            ..Default::default()
        };
        info.show(&mut backend);
        let request = &backend.messages[0];
        assert!(
            request.scrollable,
            "long text must not push buttons off screen"
        );
        assert!(request.description.contains("Rules follow version 1.4"));
        assert!(request.description.contains("Patch:"));
        assert!(
            backend.recorded_details.is_empty(),
            "a scrollable dialog is not cut short"
        );
    }
}

//! Unattended view over the same source/patch/extraction/commit workflow.
use super::*;

#[derive(Default)]
pub struct Options {
    pub source: Option<PathBuf>,
    pub patch: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub non_interactive: bool,
    pub locale: Option<String>,
}
impl Options {
    pub fn supplied(&self) -> bool {
        self.source.is_some()
            || self.patch.is_some()
            || self.data_dir.is_some()
            || self.locale.is_some()
    }
}
struct ConsoleDialogs {
    source: Option<PathBuf>,
    patch: Option<PathBuf>,
    error: Option<String>,
    save: bool,
    locale: Option<String>,
}
impl Dialogs for ConsoleDialogs {
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.source.take()
    }
    fn choose_language(&mut self, paths: &mut GamePaths) -> Result<bool, String> {
        if let Some(code) = &self.locale {
            paths.language = language_choices(paths)
                .into_iter()
                .find(|p| {
                    p.file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case(code))
                })
                .ok_or_else(|| format!("Language '{code}' was not found in this source"))?;
        }
        Ok(true)
    }
    fn pick_patch(&mut self, source: &str) -> PatchChoice {
        eprintln!("{source}");
        self.patch
            .take()
            .map(PatchChoice::File)
            .unwrap_or(PatchChoice::Skip)
    }
    fn retry(&mut self, message: &str) -> bool {
        self.error = Some(message.into());
        false
    }
    fn continue_version(&mut self, _: &str) -> bool {
        true
    }
    fn final_report(&mut self, _: &str, _: bool) -> bool {
        true
    }
    fn confirm_disc(&mut self, message: &str) -> bool {
        eprintln!("{message}");
        true
    }
    fn save_config(&self) -> bool {
        self.save
    }
}

#[derive(Debug)]
pub struct SetupFailure {
    pub message: String,
    pub exit_code: u8,
}
impl std::fmt::Display for SetupFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.message)
    }
}
impl std::error::Error for SetupFailure {}

pub fn resolve_with_options(
    overrides: &[(String, PathBuf)],
    setup: bool,
    options: Options,
    launch: &mut Launch,
) -> Result<Option<GamePaths>, SetupFailure> {
    let structured = options.supplied() || (options.non_interactive && setup);
    resolve_options(overrides, setup, options, launch).map_err(|message| {
        let exit_code = if message.starts_with("No game source supplied.") {
            2
        } else {
            1
        };
        if structured {
            println!(
                "{}",
                serde_json::json!({"status": "error", "message": message, "exit_code": exit_code})
            );
        }
        SetupFailure { message, exit_code }
    })
}

fn resolve_options(
    overrides: &[(String, PathBuf)],
    setup: bool,
    options: Options,
    launch: &mut Launch,
) -> Result<Option<GamePaths>, String> {
    if !(options.supplied() || options.non_interactive && setup) {
        if options.non_interactive {
            launch.automation = true;
        }
        return resolve(overrides, setup, launch);
    }
    // Explicit source options, tests and CI never invoke native controls.
    let file = config_path()?;
    let mut config = Config::load(&file)?;
    let reuse_saved = options.source.is_none();
    let source = options.source.or_else(|| {
        config.extensions.get("setup_source")
            .and_then(|value| serde_json::from_value::<SourceSpec>(value.clone()).ok())
            .map(|spec| spec.path)
    }).ok_or("No game source supplied. Use --source /path/to/game-or-disc.iso --non-interactive [--setup to save].")?;
    let data = options
        .data_dir
        .map(Ok)
        .unwrap_or_else(super::super::disc::data_directory)?;
    let mut dialogs = ConsoleDialogs {
        source: Some(source),
        patch: options.patch.or_else(|| {
            reuse_saved
                .then(|| {
                    config
                        .extensions
                        .get("patch_overlay")?
                        .get("patch")?
                        .as_str()
                        .map(PathBuf::from)
                })
                .flatten()
        }),
        error: None,
        save: setup,
        locale: options.locale,
    };
    let result = resolve_workflow(
        true,
        &file,
        GamePaths::default(),
        &mut dialogs,
        || Ok(data.clone()),
        &mut config,
        overrides,
    )?;
    if let Some(error) = dialogs.error {
        return Err(error);
    }
    if result.is_some() {
        let report = config
            .extensions
            .get("setup_report")
            .ok_or("Setup result missing")?;
        println!(
            "{}",
            serde_json::to_string(report).map_err(|e| e.to_string())?
        );
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unattended_source_uses_the_same_report_and_only_saves_on_request() {
        let temp = tempfile::tempdir().unwrap();
        let source = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
        let file = temp.path().join("config/config.json");
        for save in [false, true] {
            let mut config = Config::default();
            let mut ui = ConsoleDialogs {
                source: Some(source.assets.clone()),
                patch: None,
                error: None,
                save,
                locale: None,
            };
            let paths = resolve_workflow(
                true,
                &file,
                GamePaths::default(),
                &mut ui,
                || panic!("installed source needs no extraction"),
                &mut config,
                &[],
            )
            .unwrap()
            .unwrap();
            assert_eq!(file.exists(), save);
            assert!(ui.error.is_none());
            assert_eq!(
                config.extensions["setup_report"]["source"]["version"],
                "unrecognized"
            );
            assert_eq!(
                config.extensions["setup_report"]["paths"],
                serde_json::to_value(paths).unwrap()
            );
        }
    }
    #[test]
    fn unattended_bad_source_records_one_actionable_error_without_a_picker() {
        let temp = tempfile::tempdir().unwrap();
        let mut ui = ConsoleDialogs {
            source: Some(temp.path().into()),
            patch: None,
            error: None,
            save: true,
            locale: None,
        };
        let file = temp.path().join("config/config.json");
        assert!(
            resolve_workflow(
                true,
                &file,
                GamePaths::default(),
                &mut ui,
                || panic!("no extraction"),
                &mut Config::default(),
                &[]
            )
            .unwrap()
            .is_none()
        );
        assert!(
            ui.error
                .unwrap()
                .contains("Cannot read a complete game disc")
        );
        assert!(!file.exists());
    }
}

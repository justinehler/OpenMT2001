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
            paths.language = language_choice(paths, code).ok_or_else(|| {
                let held: Vec<String> = language_choices(paths)
                    .iter()
                    .filter_map(|folder| folder.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .collect();
                language_not_found(code, &held)
            })?;
        }
        Ok(true)
    }
    fn disc_languages(&mut self, codes: &[String]) -> Result<(), String> {
        match &self.locale {
            Some(code) if !codes.iter().any(|held| held.eq_ignore_ascii_case(code)) => {
                // Said as it is: the sentence already names what to ask for.
                let message = language_not_found(code, codes);
                Err(super::super::problem::Problem {
                    technical: message.clone(),
                    message,
                }
                .into_error())
            }
            _ => Ok(()),
        }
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
    /// Unattended preparation asks nothing: it states where the copy goes and
    /// goes on. Too little space still fails, with its own message, when the
    /// copy starts.
    fn copy_place(
        &mut self,
        default: &Path,
        _bytes: u64,
        copy: &CopyOffer,
    ) -> Result<Option<PathBuf>, String> {
        let available = super::super::disc::available_space(
            &super::super::disc::existing_ancestor(default).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        eprintln!(
            "{}",
            unattended_notice(&(copy.describe)(default), available)
        );
        Ok(Some(default.into()))
    }
    fn save_config(&self) -> bool {
        self.save
    }
}

/// What unattended setup prints before it copies: no question, no key to press.
fn unattended_notice(what: &str, available: u64) -> String {
    format!(
        "{what}\n{} free.",
        super::super::disc::display_size(available)
    )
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
    // Explicit unattended preparation must never open an error dialog, even
    // when launched by a shortcut or with stderr redirected.
    if options.non_interactive {
        launch.automation = true;
    }
    let structured = options.supplied() || (options.non_interactive && setup);
    let preparation_only = options.non_interactive;
    resolve_options(overrides, setup, options, launch).map(|paths| if preparation_only { None } else { paths }).map_err(|message| {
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
    resolve_source_at(overrides, setup, options, &config_path()?)
}

// This is also the test boundary: no environment mutation and no native controls.
fn resolve_source_at(
    overrides: &[(String, PathBuf)],
    setup: bool,
    options: Options,
    file: &Path,
) -> Result<Option<GamePaths>, String> {
    let mut config = Config::load_for_setup(file, |message| eprintln!("{message}"))?;
    let reuse_saved = options.source.is_none();
    let saved_source = config
        .extensions
        .get("setup_source")
        .and_then(|value| serde_json::from_value::<SourceSpec>(value.clone()).ok());
    let source = options.source.or_else(|| saved_source.as_ref().map(|spec| spec.path.clone()))
        .ok_or("No game source supplied. Use --source /path/to/game-or-disc.iso --non-interactive [--setup to save].")?;
    let locale = options.locale.or_else(|| {
        reuse_saved
            .then(|| saved_source.map(|spec| spec.locale))
            .flatten()
    });
    let data = options
        .data_dir
        .map(Ok)
        .unwrap_or_else(|| super::data_directory_for_config(file))?;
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
        locale,
    };
    let result = resolve_workflow(
        true,
        file,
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
    fn corrupt_config_does_not_block_unattended_setup() {
        let temp = tempfile::tempdir().unwrap();
        let source = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
        let file = temp.path().join("config/config.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let broken = b"invented truncated JSON";
        std::fs::write(&file, broken).unwrap();
        let paths = resolve_source_at(
            &[],
            true,
            Options {
                source: Some(source.assets.clone()),
                non_interactive: true,
                ..Options::default()
            },
            &file,
        )
        .unwrap()
        .unwrap();
        paths.validate().unwrap();
        assert_eq!(paths.executable, source.executable);
        assert_eq!(Config::load(&file).unwrap().game, Some(paths));
        let backup = std::fs::read_dir(file.parent().unwrap())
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
    fn incomplete_locale_can_be_selected_before_optional_patch_repair() {
        let temp = tempfile::tempdir().unwrap();
        let mut paths = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
        let language = paths.assets.join("language/ger");
        std::fs::create_dir_all(&language).unwrap();
        std::fs::write(language.join("tycoon.off"), b"invented offsets").unwrap();
        let mut ui = ConsoleDialogs {
            source: None,
            patch: None,
            error: None,
            save: false,
            locale: Some("ger".into()),
        };
        assert!(ui.choose_language(&mut paths).unwrap());
        assert_eq!(paths.language, language);
        assert!(!paths.language.join("tycoon.bin").exists());
        assert!(
            paths.validate().is_err(),
            "final validation still requires the repaired files"
        );
    }
    #[test]
    fn saved_source_keeps_the_selected_locale_on_unattended_setup() {
        let temp = tempfile::tempdir().unwrap();
        let source = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
        let language = source.assets.join("language/ger");
        std::fs::create_dir_all(&language).unwrap();
        for name in ["tycoon.off", "tycoon.bin", "Warning.tga", "loading.tga"] {
            std::fs::write(
                language.join(name),
                crate::player_config::validation::tests::bytes(name),
            )
            .unwrap();
        }
        let file = temp.path().join("config/config.json");
        let options = Options {
            source: Some(source.assets),
            locale: Some("ger".into()),
            ..Options::default()
        };
        let first = resolve_source_at(&[], true, options, &file)
            .unwrap()
            .unwrap();
        assert_eq!(first.language, language);
        let again = resolve_source_at(&[], true, Options::default(), &file)
            .unwrap()
            .unwrap();
        assert_eq!(again.language, language);
        assert_eq!(
            Config::load(&file).unwrap().extensions["setup_source"]["locale"],
            "ger"
        );
    }
    #[test]
    fn executable_override_retains_base_and_effective_identities() {
        let temp = tempfile::tempdir().unwrap();
        let source = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
        let replacement = temp.path().join("another.exe");
        let mut bytes = crate::player_config::validation::tests::bytes("mc.exe");
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&replacement, bytes).unwrap();
        let original_hash = crate::player_config::discovery::digest(&source.executable).unwrap();
        let replacement_hash = crate::player_config::discovery::digest(&replacement).unwrap();
        let file = temp.path().join("config/config.json");
        let paths = resolve_source_at(
            &[("--executable".into(), replacement.clone())],
            true,
            Options {
                source: Some(source.assets),
                ..Options::default()
            },
            &file,
        )
        .unwrap()
        .unwrap();
        assert_eq!(paths.executable, replacement);
        let config = Config::load(&file).unwrap();
        assert_eq!(
            config.extensions["setup_report"]["source"]["executable_sha256"],
            original_hash
        );
        assert_eq!(
            config.extensions["setup_report"]["effective_executable_sha256"],
            replacement_hash
        );
        assert_ne!(original_hash, replacement_hash);
    }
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
                || Ok(temp.path().join("data")),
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
    fn unattended_notice_states_the_copy_and_never_asks_a_question() {
        let text = unattended_notice("Setup will copy the game into a new folder.", 3 << 30);
        assert!(
            text.contains("3.0 GB free") || text.contains("free."),
            "{text}"
        );
        for word in ["Continue", "Escape", "?", "press"] {
            assert!(!text.contains(word), "{word}: {text}");
        }
    }
    #[test]
    fn unattended_disc_image_with_a_patch_finishes_without_any_dialog_or_input() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("disc");
        crate::player_config::disc::tests::synthetic(&source);
        let iso = temp.path().join("disc.iso");
        crate::player_config::disc::tests::synthetic_iso(&source, &iso);
        let patch = temp.path().join("patch.exe");
        crate::patch::tests::synthetic_patch(&patch);
        let file = temp.path().join("config/config.json");
        let paths = resolve_source_at(
            &[],
            true,
            Options {
                source: Some(iso),
                patch: Some(patch),
                data_dir: Some(temp.path().join("data")),
                non_interactive: true,
                ..Options::default()
            },
            &file,
        )
        .unwrap()
        .unwrap();
        paths.validate().unwrap();
        let config = Config::load(&file).unwrap();
        assert_eq!(config.game, Some(paths));
        assert_eq!(config.extensions["setup_report"]["patch_applied"], true);
    }
    /// Unattended setup of the made-up disc in several languages.
    fn by_language(
        temp: &Path,
        locale: Option<&str>,
    ) -> (Result<Option<GamePaths>, String>, PathBuf, PathBuf) {
        let source = temp.join("disc");
        if !source.exists() {
            crate::player_config::disc::tests::synthetic_by_language(&source);
        }
        let file = temp.join("config/config.json");
        let data = temp.join("data");
        let result = resolve_source_at(
            &[],
            true,
            Options {
                source: Some(source),
                data_dir: Some(data.clone()),
                non_interactive: true,
                locale: locale.map(str::to_owned),
                ..Options::default()
            },
            &file,
        );
        (result, file, data)
    }
    #[test]
    fn a_disc_in_several_languages_starts_in_english_or_in_the_one_asked_for() {
        for (asked, expected) in [(None, "gb"), (Some("hol"), "hol"), (Some("F"), "f")] {
            let temp = tempfile::tempdir().unwrap();
            let (result, file, _) = by_language(temp.path(), asked);
            let paths = result.unwrap().unwrap();
            paths.validate().unwrap();
            // The language lies where the disc's own group keeps it.
            assert!(paths.language.starts_with(&paths.assets), "{asked:?}");
            assert!(
                paths
                    .language
                    .ends_with(std::path::Path::new("language").join(expected)),
                "{asked:?}: {}",
                paths.language.display()
            );
            let config = Config::load(&file).unwrap();
            assert_eq!(config.game, Some(paths));
            assert_eq!(config.extensions["setup_source"]["locale"], expected);
            assert_eq!(
                config.extensions["setup_report"]["source"]["locale"],
                expected
            );
        }
    }
    #[test]
    fn a_language_the_disc_lacks_is_refused_before_anything_is_copied() {
        let temp = tempfile::tempdir().unwrap();
        let (result, file, data) = by_language(temp.path(), Some("ita"));
        let error = result.unwrap_err();
        assert_eq!(
            error,
            "Language 'ita' was not found in this source. It has: gb (English (UK)), f (French), hol (Dutch)."
        );
        assert!(!data.exists(), "nothing was copied");
        assert!(!file.exists(), "nothing was saved");
        // The language can then be given, with the same source.
        let (result, _, _) = by_language(temp.path(), Some("gb"));
        assert!(result.unwrap().is_some());
    }
    #[test]
    fn a_disc_whose_program_is_not_a_known_release_is_patched_from_the_disc_itself() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("disc");
        crate::player_config::disc::tests::synthetic_by_language(&source);
        crate::player_config::disc::tests::carry_patch(&source, "invented-patch.exe");
        let (result, file, data) = by_language(temp.path(), Some("hol"));
        let paths = result.unwrap().unwrap();
        paths.validate().unwrap();
        assert!(paths.assets.starts_with(data.canonicalize().unwrap()));
        assert_eq!(paths.language.file_name().unwrap(), "hol");
        let config = Config::load(&file).unwrap();
        assert_eq!(config.extensions["setup_report"]["patch_applied"], true);
        assert_eq!(
            config.extensions["setup_report"]["source"]["version"],
            "unrecognized"
        );
        let overlay = &config.extensions["patch_overlay"];
        assert_eq!(overlay["patch_from_disc"], "invented-patch.exe");
        // The private copy of the patch is gone, so no path to it is kept.
        assert!(overlay.get("patch").is_none());
        let findings = config.extensions["setup_report"]["findings"].to_string();
        assert!(
            findings.contains("'invented-patch.exe' from the disc"),
            "{findings}"
        );
        // Setting up again from the saved source reads it from the disc again.
        let again = resolve_source_at(
            &[],
            true,
            Options {
                data_dir: Some(data),
                non_interactive: true,
                ..Options::default()
            },
            &file,
        )
        .unwrap()
        .unwrap();
        again.validate().unwrap();
        assert_eq!(again.language.file_name().unwrap(), "hol");
        let config = Config::load(&file).unwrap();
        assert_eq!(config.extensions["setup_report"]["patch_applied"], true);
    }
    #[test]
    fn a_patch_the_person_gives_is_used_instead_of_the_one_on_the_disc() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("disc");
        crate::player_config::disc::tests::synthetic_by_language(&source);
        crate::player_config::disc::tests::carry_patch(&source, "invented-patch.exe");
        let chosen = temp.path().join("chosen.exe");
        crate::patch::tests::synthetic_patch(&chosen);
        let file = temp.path().join("config/config.json");
        resolve_source_at(
            &[],
            true,
            Options {
                source: Some(source),
                patch: Some(chosen.clone()),
                data_dir: Some(temp.path().join("data")),
                non_interactive: true,
                ..Options::default()
            },
            &file,
        )
        .unwrap()
        .unwrap();
        let overlay = &Config::load(&file).unwrap().extensions["patch_overlay"];
        assert_eq!(
            overlay["patch"],
            serde_json::to_value(chosen.canonicalize().unwrap()).unwrap()
        );
        assert!(overlay.get("patch_from_disc").is_none());
    }
    #[test]
    fn a_file_on_the_disc_that_only_looks_like_a_patch_is_passed_over_quietly() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("disc");
        crate::player_config::disc::tests::synthetic_by_language(&source);
        let folder = source.join("invented bonus/updates");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("not-a-patch.exe"), vec![3; 4096]).unwrap();
        let (result, file, _) = by_language(temp.path(), None);
        let paths = result.unwrap().unwrap();
        paths.validate().unwrap();
        let config = Config::load(&file).unwrap();
        assert_eq!(config.extensions["setup_report"]["patch_applied"], false);
        assert!(!config.extensions.contains_key("patch_overlay"));
    }
    #[test]
    fn a_language_missing_from_an_installed_game_names_the_ones_it_has() {
        let temp = tempfile::tempdir().unwrap();
        let mut paths = crate::player_config::discovery::tests::tree(&temp.path().join("source"));
        std::fs::create_dir_all(paths.assets.join("language/ger")).unwrap();
        let before = paths.language.clone();
        let mut ui = ConsoleDialogs {
            source: None,
            patch: None,
            error: None,
            save: false,
            locale: Some("swe".into()),
        };
        assert_eq!(
            ui.choose_language(&mut paths).unwrap_err(),
            "Language 'swe' was not found in this source. It has: usa (English (US)), ger (German)."
        );
        assert_eq!(paths.language, before);
        assert_eq!(
            language_not_found("swe", &[]),
            "Language 'swe' was not found in this source"
        );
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
                .contains("does not look like Monopoly Tycoon")
        );
        assert!(!file.exists());
    }
}

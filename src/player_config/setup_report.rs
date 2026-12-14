//! Source provenance and the single setup result. Pack validation can append
//! named-item findings here before the caller commits the prepared paths.
use super::{GamePaths, discovery};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A location as a person should read it. Windows hands back extended-length
/// paths (`\\?\D:\mt.iso`, `\\?\UNC\server\share`) from canonicalisation and
/// setup builds some paths with `/`; neither means anything to a player. The
/// prefix is dropped and a Windows-style path gets one separator style.
/// Display only: the path itself is never changed.
pub fn display_path(path: &Path) -> String {
    display_text(&path.to_string_lossy())
}

fn display_text(text: &str) -> String {
    let text = text.replace(['\n', '\r', '\t'], " ");
    let (text, extended) = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        (format!(r"\\{rest}"), true)
    } else if let Some(rest) = text
        .strip_prefix(r"\\?\")
        .or_else(|| text.strip_prefix(r"\\.\"))
    {
        (rest.to_owned(), true)
    } else {
        (text, false)
    };
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if extended || drive || text.starts_with(r"\\") || cfg!(windows) {
        text.replace('/', r"\")
    } else {
        text
    }
}

/// Dialogs show a compact location; metadata retains the complete path.
pub fn compact_path(path: &Path) -> String {
    shorten(display_path(path))
}

fn shorten(text: String) -> String {
    if text.chars().count() <= 80 {
        return text;
    }
    let first: String = text.chars().take(28).collect();
    let mut last: Vec<_> = text.chars().rev().take(47).collect();
    last.reverse();
    format!("{first}…{}", last.into_iter().collect::<String>())
}

/// Engine-authored labels for the folder names a language is found under: the
/// codes of the original disc (`usa`, `f`, `hol`, ...) and the other names an
/// edition may use (`gb`, `english`, `Deutsch`, ...). A name nobody knows is
/// shown as it is.
pub fn language_name(code: &str) -> &str {
    match code.to_ascii_lowercase().as_str() {
        "dan" | "dk" | "danish" | "dansk" => "Danish",
        "f" | "fr" | "fra" | "fre" | "french" | "francais" | "français" => "French",
        "fin" | "finnish" | "suomi" => "Finnish",
        "gb" | "uk" => "English (UK)",
        "usa" | "us" => "English (US)",
        "eng" | "english" => "English",
        "ger" | "de" | "deu" | "german" | "deutsch" => "German",
        "hol" | "nl" | "nld" | "dut" | "dutch" | "nederlands" => "Dutch",
        "ita" | "it" | "italian" | "italiano" => "Italian",
        "nor" | "no" | "norwegian" | "norsk" => "Norwegian",
        "por" | "pt" | "portuguese" | "portugues" | "português" => "Portuguese",
        "spa" | "es" | "esp" | "spanish" | "espanol" | "español" => "Spanish",
        "spa_bar" => "Spanish (Barcelona)",
        "spa_mad" => "Spanish (Madrid)",
        "swe" | "sv" | "swedish" | "svenska" => "Swedish",
        _ => code,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceSpec {
    pub path: PathBuf,
    pub kind: String,
    pub version: String,
    pub executable_sha256: String,
    pub locale: String,
}
impl SourceSpec {
    pub fn inspect(source: &Path, paths: &GamePaths, installed: bool) -> Result<Self, String> {
        let hash = match std::fs::metadata(&paths.executable) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            _ => discovery::digest(&paths.executable)?,
        };
        Ok(Self {
            path: crate::path_resolve::canonicalize(if installed { &paths.assets } else { source })
                .map_err(|e| e.to_string())?,
            kind: if installed {
                "Installed folder"
            } else if source.is_file() {
                "ISO disc image"
            } else if mounted_disc(source) {
                "Mounted disc"
            } else {
                "Disc folder"
            }
            .into(),
            version: discovery::executable_version(&hash).into(),
            executable_sha256: hash,
            locale: paths
                .language
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
        })
    }
    /// Formatted version tag for display (`v1.4` or `unrecognized version`).
    fn version_label(&self) -> String {
        if self.version == "unrecognized" {
            "unrecognized version".into()
        } else {
            format!("v{}", self.version)
        }
    }
    /// One short line: what kind of source, which version, which language.
    pub fn summary(&self) -> String {
        format!(
            "Source: {} ({}, {})",
            self.kind,
            self.version_label(),
            language_name(&self.locale)
        )
    }
    pub fn description(&self) -> String {
        format!(
            "Source: {} (version: {}, {})\nPath: '{}'",
            self.kind,
            self.version,
            language_name(&self.locale),
            compact_path(&self.path)
        )
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SetupReport {
    pub revision: u32,
    pub source: SourceSpec,
    pub effective_version: String,
    pub effective_executable_sha256: String,
    pub paths: GamePaths,
    /// Whether the user's own patch was applied to a private copy.
    pub patch_applied: bool,
    /// Only engine-authored findings belong here, never recovered payloads.
    pub findings: Vec<String>,
}
impl SetupReport {
    pub fn inspect(source: SourceSpec, paths: &GamePaths) -> Result<Self, String> {
        paths.validate()?;
        // Everything the engine reads must be there before "Start game" is
        // offered; files it can start without are reported instead.
        let mut findings = Vec::new();
        for group in super::content::missing(paths, false) {
            if group.fatal {
                return Err(super::problem::explain_files(
                    &group.files,
                    format!("Game files missing: {}", group.files.join(", ")),
                )
                .into_error());
            }
            findings.push(super::content::optional_note(&group.files));
        }
        let hash = discovery::digest(&paths.executable)?;
        Ok(Self {
            revision: 1,
            source,
            effective_version: discovery::executable_version(&hash).into(),
            effective_executable_sha256: hash,
            paths: paths.clone(),
            patch_applied: false,
            findings,
        })
    }
    /// The final question. System dialogs cannot scroll, so this stays a few
    /// short lines; everything long is in `details`, behind "Storage details".
    pub fn description(&self) -> String {
        let source = &self.source;
        let mut lines = vec![source.summary()];
        lines.push(
            match (self.effective_version.as_str(), self.patch_applied) {
                ("unrecognized", true) => "Playing: this copy (with your patch)".into(),
                ("unrecognized", false) => "Playing: this copy as-is".into(),
                (version, true) => format!("Playing: v{version} (with your patch)"),
                (version, false) => format!("Playing: v{version}"),
            },
        );
        lines.extend(self.board_line());
        // Files the game can start without, but a person should know are gone.
        lines.extend(
            self.findings
                .iter()
                .filter(|finding| finding.starts_with("Missing:"))
                .cloned(),
        );
        format!(
            "{}\n\nSave setup and start? (Cancel keeps your previous setup.)",
            lines.join("\n")
        )
    }
    /// The board a new profile starts with, when it follows the copy's
    /// language, named by that language (never by original text) and, as the
    /// copy's own language is already on the line above, without more words:
    /// the dialog has no room. `None` for the standard board, for a language
    /// with no board of its own, and on a machine whose installer recorded a
    /// board, which then decides.
    fn board_language(&self) -> Option<&str> {
        if crate::board_style::registered_default_board().is_some() {
            return None;
        }
        let board = crate::board_style::board_for_language_folder(
            &self.paths.assets,
            &self.paths.language,
        )?;
        if board == crate::board_style::DEFAULT_BOARD {
            return None;
        }
        Some(language_name(self.paths.language.file_name()?.to_str()?))
    }
    /// The short line for the final question.
    pub fn board_line(&self) -> Option<String> {
        Some(format!("Board: {}", self.board_language()?))
    }
    /// The same fact with its reason and where to change it, for the details.
    fn board_details(&self) -> Option<String> {
        Some(format!(
            "Board: {} (matches your game language; change anytime in Settings > Board).",
            self.board_language()?
        ))
    }
    /// The long text: compact locations, what differs from 1.4 and the rules.
    pub fn details(&self) -> String {
        let mut lines = vec![self.source.description()];
        lines.extend(self.board_details());
        if self.effective_version != self.source.version {
            lines.push(format!("Active version: v{}.", self.effective_version));
        }
        lines.extend(self.findings.iter().cloned());
        if self.effective_version == "unrecognized" {
            lines.push("Unrecognized version (known releases: 1.0, 1.2, 1.3, 1.4).".into());
            lines.push(
                "Rules target version 1.4 for every copy; some features may not work as expected."
                    .into(),
            );
        } else {
            // A recognised release is an ordinary copy: one calm line.
            lines.push(format!(
                "Version {}. Rules follow version 1.4 for all copies.",
                self.effective_version
            ));
        }
        lines.join("\n\n")
    }
}

#[cfg(target_os = "linux")]
fn mounted_disc(source: &Path) -> bool {
    std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|text| {
        let Ok(source) = crate::path_resolve::canonicalize(source) else {
            return false;
        };
        text.lines().any(|line| {
            let Some((fields, filesystem)) = line.split_once(" - ") else {
                return false;
            };
            let kind = filesystem.split_whitespace().next().unwrap_or("");
            if !["iso9660", "udf", "fuse.fuseiso"].contains(&kind) {
                return false;
            }
            let Some(mount) = fields.split_whitespace().nth(4) else {
                return false;
            };
            let mount = mount
                .replace("\\040", " ")
                .replace("\\011", "\t")
                .replace("\\012", "\n")
                .replace("\\134", "\\");
            source.starts_with(mount)
        })
    })
}
#[cfg(not(target_os = "linux"))]
fn mounted_disc(_: &Path) -> bool {
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn compact_locations_keep_short_paths_and_bound_long_unicode_paths() {
        let short = Path::new("invented").join("game");
        assert_eq!(compact_path(&short), display_path(&short));
        let path = format!("/invented/{}/game.iso", "é—".repeat(1000));
        let display = compact_path(Path::new(&path));
        assert!(display.chars().count() <= 80);
        assert!(display.starts_with(&display_text("/invented/")));
        assert!(display.ends_with("game.iso"));
        assert!(display.contains('…'));
    }
    /// The strings are handled as text, so these cases run on every OS.
    #[test]
    fn windows_paths_lose_the_extended_prefix_and_use_one_separator_style() {
        for (given, shown) in [
            (r"\\?\D:\mt.iso", r"D:\mt.iso"),
            (
                r"\\?\C:\Users\invented\OpenMT2001/game-data",
                r"C:\Users\invented\OpenMT2001\game-data",
            ),
            (
                r"C:\Users\invented/AppData/Local\OpenMT2001/game-data",
                r"C:\Users\invented\AppData\Local\OpenMT2001\game-data",
            ),
            (
                r"\\?\UNC\server\share\games/mt.iso",
                r"\\server\share\games\mt.iso",
            ),
            (r"\\server/share/mt.iso", r"\\server\share\mt.iso"),
            (r"\\.\D:\mt.iso", r"D:\mt.iso"),
            ("D:/disc/mt.iso", r"D:\disc\mt.iso"),
            (r"D:\", r"D:\"),
            ("C:", "C:"),
        ] {
            assert_eq!(display_text(given), shown, "{given}");
            assert_eq!(display_path(Path::new(given)), shown, "{given}");
            assert_eq!(compact_path(Path::new(given)), shown, "{given}");
        }
    }
    #[test]
    fn unix_paths_keep_their_slashes_and_any_backslash_in_a_name() {
        assert_eq!(
            display_text("/home/invented/game"),
            if cfg!(windows) {
                r"\home\invented\game"
            } else {
                "/home/invented/game"
            }
        );
        if !cfg!(windows) {
            assert_eq!(display_text(r"/home/a\b/game"), r"/home/a\b/game");
            assert_eq!(display_text("relative/a:b"), "relative/a:b");
            assert_eq!(display_text("//host/share"), "//host/share");
        }
    }
    #[test]
    fn a_long_windows_path_is_shortened_after_the_prefix_is_removed() {
        let given = format!(r"\\?\D:\{}game.iso", "folder\\".repeat(30));
        let shown = compact_path(Path::new(&given));
        assert!(shown.starts_with(r"D:\folder\"), "{shown}");
        assert!(shown.ends_with(r"\game.iso"), "{shown}");
        assert!(shown.chars().count() <= 80 && shown.contains('…'));
        assert!(!shown.contains('?') && !shown.contains('/'));
    }
    #[test]
    fn known_language_codes_have_readable_engine_names_and_unknown_codes_are_kept() {
        for code in super::super::languages() {
            assert_ne!(language_name(code), code);
        }
        assert_eq!(language_name("HOL"), "Dutch");
        assert_eq!(language_name("gb"), "English (UK)");
        assert_eq!(language_name("usa"), "English (US)");
        assert_eq!(language_name("invented-region"), "invented-region");
        // The other names an edition may give its folders.
        for (name, shown) in [
            ("English", "English"),
            ("uk", "English (UK)"),
            ("Deutsch", "German"),
            ("nederlands", "Dutch"),
            ("FR", "French"),
            ("Español", "Spanish"),
        ] {
            assert_eq!(language_name(name), shown, "{name}");
        }
    }
    /// Every report shape the dialog can show: a disc image of each known
    /// version with and without the user's patch, an unrecognized copy, and
    /// the same with very long, deeply nested locations.
    pub(crate) fn sample_reports() -> Vec<(String, SetupReport)> {
        let segment = "a-directory-name-longer-than-sixty-characters-for-this-test-x";
        let deep = format!("/home/invented-player/{segment}/{segment}/{segment}/{segment}");
        let mut reports = Vec::new();
        for (version, effective, patch) in [
            ("1.0", "1.0", false),
            ("1.0", "1.4", true),
            ("1.2", "1.2", true),
            ("1.2", "1.4", true),
            ("1.3", "1.3", true),
            ("1.4", "1.4", true),
            ("unrecognized", "unrecognized", false),
        ] {
            for long in [false, true] {
                let folder = if long {
                    deep.as_str()
                } else {
                    "/home/invented"
                };
                let mut findings = Vec::new();
                if patch {
                    findings.push(format!(
                        "Patch: '{}', verified in a private copy.",
                        compact_path(&Path::new(folder).join("patch-installer.exe"))
                    ));
                }
                findings.push("Unlike 1.4 or missing: 99 script files, 3 map/language files. Some fixes, text or map changes may be absent.".into());
                reports.push((
                    format!("{version} -> {effective}, patch {patch}, long paths {long}"),
                    SetupReport {
                        revision: 1,
                        source: SourceSpec {
                            path: Path::new(folder).join("GAME_DISC.iso"),
                            kind: "ISO disc image".into(),
                            version: version.into(),
                            executable_sha256: String::new(),
                            locale: "usa".into(),
                        },
                        effective_version: effective.into(),
                        effective_executable_sha256: String::new(),
                        paths: GamePaths::default(),
                        patch_applied: patch,
                        findings,
                    },
                ));
            }
        }
        reports
    }
    /// A copy folder with the board folders of every language and the given
    /// language folder, for reports that follow the copy's language.
    pub(crate) fn copy_in_language(root: &Path, language: &str) -> GamePaths {
        let assets = root.join(format!("copy-{language}"));
        for board in [
            "dan", "f", "fin", "gb", "ger", "hol", "nor", "spa_bar", "spa_mad", "swe", "usa",
        ] {
            let directory = assets.join("Standard/fonts/board").join(board);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join("tycoon.bin"), b"x").unwrap();
        }
        let language = assets.join("language").join(language);
        std::fs::create_dir_all(&language).unwrap();
        GamePaths {
            assets,
            language,
            ..GamePaths::default()
        }
    }
    /// Every sample report, as if its copy were in the given language.
    pub(crate) fn sample_reports_in(root: &Path, language: &str) -> Vec<(String, SetupReport)> {
        let paths = copy_in_language(root, language);
        sample_reports()
            .into_iter()
            .map(|(name, mut report)| {
                report.source.locale = language.into();
                report.paths = paths.clone();
                (format!("{name}, language {language}"), report)
            })
            .collect()
    }
    /// Lines a text takes when wrapped greedily at `columns` characters; an
    /// empty line counts as one. Words longer than a line are split.
    pub(crate) fn wrapped_lines(text: &str, columns: usize) -> usize {
        text.split('\n')
            .map(|paragraph| {
                let (mut lines, mut used) = (1, 0);
                for word in paragraph.split_whitespace() {
                    let mut length = word.chars().count();
                    if used > 0 && used + 1 + length <= columns {
                        used += 1 + length;
                        continue;
                    }
                    if used > 0 {
                        lines += 1;
                    }
                    while length > columns {
                        lines += 1;
                        length -= columns;
                    }
                    used = length;
                }
                lines
            })
            .sum()
    }
    #[test]
    fn wrapping_model_counts_words_blank_lines_and_long_words() {
        assert_eq!(wrapped_lines("", 10), 1);
        assert_eq!(wrapped_lines("one two three", 10), 2);
        assert_eq!(wrapped_lines("a\n\nb", 10), 3);
        assert_eq!(wrapped_lines(&"x".repeat(25), 10), 3);
    }
    /// zenity 4.2.1 on 1024x768 and 1366x768 displays wraps the report at 28
    /// characters in its 310 pixel dialog (the model counts the same 10 and 11
    /// lines as the measured dialogs); the model uses 26 for margin. Measured:
    /// 11 text lines gave a 516 pixel dialog, 318 pixels of title, margins and
    /// three buttons plus 18 per line. 14 lines is about 570 pixels, leaving
    /// 190 for a window manager title bar and a panel on a 768 pixel screen.
    pub(crate) const MAX_REPORT_LINES: usize = 14;
    pub(crate) const REPORT_COLUMNS: usize = 26;
    #[test]
    fn the_short_report_stays_a_few_lines_for_every_version_patch_and_path_length() {
        for (name, report) in sample_reports() {
            let text = report.description();
            let lines = wrapped_lines(&text, REPORT_COLUMNS);
            assert!(lines <= MAX_REPORT_LINES, "{name}: {lines} lines:\n{text}");
            assert!(
                !text.contains("home/invented"),
                "{name}: no paths in the short text"
            );
            assert!(text.contains("Save setup and start?"), "{name}");
        }
    }
    #[test]
    fn the_long_text_moves_to_details_and_keeps_every_finding() {
        for (name, report) in sample_reports() {
            let details = report.details();
            for finding in &report.findings {
                assert!(details.contains(finding), "{name}");
            }
            assert!(
                details.contains("rules") || details.contains("Rules"),
                "{name}"
            );
            assert!(details.contains("GAME_DISC.iso"), "{name}");
            assert!(!report.description().contains("Rules"), "{name}");
        }
    }
    #[test]
    fn the_short_text_says_what_will_be_used_and_whether_a_patch_applies() {
        let reports = sample_reports();
        let text = |name: &str| {
            reports
                .iter()
                .find(|(n, _)| n.starts_with(name))
                .unwrap()
                .1
                .description()
        };
        assert!(text("1.0 -> 1.0").contains("Playing: v1.0\n"));
        assert!(text("1.2 -> 1.4").contains("Playing: v1.4 (with your patch)"));
        assert!(text("unrecognized").contains("this copy as-is"));
        assert!(text("1.3 -> 1.3").contains("Source: ISO disc image (v1.3, English (US))"));
    }
    #[test]
    fn the_report_names_the_board_that_matches_the_copys_language() {
        let scratch = crate::fixtures::ScratchDirectory::new("SETUP_REPORT_BOARD");
        for (language, name) in [
            ("dan", "Danish"),
            ("f", "French"),
            ("fin", "Finnish"),
            ("gb", "English (UK)"),
            ("ger", "German"),
            ("hol", "Dutch"),
            ("nor", "Norwegian"),
            ("spa", "Spanish"),
            ("swe", "Swedish"),
        ] {
            for (case, report) in sample_reports_in(&scratch.0, language) {
                // A recorded installer board (Windows) decides instead.
                if crate::board_style::registered_default_board().is_some() {
                    continue;
                }
                let line = format!("Board: {name}");
                assert_eq!(
                    report.board_line().as_deref(),
                    Some(line.as_str()),
                    "{case}"
                );
                assert!(report.description().contains(&line), "{case}");
                // The details give the reason and where to change it.
                let details = report.details();
                assert!(
                    details.contains(&format!("Board: {name} (matches your game language")),
                    "{case}"
                );
                assert!(details.contains("Settings > Board"), "{case}");
                // One line of the story, placed with the other facts.
                let text = report.description();
                assert!(text.find("Playing:") < text.find(&line), "{case}");
                assert!(text.find(&line) < text.find("Save setup"), "{case}");
                assert!(
                    !text.contains("spa_mad") && !text.contains("ger/"),
                    "{case}"
                );
            }
        }
    }
    #[test]
    fn the_report_stays_silent_when_the_standard_board_or_no_board_applies() {
        let scratch = crate::fixtures::ScratchDirectory::new("SETUP_REPORT_NO_BOARD");
        // The standard board is what everyone had before; Italian has no board.
        for language in ["usa", "ita", "invented-region"] {
            for (case, report) in sample_reports_in(&scratch.0, language) {
                assert_eq!(report.board_line(), None, "{case}");
                assert!(!report.description().contains("Board:"), "{case}");
                assert!(!report.details().contains("Board:"), "{case}");
            }
        }
        // A copy without the language's board folder keeps the standard board.
        let mut report = sample_reports_in(&scratch.0, "ger").remove(0).1;
        std::fs::remove_file(
            report
                .paths
                .assets
                .join("Standard/fonts/board/ger/tycoon.bin"),
        )
        .unwrap();
        assert_eq!(report.board_line(), None);
        // The default copy of the samples has no board folders at all.
        report.paths = GamePaths::default();
        assert_eq!(report.board_line(), None);
    }
    #[test]
    fn the_short_report_with_a_board_line_stays_within_the_dialog() {
        let scratch = crate::fixtures::ScratchDirectory::new("SETUP_REPORT_BOARD_LINES");
        // The longest language names, with the worst findings.
        for language in ["gb", "ger", "spa"] {
            for (name, mut report) in sample_reports_in(&scratch.0, language) {
                report.findings.push(super::super::content::optional_note(&[
                    "Standard/infogrames.mpg".into(),
                ]));
                let text = report.description();
                let lines = wrapped_lines(&text, REPORT_COLUMNS);
                assert!(lines <= MAX_REPORT_LINES, "{name}: {lines} lines:\n{text}");
            }
        }
    }
    #[test]
    fn a_recognised_version_gets_one_calm_line_and_an_unrecognised_one_keeps_the_warning() {
        for (name, report) in sample_reports() {
            let details = report.details();
            if report.effective_version == "unrecognized" {
                assert!(details.contains("Unrecognized version"), "{name}");
                assert!(details.contains("some features may not work"), "{name}");
                assert!(!details.contains("Rules follow"), "{name}");
            } else {
                let calm = format!(
                    "Version {}. Rules follow version 1.4 for all copies.",
                    report.effective_version
                );
                assert!(details.ends_with(&calm), "{name}\n{details}");
                assert!(!details.contains("not work"), "{name}");
                assert!(!details.contains("Unrecognized"), "{name}");
            }
        }
    }
    #[test]
    fn the_details_of_a_report_without_the_difference_finding_stay_calm() {
        // What setup builds for a recognised copy whose scripts differ from 1.4:
        // no "Unlike 1.4" finding at all.
        for version in ["1.0", "1.2", "1.3", "1.4"] {
            let mut report = sample_reports().remove(0).1;
            report.source.version = version.into();
            report.effective_version = version.into();
            report.patch_applied = false;
            report.findings.clear();
            let details = report.details();
            assert!(!details.contains("Unlike 1.4"), "{version}");
            assert!(!details.contains("may be absent"), "{version}");
            assert!(
                details.contains(&format!("Version {version}.")),
                "{version}"
            );
            // The details dialog scrolls, but stays short.
            assert!(wrapped_lines(&details, 40) <= 14, "{version}\n{details}");
        }
    }
}

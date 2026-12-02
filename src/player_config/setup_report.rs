//! Source provenance and the single setup result. Pack validation can append
//! named-item findings here before the caller commits the prepared paths.
use super::{GamePaths, discovery};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Dialogs show a compact location; metadata retains the complete path.
pub fn compact_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace(['\n', '\r', '\t'], " ");
    if text.chars().count() <= 80 {
        return text;
    }
    let first: String = text.chars().take(28).collect();
    let mut last: Vec<_> = text.chars().rev().take(47).collect();
    last.reverse();
    format!("{first}…{}", last.into_iter().collect::<String>())
}

/// Engine-authored labels for the directory codes understood by discovery.
pub fn language_name(code: &str) -> &str {
    match code.to_ascii_lowercase().as_str() {
        "dan" => "Danish",
        "f" => "French",
        "fin" => "Finnish",
        "gb" => "English (UK)",
        "ger" => "German",
        "hol" => "Dutch",
        "ita" => "Italian",
        "nor" => "Norwegian",
        "spa" => "Spanish",
        "swe" => "Swedish",
        "usa" => "English (US)",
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
            path: if installed { &paths.assets } else { source }
                .canonicalize()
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
    pub fn description(&self) -> String {
        format!(
            "Found: {}; version: {}; {}.\nFiles: '{}'\nOriginal files stay unchanged.",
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
    /// Only engine-authored findings belong here, never recovered payloads.
    pub findings: Vec<String>,
}
impl SetupReport {
    pub fn inspect(source: SourceSpec, paths: &GamePaths) -> Result<Self, String> {
        paths.validate()?;
        let hash = discovery::digest(&paths.executable)?;
        Ok(Self {
            revision: 1,
            source,
            effective_version: discovery::executable_version(&hash).into(),
            effective_executable_sha256: hash,
            paths: paths.clone(),
            findings: Vec::new(),
        })
    }
    /// The final question. The system dialog that shows it cannot scroll, so
    /// it must stay short enough for its buttons to remain on screen.
    pub fn description(&self) -> String {
        let mut lines = vec![self.source.description()];
        if self.effective_version != self.source.version {
            lines.push(format!("Version to be used: {}.", self.effective_version));
        }
        lines.extend(self.findings.iter().cloned());
        if self.effective_version == "unrecognized" {
            lines.push("This copy is unverified. Recognized versions: 1.0, 1.2, 1.3, 1.4.".into());
        }
        lines.push(
            "Rules target version 1.4 for every copy; some features may be unavailable.".into(),
        );
        lines.push("Save setup and start? Cancel keeps your previous setup.".into());
        lines.join("\n\n")
    }
}

#[cfg(target_os = "linux")]
fn mounted_disc(source: &Path) -> bool {
    std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|text| {
        let Ok(source) = source.canonicalize() else {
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
mod tests {
    use super::*;

    #[test]
    fn compact_locations_keep_short_paths_and_bound_long_unicode_paths() {
        assert_eq!(compact_path(Path::new("invented/game")), "invented/game");
        let path = format!("/invented/{}/game.iso", "é—".repeat(1000));
        let display = compact_path(Path::new(&path));
        assert!(display.chars().count() <= 80);
        assert!(display.starts_with("/invented/"));
        assert!(display.ends_with("/game.iso"));
        assert!(display.contains('…'));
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
    }
    #[test]
    fn the_longest_report_still_fits_a_768_line_screen() {
        // A patched disc image with every kind of finding and long paths.
        let folder = "C:\\Users\\A Player Name\\Downloads\\Old Games";
        let report = SetupReport {
            revision: 1,
            source: SourceSpec {
                path: format!("{folder}\\GAME_DISC.iso").into(),
                kind: "ISO disc image".into(),
                version: "unrecognized".into(),
                executable_sha256: String::new(),
                locale: "usa".into(),
            },
            effective_version: "1.2".into(),
            effective_executable_sha256: String::new(),
            paths: GamePaths::default(),
            findings: vec![
                format!("Patch: '{folder}\\patch.exe', verified in a private copy."),
                "Unlike 1.4 or missing: 99 script files, 3 map/language files. Some fixes, text or map changes may be absent.".into(),
            ],
        };
        // The Linux dialog wraps near 40 columns at about 18 pixels a line and
        // adds about 200 pixels of title, margins and buttons.
        let lines: usize = report
            .description()
            .lines()
            .map(|line| line.len().div_ceil(40).max(1))
            .sum();
        assert!(lines * 18 + 200 <= 740, "{lines} wrapped lines");
    }
}

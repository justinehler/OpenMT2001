//! Source provenance and the single setup result. Pack validation can append
//! named-item findings here before the caller commits the prepared paths.
use super::{GamePaths, discovery};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
            path: source.canonicalize().map_err(|e| e.to_string())?,
            kind: if installed {
                "Installed folder"
            } else if source.is_file() {
                "ISO disc image"
            } else {
                "Disc folder / mounted disc"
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
            "Found: {}; version: {}; language: {}.\nSource: '{}'\nYour files stay unchanged. No installer will run.",
            self.kind,
            self.version,
            self.locale,
            self.path.display()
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
    pub fn description(&self) -> String {
        let mut lines = vec![
            self.source.description(),
            format!(
                "Effective executable version: {}. Selected runtime files passed setup validation.",
                self.effective_version
            ),
        ];
        lines.extend(self.findings.iter().cloned());
        lines.push("Rules target version 1.4 for every copy. City and feature availability depends on the data found in your files.".into());
        lines.push("Save setup and start? Cancel keeps your previous setup.".into());
        lines.join("\n\n")
    }
}

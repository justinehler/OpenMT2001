//! Per-user launcher configuration, independent of engine.ini and game data.
//!
//! `config.json` is UTF-8 JSON: `{"version":1,"game":{...}}`. The optional
//! `game` object stores five absolute paths (assets, scene_root, executable,
//! intro_map, language). Unknown top-level sections survive load/save; future
//! settings can use `extensions` without changing version 1. A new incompatible
//! format must increment `version`; older readers refuse to overwrite it.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub mod content;
pub mod disc;
mod discovery;
mod language;
pub mod nearby;
pub mod patch_overlay;
pub mod plain_error;
pub mod problem;
pub mod setup_report;
mod staging;
pub(crate) mod validation;
pub use discovery::{
    VersionNotice, discover, languages, loading_image, shows_warning, version_notice,
};
pub use validation::validate_profile_textures;
#[cfg(feature = "native")]
mod asset_view;
#[cfg(feature = "native")]
mod locate;
#[cfg(feature = "native")]
pub mod native;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamePaths {
    pub assets: PathBuf,
    pub scene_root: PathBuf,
    pub executable: PathBuf,
    pub intro_map: PathBuf,
    pub language: PathBuf,
}

impl Default for GamePaths {
    fn default() -> Self {
        Self {
            assets: "assets".into(),
            scene_root: "max".into(),
            executable: "mc.exe".into(),
            intro_map: "scripts/MAPS/intromap.lua".into(),
            language: "language/usa".into(),
        }
    }
}
impl GamePaths {
    pub fn absolute(&self) -> Result<Self, String> {
        let absolute =
            |path: &Path| std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()));
        Ok(Self {
            assets: absolute(&self.assets)?,
            scene_root: absolute(&self.scene_root)?,
            executable: absolute(&self.executable)?,
            intro_map: absolute(&self.intro_map)?,
            language: absolute(&self.language)?,
        })
    }
    /// Checks required files, never executes mc.exe. Version metadata is advisory;
    /// use `version_notice` to explain older/unrecognized builds.
    pub fn validate(&self) -> Result<(), String> {
        discovery::validate(self)
            .and_then(|()| validation::validate(self))
            .map_err(|message| {
                let version = discovery::digest(&self.executable)
                    .map(|hash| discovery::executable_version(&hash))
                    .unwrap_or("could not be read");
                format!(
                    "{message}\nGame version: {version}. {}",
                    discovery::VERSION_GUIDANCE
                )
            })
    }
    /// An explicitly supplied flag wins over saved config; unmentioned flags
    /// retain saved values, or the original relative defaults when unsaved.
    pub fn set_path(&mut self, flag: &str, value: PathBuf) -> bool {
        match flag {
            "--assets" => self.assets = value,
            "--scene-root" => self.scene_root = value,
            "--executable" => self.executable = value,
            "--intro-map" => self.intro_map = value,
            "--language" => self.language = value,
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<GamePaths>,
    /// Reserved sections (for example `engine`) are preserved by path setup.
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            game: None,
            extensions: BTreeMap::new(),
        }
    }
}
impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }
    /// Startup may recover malformed engine metadata, but only after preserving
    /// it under a unique timestamped backup directory beside the original.
    /// Other I/O errors and future schemas still refuse without moving anything.
    #[cfg(feature = "native")]
    fn load_for_startup(path: &Path, notice: impl FnMut(&str)) -> Result<Self, String> {
        Self::load_for_startup_inner(path, notice, false, |game| game.validate().map(Some))?
            .map(|(config, _)| config)
            .ok_or_else(|| "Setup file check was cancelled".into())
    }
    #[cfg(feature = "native")]
    fn load_for_setup(path: &Path, notice: impl FnMut(&str)) -> Result<Self, String> {
        Self::load_for_setup_with_recovery(path, notice, |game| game.validate().map(Some))?
            .map(|(config, _)| config)
            .ok_or_else(|| "Setup file check was cancelled".into())
    }
    #[cfg(feature = "native")]
    fn load_for_setup_with_recovery(
        path: &Path,
        notice: impl FnMut(&str),
        check: impl FnMut(&GamePaths) -> Result<Option<()>, String>,
    ) -> Result<Option<(Self, bool)>, String> {
        Self::load_for_startup_inner(path, notice, true, check)
    }
    #[cfg(feature = "native")]
    fn load_for_startup_inner(
        path: &Path,
        mut notice: impl FnMut(&str),
        repair_sources: bool,
        mut check: impl FnMut(&GamePaths) -> Result<Option<()>, String>,
    ) -> Result<Option<(Self, bool)>, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Some((Self::default(), false)));
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(config) => {
                let mut config = config
                    .validate_version()
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                // Path flags can repair individual saved paths. Only source
                // setup may discard paths in memory and reopen source selection.
                if !repair_sources {
                    return Ok(Some((config, false)));
                }
                let failed_launch = fs::read(repair_marker(path))
                    .ok()
                    .is_some_and(|marker| marker == config_fingerprint(&bytes));
                let invalid = match config.game.as_ref().map(&mut check) {
                    Some(Ok(None)) => return Ok(None),
                    Some(Err(error)) => Some(error),
                    _ => None,
                };
                let invalid_metadata = config
                    .extensions
                    .get("acknowledged_inputs")
                    .is_some_and(|value| !value.is_array());
                let mut recovered = false;
                if let Some(error) = invalid.or_else(|| invalid_metadata.then(|| "OpenMT2001 found damaged saved input acknowledgements.".into())).or_else(|| failed_launch.then(|| "OpenMT2001 could not load the previously selected game files. Re-copy the named file from your complete original game, or choose another source.".into()))
                {
                    let backup = Self::preserve_source_config(path, &bytes)?;
                    notice(&format!(
                        "{error}\n\nOpenMT2001 will open setup again. Your previous settings are kept at '{}'; cancelling setup leaves the current settings unchanged.",
                        backup.display()
                    ));
                    config.game = None;
                    recovered = true;
                    if invalid_metadata { config.extensions.remove("acknowledged_inputs"); }
                }
                Ok(Some((config, recovered)))
            }
            Err(error) => {
                let failure = format!("{}: Invalid configuration: {error}", path.display());
                let preserve = || -> Result<PathBuf, Box<dyn std::error::Error>> {
                    let parent = path
                        .parent()
                        .ok_or("Configuration has no parent directory")?;
                    crate::durable_write::source_paths::check(path)?;
                    crate::durable_write::sync_directory(parent)?;
                    if !fs::symlink_metadata(path)?.file_type().is_file() {
                        return Err("Configuration recovery requires a regular file".into());
                    }
                    // Flush the bytes being preserved, as well as both renamed
                    // directory entries. Windows needs write access to flush.
                    fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(path)?
                        .sync_all()?;
                    let filename = path.file_name().ok_or("Configuration has no filename")?;
                    let timestamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)?
                        .as_millis();
                    let prefix = format!("{}.corrupt-{timestamp}-", filename.to_string_lossy());
                    // Reserve a private directory, so rename never overwrites an
                    // earlier backup, even on repeated or concurrent recoveries.
                    let directory = tempfile::Builder::new()
                        .prefix(&prefix)
                        .tempdir_in(parent)?;
                    crate::durable_write::sync_directory(directory.path())?;
                    let backup = directory.path().join(filename);
                    fs::rename(path, &backup)?;
                    // Retain the backup before any fallible post-rename work;
                    // RAII cleanup must never remove the preserved bytes.
                    let directory = directory.keep();
                    crate::durable_write::sync_directory(&directory)?;
                    crate::durable_write::sync_directory(parent)?;
                    Ok(backup)
                };
                let backup = preserve().map_err(|error| {
                    format!("{failure}. Could not preserve the damaged configuration: {error}")
                })?;
                notice(&format!(
                    "{failure}. Preserved the damaged configuration at '{}'. Using default settings; setup can select your game source again.",
                    backup.display()
                ));
                Ok(Some((Self::default(), false)))
            }
        }
    }
    /// Copy rather than move: cancelling repair must leave the previous setup.
    #[cfg(feature = "native")]
    fn preserve_source_config(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
        let preserve = || -> Result<PathBuf, Box<dyn std::error::Error>> {
            let directory = tempfile::Builder::new()
                .prefix("config.invalid-source-")
                .tempdir_in(path.parent().ok_or("Configuration parent missing")?)?;
            let backup = directory
                .path()
                .join(path.file_name().ok_or("Configuration filename missing")?);
            crate::durable_write::write(&backup, bytes)?;
            let _ = directory.keep();
            Ok(backup)
        };
        preserve().map_err(|error| format!(
            "OpenMT2001 could not keep a backup of your settings at '{}': {error}. Free some disk space and check that your user settings folder is writable, then try setup again. Your settings have not been removed.", path.display()
        ))
    }
    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Self =
            serde_json::from_str(text).map_err(|e| format!("Invalid configuration: {e}"))?;
        config.validate_version()
    }
    fn validate_version(self) -> Result<Self, String> {
        if self.version != 1 {
            return Err(format!(
                "Unsupported configuration version {} (expected 1)",
                self.version
            ));
        }
        Ok(self)
    }
    /// Keep original sources read-only while allowing setup to rebuild its
    /// own asset-view wrapper at the derived path beside this config file.
    pub fn protect_game_paths(&self, game: &GamePaths, config_file: &Path) -> Result<(), String> {
        let mut backing = Vec::new();
        for (section, field) in [
            ("setup_source", "path"),
            ("disc_import", "assets"),
            ("patch_overlay", "assets"),
            ("patch_overlay", "source"),
        ] {
            if let Some(path) = self
                .extensions
                .get(section)
                .and_then(|s| s.get(field))
                .and_then(|p| p.as_str())
            {
                backing.push(PathBuf::from(path));
            }
        }
        crate::durable_write::source_paths::protect_game_at(game, Some(config_file), &backing)
            .map_err(|e| e.to_string())
    }
    pub fn protect_sources(&self, config_file: &Path) -> Result<(), String> {
        if let Some(game) = &self.game {
            self.protect_game_paths(game, config_file)?;
        }
        if let Some(source) = self
            .extensions
            .get("setup_source")
            .and_then(|s| s.get("path"))
            .and_then(|p| p.as_str())
            && Path::new(source).exists()
        {
            crate::durable_write::source_paths::protect(&[source.into()])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    /// Same-directory temporary file and atomic replacement, including Windows.
    /// Failures before publication leave the previous config intact. A later
    /// directory-sync error reports that durability could not be confirmed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if self.version != 1 {
            return Err("Refusing to overwrite an unsupported configuration version".into());
        }
        let write = || -> Result<(), Box<dyn std::error::Error>> {
            if let Some(game) = &self.game {
                crate::durable_write::source_paths::check_game(path, game)?;
            }
            if let Some(source) = self
                .extensions
                .get("setup_source")
                .and_then(|s| s.get("path"))
                .and_then(|p| p.as_str())
            {
                crate::durable_write::source_paths::check_source(path, Path::new(source))?;
            }
            let mut bytes = serde_json::to_vec_pretty(self)?;
            bytes.push(b'\n');
            crate::durable_write::write(path, &bytes)?;
            // A successful setup supersedes an earlier launch-failure marker.
            // Failure to remove optional metadata must not undo published paths.
            if repair_marker(path).is_file() {
                let _ = crate::durable_write::remove(&repair_marker(path));
            }
            Ok(())
        };
        write().map_err(|error| {
            if error.downcast_ref::<std::io::Error>().is_some_and(crate::durable_write::publication_occurred) {
                format!("OpenMT2001 saved new settings at '{}', but could not confirm that the disk finished saving them: {error}. Your game files are kept. Close and reopen OpenMT2001 to try this setup; check free disk space and write permissions.", path.display())
            } else {
                format!("OpenMT2001 could not save settings at '{}': {error}. Free some disk space and check that your user settings folder is writable, then try setup again.", path.display())
            }
        })
    }
}

fn repair_marker(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".repair");
    path.with_file_name(name)
}
fn config_fingerprint(bytes: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).to_vec()
}
/// A downstream asset failure requests source selection on the next desktop
/// launch. The marker is tied to these exact settings; the settings stay intact.
pub fn request_source_repair(path: &Path) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read settings for recovery: {e}"))?;
    crate::durable_write::write(&repair_marker(path), &config_fingerprint(&bytes))
        .map_err(|e| format!("Cannot save the setup recovery request: {e}"))
}

/// Uses each OS's per-user config location, never the game/install directory.
pub fn config_path() -> Result<PathBuf, String> {
    config_path_for(std::env::consts::OS, |name| {
        std::env::var_os(name).map(PathBuf::from)
    })
}
fn config_path_for(os: &str, env: impl Fn(&str) -> Option<PathBuf>) -> Result<PathBuf, String> {
    let home = || env("HOME").filter(|p| p.is_absolute());
    let root = match os {
        "windows" => env("APPDATA").filter(|p| p.is_absolute()),
        "macos" => home().map(|p| p.join("Library/Application Support")),
        _ => env("XDG_CONFIG_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|p| p.join(".config"))),
    }
    .ok_or("Could not locate the per-user configuration directory")?;
    Ok(root.join("OpenMT2001/config.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extension_sections_survive_setup_path_save_and_atomic_replacement() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        let mut config =
            Config::parse(r#"{"version":1,"engine":{"future_setting":[1,true,"hello"]}}"#).unwrap();
        config.game = Some(GamePaths::default().absolute().unwrap());
        config.save(&path).unwrap();
        let mut loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.extensions, config.extensions);
        assert_eq!(loaded.game, config.game);
        loaded.game.as_mut().unwrap().assets = temp.path().join("another game");
        loaded.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap().game, loaded.game);
        assert_eq!(
            fs::read_dir(temp.path())
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                .count(),
            1
        );
    }
    #[test]
    fn missing_file_is_first_run_but_bad_and_future_files_are_not_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        assert!(Config::load(&path).unwrap().game.is_none());
        for text in ["not json", r#"{"version":2,"engine":{"new":true}}"#] {
            fs::write(&path, text).unwrap();
            assert!(Config::load(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        let future = Config {
            version: 2,
            ..Config::default()
        };
        assert!(future.save(&path).is_err());
    }
    #[test]
    fn flags_override_only_their_saved_paths_and_keep_relative_defaults() {
        let mut paths = GamePaths::default();
        let original = paths.clone();
        assert!(paths.set_path("--assets", "new assets".into()));
        assert_eq!(paths.assets, Path::new("new assets"));
        assert_eq!(paths.language, original.language);
        assert!(!paths.set_path("--ffmpeg", "decoder".into()));
        assert_eq!(paths.executable, Path::new("mc.exe"));
    }
    #[test]
    fn per_os_locations_and_relative_xdg_fallback() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let env = |name: &str| match name {
            "HOME" => Some(root.join("home")),
            "APPDATA" => Some(root.join("roaming")),
            "XDG_CONFIG_HOME" => Some(root.join("xdg")),
            _ => None,
        };
        assert_eq!(
            config_path_for("linux", env).unwrap(),
            root.join("xdg/OpenMT2001/config.json")
        );
        assert_eq!(
            config_path_for("macos", env).unwrap(),
            root.join("home/Library/Application Support/OpenMT2001/config.json")
        );
        assert_eq!(
            config_path_for("windows", env).unwrap(),
            root.join("roaming/OpenMT2001/config.json")
        );
        let relative = |name: &str| {
            if name == "HOME" {
                Some(root.into())
            } else {
                Some("relative".into())
            }
        };
        assert_eq!(
            config_path_for("linux", relative).unwrap(),
            root.join(".config/OpenMT2001/config.json")
        );
        assert!(config_path_for("windows", |_| None).is_err());
    }
}

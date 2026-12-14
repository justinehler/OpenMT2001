//! Read-only disc setup. Planning writes nothing; extraction uses a fresh private
//! staging directory on every attempt. Only verified data can enter config.
use super::nearby::{self, Nearby};
use super::problem::{self, Cause, Problem};
use super::{Config, GamePaths};
use crate::content_path::ContentPath as _;
use crate::installshield::{Cabinet, Selection, Source};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, SeekFrom, Write},
    path::{Path, PathBuf},
};
mod media;
#[cfg(feature = "native")]
pub mod progress;
use media::{CabinetSource, Media, join};
#[cfg(test)]
pub(super) mod tests;

const MAX_BYTES: u64 = 32 << 30;
const GROUPS: &[&str] = &["Standard", "US", "EURO1", "EURO2", "parameters", "scripts"];

pub(super) fn display_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", bytes as f64 / (1024. * 1024. * 1024.))
    } else {
        format!("{:.1} MB", bytes as f64 / (1024. * 1024.))
    }
}

pub enum Detected {
    Installed(GamePaths),
    Disc(Box<DiscPlan>),
}
/// Detects one folder (mounted media, copied disc or installed game) or ISO.
/// No source file is ever opened for writing or launched. A rejection is
/// already in plain words; the technical text rides beside it.
pub fn detect(path: &Path) -> Result<Detected, Problem> {
    let folder_error = if path.is_dir() {
        match super::discover(path, None) {
            Ok(paths) => return installed(path, paths),
            Err(error) => Some(error),
        }
    } else {
        None
    };
    match DiscPlan::open(path) {
        Ok(plan) => Ok(Detected::Disc(Box::new(plan))),
        Err(error) => {
            let technical = format!(
                "Cannot read game files from '{}'. Folder check: {}. Disc/image check: {error}.",
                super::setup_report::display_path(path),
                folder_error.as_deref().unwrap_or("not a folder")
            );
            let mut cause = problem::classify(&error);
            // A folder of installer or patch pieces fails the disc check too,
            // but that check says only "no disc here".
            if cause == Cause::NoGame
                && folder_error
                    .as_deref()
                    .is_some_and(|text| text.contains("installer or patch pieces"))
            {
                cause = Cause::InstallerPieces;
            }
            Err(problem::explain(path, &cause, technical))
        }
    }
}
/// An installed folder passes only when everything the engine reads is there
/// (a patch may still add the language banks): the player is told before any
/// question about a patch, not after.
fn installed(picked: &Path, paths: GamePaths) -> Result<Detected, Problem> {
    let gaps = super::content::missing(&paths, true);
    match gaps.into_iter().find(|group| group.fatal) {
        None => Ok(Detected::Installed(paths)),
        Some(group) => {
            let technical = format!(
                "Installed folder '{}' is missing: {}",
                paths.assets.display(),
                group.files.join(", ")
            );
            // The original installer's Minimum setup type keeps the scene
            // archive on the disc: name that, not the three files (#1527).
            Err(if super::content::only_scene_files(&group.files) {
                problem::explain(
                    picked,
                    &Cause::MinimumInstall,
                    format!("{technical} (a Minimum install keeps its scene files on the disc)"),
                )
            } else {
                problem::explain_files(&group.files, technical)
            })
        }
    }
}

/// A rejected pick with what sits beside it: a message that names it, and the
/// one choice setup can safely offer instead.
pub struct Rejected {
    pub problem: Problem,
    pub offer: Option<PathBuf>,
}
/// `detect`, then a bounded look next to a rejected pick (#1429).
pub fn detect_with_hint(path: &Path) -> Result<Detected, Rejected> {
    detect(path).map_err(|problem| {
        let found = nearby::look(path, |candidate| detect(candidate).is_ok());
        match found {
            Some(found) => {
                let offer = match &found {
                    Nearby::Use { path, .. } => Some(path.clone()),
                    _ => None,
                };
                Rejected {
                    problem: nearby::explain(path, &found, problem.technical),
                    offer,
                }
            }
            None => Rejected {
                problem,
                offer: None,
            },
        }
    })
}

pub struct DiscPlan {
    cabinet: Cabinet<CabinetSource>,
    source: PathBuf,
    items: Vec<Item>,
    pub total_bytes: u64,
}
struct Item {
    path: PathBuf,
    bytes: u64,
    input: Input,
}
enum Input {
    Cabinet(usize),
    Loose(String),
}
#[derive(Clone, Debug)]
pub struct Progress {
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub path: PathBuf,
}
impl DiscPlan {
    pub fn open(path: &Path) -> io::Result<Self> {
        let media = Media::open(path)?;
        let mut roots = vec![String::new()];
        roots.extend(
            media
                .list("")?
                .into_iter()
                .filter(|e| e.directory && e.name.eq_ignore_ascii_case("Monopoly Tycoon"))
                .map(|e| e.name),
        );
        let root = roots
            .into_iter()
            .find(|root| {
                media.list(root).is_ok_and(|es| {
                    es.iter()
                        .any(|e| !e.directory && e.name.eq_ignore_ascii_case("data1.hdr"))
                })
            })
            .ok_or_else(|| invalid("Unknown or incomplete source: data1.hdr was not found"))?;
        let cabinet = Cabinet::open(CabinetSource {
            media,
            root: root.clone(),
        })?;
        let groups: Vec<_> = cabinet
            .file_groups()
            .iter()
            .filter(|g| GROUPS.contains(&g.name.as_str()))
            .map(|g| g.name.as_str())
            .collect();
        let plan = cabinet.plan(Selection::Groups(&groups))?;
        let mut items = Vec::new();
        for file in plan.files {
            items.push(Item {
                path: file.relative_path,
                bytes: cabinet.files()[file.index].expanded_bytes,
                input: Input::Cabinet(file.index),
            });
        }
        // Cabinet metadata lists these as external files; only the disc has them.
        let provider = &cabinet.source_ref().media;
        let max = provider.list(&join(&root, "max"))?;
        let mut entries_left = 100_000usize;
        let mut path_bytes_left = 16 * 1024 * 1024usize;
        let mut pending = vec![(join(&root, "max"), PathBuf::from("max"), max, 0)];
        while let Some((source, target, entries, depth)) = pending.pop() {
            if depth > 64 {
                return Err(invalid("Disc directory nesting limit exceeded"));
            }
            for entry in entries {
                entries_left = entries_left
                    .checked_sub(1)
                    .ok_or_else(|| invalid("Disc entry count limit exceeded"))?;
                path_bytes_left = path_bytes_left
                    .checked_sub(source.len() + target.as_os_str().len() + 2 * entry.name.len())
                    .ok_or_else(|| invalid("Disc path storage limit exceeded"))?;
                let input = join(&source, &entry.name);
                let name = canonical_scene_name(&entry.name);
                let output = target.join(name);
                if entry.directory {
                    pending.push((input.clone(), output, provider.list(&input)?, depth + 1));
                } else {
                    items.push(Item {
                        path: output,
                        bytes: entry.bytes,
                        input: Input::Loose(input),
                    });
                }
                if items.len() > 100_000 {
                    return Err(invalid("Disc file count limit exceeded"));
                }
            }
        }
        let mut executable = provider.open_file(&join(&root, "mc.exe"))?;
        let bytes = executable.seek(SeekFrom::End(0))?;
        drop(executable);
        items.push(Item {
            path: "mc.exe".into(),
            bytes,
            input: Input::Loose(join(&root, "mc.exe")),
        });
        let mut seen = HashSet::new();
        let mut total_bytes = 0u64;
        for item in &items {
            if !seen.insert(path_key(&item.path)) {
                return Err(invalid("Duplicate planned path"));
            }
            total_bytes = total_bytes
                .checked_add(item.bytes)
                .filter(|n| *n <= MAX_BYTES)
                .ok_or_else(|| invalid("Disc expanded size limit exceeded"))?;
        }
        for item in &items {
            if item
                .path
                .ancestors()
                .skip(1)
                .any(|p| seen.contains(&path_key(p)))
            {
                return Err(invalid("Disc file/directory collision"));
            }
        }
        // Required engine inputs are checked before allocating any data directory.
        // A disc must hold every file, including the ones an installed copy may
        // lack: a disc without them is cut short or damaged.
        let mut missing: Vec<String> = super::content::engine_content()
            .into_iter()
            .map(|item| item.path)
            .filter(|path| !seen.contains(&path.to_lowercase()))
            .collect();
        match language_path(&items) {
            Some(language) => missing.extend(
                super::content::language_content()
                    .iter()
                    .map(|(name, _)| *name)
                    .filter(|name| !seen.contains(&path_key(&language.join(name))))
                    .map(|name| format!("language/{name}")),
            ),
            None => missing.push("language/usa/tycoon.bin".into()),
        }
        if !missing.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                super::problem::MissingFiles(missing),
            ));
        }
        Ok(Self {
            cabinet,
            source: path.to_owned(),
            items,
            total_bytes,
        })
    }
    pub fn file_count(&self) -> usize {
        self.items.len()
    }
    /// The release of the disc's own executable ("1.0", "1.2", ...), read in
    /// place: nothing is copied. "unrecognized" when it is none of the originals.
    #[cfg(feature = "native")]
    pub fn release(&self) -> &'static str {
        let digest = self
            .items
            .iter()
            .find(|item| item.path == Path::new("mc.exe"))
            .and_then(|item| match &item.input {
                Input::Loose(name) => {
                    let mut source = self.cabinet.source_ref().media.open_file(name).ok()?;
                    let mut hash = Sha256::new();
                    let mut bytes = [0; 65536];
                    loop {
                        let n = source.read(&mut bytes).ok()?;
                        if n == 0 {
                            break;
                        }
                        hash.update(&bytes[..n]);
                    }
                    Some(format!("{:x}", hash.finalize()))
                }
                Input::Cabinet(_) => None,
            })
            .unwrap_or_default();
        super::discovery::executable_version(&digest)
    }
    /// The language folder name the disc's text comes from ("usa", "f", ...).
    #[cfg(feature = "native")]
    pub fn locale(&self) -> Option<String> {
        language_path(&self.items)?
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }
    pub fn description(&self, data: &Path) -> String {
        format!(
            "Setup will copy the game from {} ({} files, about {}) into a new folder in:\n{}\nYour original files stay unchanged.{}",
            // The file's own name says which disc; the folder it is in is not needed here.
            self.source.file_name().map_or_else(
                || super::setup_report::compact_path(&self.source),
                |name| name.to_string_lossy().into_owned()
            ),
            self.file_count(),
            display_size(self.total_bytes),
            super::setup_report::compact_path(data),
            if interrupted(data) {
                "\n\nA previous copy was interrupted. Setup will start again in a new folder; partial files will not be used. Old partial files still take disk space."
            } else {
                ""
            }
        )
    }
    /// `available` is injected for deterministic no-space tests; native setup
    /// passes `available_space`, querying the destination's real filesystem.
    pub fn extract(
        &self,
        data: &Path,
        available: impl FnOnce(&Path) -> io::Result<u64>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<StagedGame, String> {
        let run = || -> io::Result<StagedGame> {
            self.cabinet.source_ref().check_destination(data)?;
            let data = resolve_destination(data)?;
            let ancestor = existing_ancestor(&data)?;
            let free = available(&ancestor)?;
            if free < self.total_bytes {
                return Err(io::Error::other(format!(
                    "Not enough free disk space: need exactly {} bytes; {free} bytes available",
                    self.total_bytes
                )));
            }
            if !progress(Progress {
                completed_bytes: 0,
                total_bytes: self.total_bytes,
                path: PathBuf::new(),
            }) {
                return Err(cancelled());
            }
            fs::create_dir_all(&data)?;
            let directory = tempfile::Builder::new().prefix("disc-").tempdir_in(&data)?;
            fs::write(directory.path().join(".incomplete"), b"")?;
            fs::write(directory.path().join(super::staging::MANAGED_MARKER), b"")?;
            let mut completed = 0;
            for item in &self.items {
                let output = directory.path().content_join(&item.path);
                fs::create_dir_all(
                    output
                        .parent()
                        .ok_or_else(|| invalid("Missing output parent"))?,
                )?;
                let file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&output)?;
                let mut writer = ProgressWriter {
                    file,
                    completed: &mut completed,
                    total: self.total_bytes,
                    path: &item.path,
                    progress: &mut progress,
                    digest: Sha256::new(),
                };
                match &item.input {
                    Input::Cabinet(index) => self.cabinet.extract_file(*index, &mut writer)?,
                    Input::Loose(name) => {
                        let mut source = self.cabinet.source_ref().media.open_file(name)?;
                        if io::copy(&mut source.by_ref().take(item.bytes), &mut writer)?
                            != item.bytes
                        {
                            return Err(invalid("Source truncated during extraction"));
                        }
                        let mut byte = [0];
                        if source.read(&mut byte)? != 0 {
                            return Err(invalid("Source changed during extraction"));
                        }
                    }
                }
                writer.file.sync_all()?;
                let expected: [u8; 32] = writer.digest.finalize_reset().into();
                drop(writer);
                let actual = hash_cancellable(&output, || {
                    progress(Progress {
                        completed_bytes: completed,
                        total_bytes: self.total_bytes,
                        path: item.path.clone(),
                    })
                })?;
                if fs::metadata(&output)?.len() != item.bytes || actual != expected {
                    return Err(invalid("Extracted file verification failed"));
                }
            }
            if completed != self.total_bytes {
                return Err(invalid("Extracted size differs from plan"));
            }
            let paths = self.paths(directory.path())?;
            paths.validate().map_err(io::Error::other)?;
            if !progress(Progress {
                completed_bytes: completed,
                total_bytes: self.total_bytes,
                path: PathBuf::new(),
            }) {
                return Err(cancelled());
            }
            Ok(StagedGame {
                directory: directory.into(),
                paths,
            })
        };
        run().map_err(|e| format!("Disc extraction did not finish: {e}"))
    }
    fn paths(&self, root: &Path) -> io::Result<GamePaths> {
        Ok(GamePaths {
            assets: root.into(),
            scene_root: root.content_join("max"),
            executable: root.content_join("mc.exe"),
            intro_map: root.content_join("scripts/MAPS/intromap.lua"),
            language: root
                .content_join(language_path(&self.items).ok_or_else(|| invalid("No language"))?),
        })
    }
}

/// Owns unpublished files. Cancel, verification failure or config-save failure
/// removes them unless published settings already reference them. Previously
/// completed imports and original game files remain intact.
pub struct StagedGame {
    directory: super::staging::Directory,
    pub paths: GamePaths,
}
impl StagedGame {
    #[cfg(feature = "native")]
    pub(super) fn watch_publication(&mut self, file: &Path) {
        self.directory.watch_config(file);
    }
    #[cfg(feature = "native")]
    pub(super) fn retain(self) {
        let _ = fs::remove_file(self.directory.path().join(".incomplete"));
        let _ = self.directory.keep();
    }
    pub fn save(mut self, config: &mut Config, file: &Path) -> Result<GamePaths, String> {
        let mut updated = config.clone();
        updated.game = Some(self.paths.clone());
        updated.extensions.insert(
            "disc_import".into(),
            serde_json::json!({"assets": self.paths.assets}),
        );
        fs::remove_file(self.directory.path().join(".incomplete")).map_err(|e| e.to_string())?;
        self.directory.watch_config(file);
        updated.save(file)?;
        let paths = self.paths;
        let _ = self.directory.keep();
        *config = updated;
        Ok(paths)
    }
}
struct ProgressWriter<'a, F> {
    file: fs::File,
    completed: &'a mut u64,
    total: u64,
    path: &'a Path,
    progress: &'a mut F,
    digest: Sha256,
}
impl<F: FnMut(Progress) -> bool> Write for ProgressWriter<'_, F> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !(self.progress)(Progress {
            completed_bytes: *self.completed,
            total_bytes: self.total,
            path: self.path.into(),
        }) {
            return Err(cancelled());
        }
        let n = self.file.write(bytes)?;
        self.digest.update(&bytes[..n]);
        *self.completed += n as u64;
        if !(self.progress)(Progress {
            completed_bytes: *self.completed,
            total_bytes: self.total,
            path: self.path.into(),
        }) {
            return Err(cancelled());
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
fn language_path(items: &[Item]) -> Option<PathBuf> {
    let mut languages = super::languages().collect::<Vec<_>>();
    languages.sort_by_key(|locale| (*locale != "usa", *locale));
    languages
        .into_iter()
        .flat_map(|locale| {
            ["US", "EURO1", "EURO2"]
                .map(move |group| PathBuf::from(group).join("language").join(locale))
        })
        .find(|dir| {
            let bank = path_key(&dir.join("tycoon.bin"));
            items.iter().any(|i| path_key(&i.path) == bank)
        })
}
fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}
fn canonical_scene_name(name: &str) -> &str {
    [
        "archive.DIR",
        "archive.bin",
        "BuildEditorModels",
        "BuildFile.dat",
    ]
    .into_iter()
    .find(|n| n.eq_ignore_ascii_case(name))
    .unwrap_or(name)
}
pub fn data_directory() -> Result<PathBuf, String> {
    data_directory_for(std::env::consts::OS, |name| {
        std::env::var_os(name).map(PathBuf::from)
    })
}
fn data_directory_for(os: &str, env: impl Fn(&str) -> Option<PathBuf>) -> Result<PathBuf, String> {
    let home = || env("HOME").filter(|p| p.is_absolute());
    let root = match os {
        "windows" => env("LOCALAPPDATA").filter(|p| p.is_absolute()),
        "macos" => home().map(|p| p.join("Library/Application Support")),
        _ => env("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|p| p.join(".local/share"))),
    }
    .ok_or("Could not locate the per-user data directory")?;
    Ok(root.join("OpenMT2001/game-data"))
}
pub fn available_space(path: &Path) -> io::Result<u64> {
    space::available(path)
}
mod space;
pub(super) fn existing_ancestor(path: &Path) -> io::Result<PathBuf> {
    let mut at = std::path::absolute(path)?;
    while !at.try_exists()? {
        if !at.pop() {
            return Err(invalid("No existing destination ancestor"));
        }
    }
    Ok(at)
}
pub(super) fn resolve_destination(path: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let ancestor = existing_ancestor(&absolute)?;
    let mut resolved = ancestor.canonicalize()?;
    for component in absolute
        .strip_prefix(&ancestor)
        .map_err(io::Error::other)?
        .components()
    {
        match component {
            std::path::Component::Normal(name) => resolved.push(name),
            std::path::Component::ParentDir => {
                resolved.pop();
            }
            std::path::Component::CurDir => {}
            _ => return Err(invalid("Invalid destination path")),
        }
        if resolved.try_exists()? {
            resolved = resolved.canonicalize()?;
        }
    }
    Ok(resolved)
}
fn interrupted(data: &Path) -> bool {
    fs::read_dir(data).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("disc-") && e.path().join(".incomplete").is_file())
        })
    })
}
#[cfg(test)]
pub(super) fn hash(path: &Path) -> io::Result<[u8; 32]> {
    hash_cancellable(path, || true)
}
pub(super) fn hash_cancellable(
    path: &Path,
    mut keep_going: impl FnMut() -> bool,
) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path)?;
    let mut bytes = [0; 65536];
    loop {
        if !keep_going() {
            return Err(cancelled());
        }
        let n = file.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        hash.update(&bytes[..n]);
    }
    Ok(hash.finalize().into())
}
pub(super) fn safe_name(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 255
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
    {
        return Err(invalid("Unsafe disc filename"));
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ]
    .contains(&stem.as_str())
    {
        return Err(invalid("Reserved disc filename"));
    }
    Ok(())
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn cancelled() -> io::Error {
    // Write::write_all retries Interrupted, so cancellation must be final.
    io::Error::other("Extraction cancelled; configuration unchanged")
}

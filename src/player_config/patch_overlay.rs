//! Build a complete private view of the selected inputs with patch files overlaid.
//! Sources are read-only; only a validated, fully copied view can be saved.
use super::{Config, GamePaths, disc};
use crate::content_path::ContentPath as _;
use crate::patch::{Patch, Selection};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

const MAX_BYTES: u64 = 32 << 30;
const MAX_FILES: usize = 100_000;
struct File {
    source: PathBuf,
    target: PathBuf,
    bytes: u64,
    patch: bool,
}
pub struct OverlayPlan {
    patch: Patch,
    patch_file: PathBuf,
    source: GamePaths,
    files: BTreeMap<String, File>,
    indices: Vec<usize>,
    locale: String,
    pub total_bytes: u64,
}
pub struct StagedOverlay {
    directory: super::staging::Directory,
    pub paths: GamePaths,
    patch_file: PathBuf,
    source: GamePaths,
}
impl OverlayPlan {
    pub fn open(source: &GamePaths, patch_file: &Path) -> Result<Self, String> {
        Self::read(source, patch_file).map_err(|e| format!("Cannot plan patch overlay: {e}"))
    }
    fn read(source: &GamePaths, patch_file: &Path) -> io::Result<Self> {
        let patch = Patch::open(patch_file)?;
        let locale = source
            .language
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("Missing selected language"))?
            .to_owned();
        let mut files = BTreeMap::new();
        let mut remaining_entries = MAX_FILES;
        let scripts = source
            .intro_map
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| invalid("Missing scripts root"))?;
        for (input, output) in [
            (
                source.assets.content_join("Standard"),
                PathBuf::from("Standard"),
            ),
            (
                source.assets.content_join("parameters"),
                PathBuf::from("parameters"),
            ),
            (scripts.to_owned(), PathBuf::from("scripts")),
            (source.scene_root.clone(), PathBuf::from("max")),
            (
                source.language.clone(),
                PathBuf::from("language").join(&locale),
            ),
            (source.executable.clone(), PathBuf::from("mc.exe")),
        ] {
            collect(&input, &output, &mut files, 0, &mut remaining_entries)?;
        }
        // An installed `gamedata` folder is the same folder as `Standard`, and its
        // files replace the cabinet copies when a source holds both.
        let mut installed = BTreeMap::new();
        collect(
            &source.assets.content_join("gamedata"),
            Path::new("Standard"),
            &mut installed,
            0,
            &mut remaining_entries,
        )?;
        for file in installed.into_values() {
            insert(&mut files, file, true)?;
        }
        // Extracted installer layouts can keep loading images alongside the
        // base language banks even when text comes from a separate patch.
        for name in ["Warning.tga", "loading.tga"] {
            let target = PathBuf::from("language").join(&locale).join(name);
            if !files.contains_key(&key(&target)) {
                collect(
                    &super::loading_image(&source.assets, &source.language, name),
                    &target,
                    &mut files,
                    0,
                    &mut remaining_entries,
                )?;
            }
        }
        // Use only the selected locale, retaining non-language runtime data.
        let indices = patch
            .list()
            .iter()
            .filter(|e| {
                e.language
                    .as_ref()
                    .is_none_or(|l| l.eq_ignore_ascii_case(&locale))
            })
            .map(|e| e.index)
            .collect::<Vec<_>>();
        let payload = patch.plan(selection(&indices))?;
        for entry in patch.list().iter().filter(|e| indices.contains(&e.index)) {
            let target = if entry.language.is_some() && entry.group != "Essential" {
                entry
                    .relative_path
                    .components()
                    .skip(1)
                    .collect::<PathBuf>()
            } else {
                entry.relative_path.clone()
            };
            let target = staged_target(target);
            insert(
                &mut files,
                File {
                    source: entry.relative_path.clone(),
                    target,
                    bytes: entry.expanded_bytes,
                    patch: true,
                },
                true,
            )?;
        }
        let total_bytes = total(&files)?
            .checked_add(payload.total_bytes)
            .filter(|n| *n <= MAX_BYTES)
            .ok_or_else(|| invalid("Overlay size limit exceeded"))?;
        Ok(Self {
            patch,
            patch_file: patch_file.canonicalize()?,
            source: source.clone(),
            files,
            indices,
            locale,
            total_bytes,
        })
    }
    pub fn description(&self, data: &Path) -> String {
        format!(
            "Read your patch as data, then copy the selected game inputs and overlay its runtime files in a new folder under '{}'. Up to {} bytes of free space are required (including temporary patch extraction). Neither the game source nor the patch is modified or executed. Escape or closing the progress window cancels.",
            super::setup_report::display_path(data),
            self.total_bytes
        )
    }
    pub fn extract(
        &self,
        data: &Path,
        available: impl FnOnce(&Path) -> io::Result<u64>,
        mut progress: impl FnMut(disc::Progress) -> bool,
    ) -> Result<StagedOverlay, String> {
        let run = || -> io::Result<StagedOverlay> {
            let data = disc::resolve_destination(data)?;
            // The output must never be placed inside any of the input trees.
            for input in [
                &self.source.assets,
                &self.source.scene_root,
                &self.source.language,
                &self.source.executable,
                &self.source.intro_map,
                &self.patch_file,
            ] {
                if let Ok(input) = input.canonicalize()
                    && input.is_dir()
                    && data.starts_with(&input)
                {
                    return Err(invalid("Data directory is inside the game source"));
                }
            }
            let free = available(&disc::existing_ancestor(&data)?)?;
            if free < self.total_bytes {
                return Err(io::Error::other(format!(
                    "Not enough free disk space: need up to {} bytes; {free} bytes available",
                    self.total_bytes
                )));
            }
            report(&mut progress, 0, self.total_bytes, Path::new(""))?;
            fs::create_dir_all(&data)?;
            let payload = tempfile::Builder::new()
                .prefix("patch-payload-")
                .tempdir_in(&data)?;
            let mut completed = 0;
            self.patch
                .extract_to(payload.path(), selection(&self.indices), |p| {
                    completed = p.completed_bytes;
                    progress(disc::Progress {
                        completed_bytes: completed,
                        total_bytes: self.total_bytes,
                        path: p.path.unwrap_or(Path::new("")).into(),
                    })
                })
                .map_err(|e| {
                    if e.kind() == io::ErrorKind::Interrupted {
                        io::Error::other("Extraction cancelled; configuration unchanged")
                    } else {
                        e
                    }
                })?;
            let directory = tempfile::Builder::new()
                .prefix("patched-")
                .tempdir_in(&data)?;
            // Like a disc copy: marked as the engine's own, and incomplete
            // until the whole copy is verified and kept (`retain`).
            fs::write(directory.path().join(".incomplete"), b"")?;
            fs::write(directory.path().join(super::staging::MANAGED_MARKER), b"")?;
            let mut files = self
                .files
                .iter()
                .map(|(k, f)| {
                    (
                        k.clone(),
                        File {
                            source: if f.patch {
                                payload.path().join(&f.source)
                            } else {
                                f.source.clone()
                            },
                            target: f.target.clone(),
                            bytes: f.bytes,
                            patch: f.patch,
                        },
                    )
                })
                .collect::<BTreeMap<_, _>>();
            let total_bytes = self.total_bytes;
            // Canonicalize shared directory spelling on case-sensitive hosts.
            let mut directories = BTreeMap::<String, PathBuf>::new();
            for file in files.values_mut() {
                let mut target = PathBuf::new();
                for part in file.target.components() {
                    let Component::Normal(name) = part else {
                        return Err(invalid("Unsafe overlay path"));
                    };
                    target.push(name);
                    let key = key(&target);
                    if let Some(existing) = directories.get(&key) {
                        target = existing.clone();
                    } else if target != file.target {
                        directories.insert(key, target.clone());
                    }
                }
                file.target = target;
                copy_verified(
                    file,
                    directory.path(),
                    &mut completed,
                    total_bytes,
                    &mut progress,
                )?;
            }
            let root = directory.path();
            let paths = GamePaths {
                assets: root.into(),
                scene_root: root.content_join("max"),
                executable: root.content_join("mc.exe"),
                intro_map: root.content_join("scripts/MAPS/intromap.lua"),
                language: root.content_join("language").content_join(&self.locale),
            };
            paths.validate().map_err(io::Error::other)?;
            report(&mut progress, total_bytes, total_bytes, Path::new(""))?;
            Ok(StagedOverlay {
                directory: directory.into(),
                paths,
                patch_file: self.patch_file.clone(),
                source: self.source.clone(),
            })
        };
        run().map_err(|e| format!("Patch overlay did not finish: {e}"))
    }
}
impl StagedOverlay {
    #[cfg(feature = "native")]
    pub(super) fn watch_publication(&mut self, file: &Path) {
        self.directory.watch_config(file);
    }
    /// The caller can combine this result with source/version or later validation
    /// findings. This extraction step never opens a dialog or saves config.
    pub fn report(&self) -> String {
        format!(
            "Patch: '{}', verified in a private copy.",
            super::setup_report::compact_path(&self.patch_file)
        )
    }
    pub fn record(&self, config: &mut Config) {
        config.extensions.insert("patch_overlay".into(), serde_json::json!({"patch": self.patch_file, "source": self.source, "assets": self.paths.assets}));
    }
    /// The same for a patch read from the disc itself: its file was a private
    /// copy that is gone once setup ends, so only its name is kept, and a
    /// later setup reads it from the disc again.
    #[cfg(feature = "native")]
    pub(super) fn record_from_disc(&self, config: &mut Config) {
        config.extensions.insert(
            "patch_overlay".into(),
            serde_json::json!({"patch_from_disc": self.patch_name(), "source": self.source, "assets": self.paths.assets}),
        );
    }
    #[cfg(feature = "native")]
    pub(super) fn report_from_disc(&self) -> String {
        format!(
            "Patch: '{}' from the disc, verified in a private copy.",
            self.patch_name()
        )
    }
    #[cfg(feature = "native")]
    fn patch_name(&self) -> String {
        self.patch_file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub fn retain(self) {
        let _ = fs::remove_file(self.directory.path().join(".incomplete"));
        let _ = self.directory.keep();
    }
}
/// The patch writes into the installed `gamedata` folder, which the staged copy
/// keeps under its cabinet name so that patch files join and replace the base.
fn staged_target(target: PathBuf) -> PathBuf {
    let mut parts = target.components();
    match parts.next() {
        Some(Component::Normal(first)) if first.eq_ignore_ascii_case("gamedata") => {
            Path::new("Standard").join(parts.as_path())
        }
        _ => target,
    }
}
fn selection(indices: &[usize]) -> Selection<'_> {
    Selection {
        components: crate::installshield::Selection::Files(indices),
        languages: &[],
    }
}
fn collect(
    input: &Path,
    target: &Path,
    files: &mut BTreeMap<String, File>,
    depth: usize,
    remaining_entries: &mut usize,
) -> io::Result<()> {
    *remaining_entries = remaining_entries
        .checked_sub(1)
        .ok_or_else(|| invalid("Game input traversal limit exceeded"))?;
    if depth > 64 || files.len() >= MAX_FILES {
        return Err(invalid("Game input traversal limit exceeded"));
    }
    let metadata = match fs::symlink_metadata(input) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if metadata.is_symlink() {
        return Err(invalid(
            "Game input contains a symlink; select the original game folder",
        ));
    }
    if metadata.is_dir() {
        for entry in fs::read_dir(input)? {
            let entry = entry?;
            disc::safe_name(
                entry
                    .file_name()
                    .to_str()
                    .ok_or_else(|| invalid("Invalid game filename"))?,
            )?;
            collect(
                &entry.path(),
                &target.join(entry.file_name()),
                files,
                depth + 1,
                remaining_entries,
            )?;
        }
    } else if metadata.is_file() {
        insert(
            files,
            File {
                source: input.into(),
                target: target.into(),
                bytes: metadata.len(),
                patch: false,
            },
            false,
        )?;
    } else {
        return Err(invalid("Game input is not a regular file or directory"));
    }
    Ok(())
}
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}
fn insert(files: &mut BTreeMap<String, File>, mut file: File, replace: bool) -> io::Result<()> {
    for component in file.target.components() {
        let Component::Normal(name) = component else {
            return Err(invalid("Unsafe overlay path"));
        };
        disc::safe_name(
            name.to_str()
                .ok_or_else(|| invalid("Invalid overlay filename"))?,
        )?;
    }
    let key = key(&file.target);
    if let Some(old) = files.get(&key) {
        if !replace {
            return Err(invalid("Case-insensitive duplicate game files"));
        }
        file.target = old.target.clone();
    }
    for parent in file.target.ancestors().skip(1) {
        if files.contains_key(&self::key(parent)) {
            return Err(invalid("Overlay file/directory collision"));
        }
    }
    if files
        .keys()
        .any(|k| k.starts_with(&format!("{key}/")) || k.starts_with(&format!("{key}\\")))
    {
        return Err(invalid("Overlay file/directory collision"));
    }
    files.insert(key, file);
    if files.len() > MAX_FILES {
        return Err(invalid("Overlay file limit exceeded"));
    }
    Ok(())
}
fn total(files: &BTreeMap<String, File>) -> io::Result<u64> {
    files.values().try_fold(0u64, |n, f| {
        n.checked_add(f.bytes)
            .filter(|n| *n <= MAX_BYTES)
            .ok_or_else(|| invalid("Overlay size limit exceeded"))
    })
}
fn report(
    progress: &mut impl FnMut(disc::Progress) -> bool,
    completed_bytes: u64,
    total_bytes: u64,
    path: &Path,
) -> io::Result<()> {
    if progress(disc::Progress {
        completed_bytes,
        total_bytes,
        path: path.into(),
    }) {
        Ok(())
    } else {
        Err(io::Error::other(
            "Extraction cancelled; configuration unchanged",
        ))
    }
}
fn copy_verified(
    file: &File,
    root: &Path,
    completed: &mut u64,
    total: u64,
    progress: &mut impl FnMut(disc::Progress) -> bool,
) -> io::Result<()> {
    let output = root.join(&file.target);
    fs::create_dir_all(
        output
            .parent()
            .ok_or_else(|| invalid("Missing output parent"))?,
    )?;
    let parent = file
        .source
        .parent()
        .ok_or_else(|| invalid("Missing input parent"))?;
    let dir = cap_std::fs::Dir::open_ambient_dir(parent, cap_std::ambient_authority())?;
    let mut input = dir.open(
        file.source
            .file_name()
            .ok_or_else(|| invalid("Missing input name"))?,
    )?;
    if !input.metadata()?.is_file() || input.metadata()?.len() != file.bytes {
        return Err(invalid("Game source changed during setup"));
    }
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&output)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    let mut copied = 0u64;
    loop {
        report(progress, *completed, total, &file.target)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        copied = copied
            .checked_add(n as u64)
            .filter(|n| *n <= file.bytes)
            .ok_or_else(|| invalid("Source grew during setup"))?;
        out.write_all(&buffer[..n])?;
        digest.update(&buffer[..n]);
        *completed += n as u64;
    }
    out.sync_all()?;
    drop(out);
    let expected: [u8; 32] = digest.finalize().into();
    let actual = disc::hash_cancellable(&output, || {
        progress(disc::Progress {
            completed_bytes: *completed,
            total_bytes: total,
            path: file.target.clone(),
        })
    })?;
    if copied != file.bytes || actual != expected {
        return Err(invalid("Overlay copy verification failed"));
    }
    Ok(())
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests;

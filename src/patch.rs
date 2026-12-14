//! Read a player-supplied self-extracting patch as data, never as a program.
//!
//! `Patch::open` locates and validates an embedded Microsoft CAB, decodes its
//! InstallShield objects in bounded memory, and delegates inner parsing and
//! integrity checks to [`crate::installshield`]. No source file is written.
//! `list` and `plan` describe a private overlay: `Essential/` is removed, while
//! other runtime groups keep their component/directory names. Installer support
//! files are excluded. Callers can select groups or InstallShield components
//! and optionally restrict language directories by locale.
//!
//! Setup should open, inspect, plan/check available space, extract into private
//! staging, then merge/publish the validated overlay. Existing installed-file
//! case matching and atomic publication of a complete installation belong to
//! that caller. This module does not launch installers or alter saved setup.

use crate::installshield::{self, Cabinet, PlannedFile, Source};
use std::collections::{HashMap, HashSet};
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};

mod outer;
#[cfg(test)]
pub(crate) mod tests;

pub use installshield::{Component, FileGroup, Plan, Progress};

/// Limits apply independently to the executable, expanded outer CAB (including
/// ignored installer files), and selected inner payload. Fixed metadata limits
/// additionally bound CAB folders, members, names and decompression blocks.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_source_bytes: u64,
    pub max_outer_bytes: u64,
    pub inner: installshield::Limits,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_source_bytes: 64 << 20,
            max_outer_bytes: 128 << 20,
            inner: installshield::Limits {
                max_file_bytes: 128 << 20,
                max_total_bytes: 512 << 20,
                max_volumes: 64,
            },
        }
    }
}

/// The default selects essential runtime files. To add regional data, select
/// its groups (e.g. `Groups(&["Essential", "US"])`, or `English` for another
/// edition) or the listed InstallShield
/// components. An empty locale list keeps every locale in the selected groups.
#[derive(Clone, Copy)]
pub struct Selection<'a> {
    pub components: installshield::Selection<'a>,
    pub languages: &'a [&'a str],
}
impl Default for Selection<'_> {
    fn default() -> Self {
        Self {
            components: installshield::Selection::Groups(&["Essential"]),
            languages: &[],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub index: usize,
    pub group: String,
    /// Relative overlay path, with Essential stripped and other groups retained.
    pub relative_path: PathBuf,
    pub expanded_bytes: u64,
    pub language: Option<String>,
}

struct Objects {
    source: PathBuf,
    objects: HashMap<String, Vec<u8>>,
}
impl Source for Objects {
    fn open(&self, name: &str) -> io::Result<Box<dyn installshield::ReadSeek + '_>> {
        let bytes = self
            .objects
            .get(&name.to_ascii_lowercase())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "patch is missing an inner cabinet object",
                )
            })?;
        Ok(Box::new(Cursor::new(bytes.as_slice())))
    }
    fn check_destination(&self, destination: &Path) -> io::Result<()> {
        // Resolve missing descendants through the closest existing ancestor,
        // including aliases, before any output is created.
        let mut ancestor = std::path::absolute(destination)?;
        let mut missing = Vec::new();
        while !ancestor.try_exists()? {
            missing.push(
                ancestor
                    .file_name()
                    .ok_or_else(|| invalid("invalid destination"))?
                    .to_owned(),
            );
            if !ancestor.pop() {
                return Err(invalid("destination has no existing ancestor"));
            }
        }
        let mut resolved = crate::path_resolve::canonicalize(&ancestor)?;
        for part in missing.into_iter().rev() {
            // Reject `..` and `.` spellings rather than resolving them after
            // assembling a destination that might contain the input patch.
            let text = part
                .to_str()
                .ok_or_else(|| invalid("invalid destination name"))?;
            if text == ".." || text == "." {
                return Err(invalid("unsafe destination ancestor"));
            }
            resolved.push(part);
        }
        if self.source.starts_with(resolved) {
            return Err(invalid("patch source is inside extraction destination"));
        }
        Ok(())
    }
}

pub struct Patch {
    cabinet: Cabinet<Objects>,
    entries: Vec<Entry>,
}
impl Patch {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::with_limits(path, Limits::default())
    }

    pub fn with_limits(path: impl AsRef<Path>, limits: Limits) -> io::Result<Self> {
        let source = crate::path_resolve::canonicalize(path.as_ref())?;
        if !std::fs::metadata(&source)?.is_file() {
            return Err(invalid("patch source is not a regular file"));
        }
        let file = std::fs::File::open(&source)?;
        if !file.metadata()?.is_file() || file.metadata()?.len() > limits.max_source_bytes {
            return Err(invalid(
                "patch source exceeds size limit or is not a regular file",
            ));
        }
        let mut bytes = Vec::new();
        file.take(limits.max_source_bytes.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limits.max_source_bytes {
            return Err(invalid("patch source exceeds size limit"));
        }
        let objects = outer::read(&bytes, limits)?;
        drop(bytes);
        let cabinet = Cabinet::with_limits(Objects { source, objects }, limits.inner)
            .map_err(|e| context("invalid patch InstallShield payload", e))?;
        if !cabinet.file_groups().iter().any(|g| g.name == "Essential") {
            return Err(invalid("unknown patch: no Essential runtime group"));
        }
        // Plan only runtime groups, excluding support members before applying
        // the expanded payload limit. A broken runtime layout fails at open.
        let groups: Vec<_> = cabinet
            .file_groups()
            .iter()
            .filter(|g| runtime(&cabinet, g))
            .map(|g| g.name.as_str())
            .collect();
        let plan = cabinet.plan(installshield::Selection::Groups(&groups))?;
        let mut entries = Vec::new();
        for file in plan.files {
            let group = file
                .relative_path
                .components()
                .next()
                .and_then(|c| c.as_os_str().to_str())
                .ok_or_else(|| invalid("missing file group"))?;
            let relative_path = if group == "Essential" {
                file.relative_path
                    .strip_prefix(group)
                    .map_err(|_| invalid("invalid group path"))?
                    .to_owned()
            } else {
                file.relative_path.clone()
            };
            let data = &cabinet.files()[file.index];
            let mut directories = data.directory.split('/');
            let language = if directories
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case("language"))
            {
                directories.next().map(str::to_owned)
            } else {
                None
            };
            entries.push(Entry {
                index: file.index,
                group: group.to_owned(),
                relative_path,
                expanded_bytes: data.expanded_bytes,
                language,
            });
        }
        validate_paths(&entries)?;
        if entries.is_empty() {
            return Err(invalid("unknown patch: empty runtime payload"));
        }
        Ok(Self { cabinet, entries })
    }

    pub fn list(&self) -> &[Entry] {
        &self.entries
    }
    pub fn components(&self) -> &[Component] {
        self.cabinet.components()
    }
    pub fn file_groups(&self) -> &[FileGroup] {
        self.cabinet.file_groups()
    }

    pub fn plan(&self, selection: Selection<'_>) -> io::Result<Plan> {
        // Resolve selection against metadata first. Installer groups can have
        // display labels that are not filesystem names; never ask the inner
        // extractor to plan those excluded groups, even for `All`.
        let mut indices = HashSet::new();
        match selection.components {
            installshield::Selection::All => {
                indices.extend(self.entries.iter().map(|entry| entry.index));
            }
            installshield::Selection::Groups(names) => {
                for name in names {
                    if !self
                        .cabinet
                        .file_groups()
                        .iter()
                        .any(|group| group.name == *name)
                    {
                        return Err(invalid("unknown patch file group"));
                    }
                    indices.extend(
                        self.entries
                            .iter()
                            .filter(|entry| entry.group == *name)
                            .map(|entry| entry.index),
                    );
                }
            }
            installshield::Selection::Components(names) => {
                for name in names {
                    let component = self
                        .cabinet
                        .components()
                        .iter()
                        .find(|component| component.name == *name)
                        .ok_or_else(|| invalid("unknown patch component"))?;
                    indices.extend(
                        self.entries
                            .iter()
                            .filter(|entry| component.file_groups.contains(&entry.group))
                            .map(|entry| entry.index),
                    );
                }
            }
            installshield::Selection::Files(files) => {
                for &index in files {
                    if !self
                        .cabinet
                        .files()
                        .get(index)
                        .is_some_and(|file| file.valid)
                    {
                        return Err(invalid("invalid patch file index"));
                    }
                    indices.insert(index);
                }
            }
        }
        for language in selection.languages {
            if !self.entries.iter().any(|entry| {
                indices.contains(&entry.index)
                    && entry
                        .language
                        .as_deref()
                        .is_some_and(|name| name.eq_ignore_ascii_case(language))
            }) {
                return Err(invalid(
                    "requested language is absent from selected patch components",
                ));
            }
        }
        let mut plan = Plan {
            total_bytes: 0,
            files: Vec::new(),
        };
        for entry in &self.entries {
            if !indices.contains(&entry.index) {
                continue;
            }
            if !selection.languages.is_empty()
                && entry.language.as_ref().is_some_and(|language| {
                    !selection
                        .languages
                        .iter()
                        .any(|wanted| wanted.eq_ignore_ascii_case(language))
                })
            {
                continue;
            }
            plan.total_bytes += entry.expanded_bytes;
            plan.files.push(PlannedFile {
                index: entry.index,
                relative_path: entry.relative_path.clone(),
            });
        }
        Ok(plan)
    }

    /// The initial progress event reports the expanded total before creating
    /// output. Return false to cancel. Individual files are checksum-verified
    /// and atomically replaced; on failure completed files may remain. Retry in
    /// the same staging directory, and publish only after successful completion.
    pub fn extract_to(
        &self,
        destination: impl AsRef<Path>,
        selection: Selection<'_>,
        progress: impl FnMut(Progress<'_>) -> bool,
    ) -> io::Result<()> {
        self.cabinet
            .extract_plan(destination.as_ref(), self.plan(selection)?, progress)
            .map_err(|e| context("patch extraction failed", e))
    }
}

/// A group a patch applies to the game: the program group, the shared data
/// group, and every group that carries its own `language` folders, whatever the
/// edition calls it (`US`, `EURO1`, `English`, `Dutch`, ...). Installer support
/// groups (`<Support>`, ...) and anything else are left in the patch.
fn runtime<S: Source>(cabinet: &Cabinet<S>, group: &installshield::FileGroup) -> bool {
    let name = group.name.trim();
    if name.starts_with('<') {
        return false;
    }
    let files = || {
        group
            .files
            .clone()
            .filter_map(|index| cabinet.files().get(index))
            .filter(|file| file.valid && !file.external)
    };
    if name.eq_ignore_ascii_case("Essential") || name.eq_ignore_ascii_case("Standard") {
        return true;
    }
    !name.contains(['/', '\\'])
        && files().any(|file| {
            file.directory
                .split(['/', '\\'])
                .next()
                .is_some_and(|first| first.eq_ignore_ascii_case("language"))
        })
}
fn validate_paths(entries: &[Entry]) -> io::Result<()> {
    let mut paths = HashSet::new();
    for entry in entries {
        if !paths.insert(entry.relative_path.to_string_lossy().to_lowercase()) {
            return Err(invalid("patch overlay has duplicate paths"));
        }
    }
    for entry in entries {
        for parent in entry.relative_path.ancestors().skip(1) {
            if paths.contains(&parent.to_string_lossy().to_lowercase()) {
                return Err(invalid("patch overlay has a file/directory collision"));
            }
        }
    }
    Ok(())
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn context(message: &str, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{message}: {error}"))
}

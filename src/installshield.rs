//! Bounded, read-only InstallShield 6–17 cabinet reader (not Microsoft CAB).
//!
//! The format interpretation follows unshield's MIT implementation; see
//! THIRD_PARTY_NOTICES.md. No installer code is executed. A source supplies
//! `data1.hdr` and numbered `.cab` streams, so mounted media and ISO extents can
//! use the same parser. Extraction preserves `file-group/directory/file` names.
//! Windows directory separators are decoded as separators, never as leaf names.
//! File/group leaves reject both separators, drive prefixes and traversal.
//! A descriptor whose stored name or directory is unsafe or undecodable (a
//! traversal, a reserved name, an undefined Windows-1252 byte) does not reject
//! the cabinet: installer support files that nobody extracts must not block a
//! disc. It is listed with `File::unusable` set, and `plan` refuses any
//! selection that reaches it.
//!
//! Call `plan` before extraction to check free space. The first progress event
//! also reports that total, before any output is created; returning false cancels.
//! Each file is streamed to an exclusively created temporary file, checked, then
//! renamed. Retry the same selection after cancellation/failure: completed files
//! are safely replaced, unfinished temporary files are removed on drop. The
//! caller should publish the completed destination only after success.

use std::collections::HashSet;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use md5::{Digest, Md5};

mod extract;
mod parse;
#[cfg(test)]
mod tests;

pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// Cabinet objects are only opened for reading. Names are generated internally,
/// never taken from stored file names. ISO implementations can return extent
/// readers borrowing the source. Missing objects must return `NotFound`.
pub trait Source {
    fn open(&self, name: &str) -> io::Result<Box<dyn ReadSeek + '_>>;

    /// Filesystem-backed providers must reject destinations overlapping their
    /// source, including aliases. Called before creating the destination.
    fn check_destination(&self, _destination: &Path) -> io::Result<()> {
        Ok(())
    }
}

/// Case-insensitive lookup of cabinet object names in one directory.
pub struct DirectorySource {
    root: PathBuf,
}
impl DirectorySource {
    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self {
            root: crate::path_resolve::canonicalize(root.as_ref())?,
        })
    }
}
impl Source for DirectorySource {
    fn open(&self, name: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        safe_leaf(name)?;
        let mut found = None;
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
            {
                if found.is_some() {
                    return Err(invalid("ambiguous cabinet object name"));
                }
                // A plain file directly inside the (already resolved) root cannot
                // escape it; only a link needs resolving and checking.
                let plain = !entry.path().symlink_metadata()?.file_type().is_symlink();
                let path = if plain {
                    entry.path()
                } else {
                    crate::path_resolve::canonicalize(&entry.path())?
                };
                if !path.starts_with(&self.root) {
                    return Err(invalid("cabinet source symlink escapes directory"));
                }
                found = Some(path);
            }
        }
        let path = found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, name.to_owned()))?;
        Ok(Box::new(std::fs::File::open(path)?))
    }
    fn check_destination(&self, destination: &Path) -> io::Result<()> {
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
        for name in missing.into_iter().rev() {
            resolved.push(name);
        }
        if resolved.starts_with(&self.root) || self.root.starts_with(&resolved) {
            return Err(invalid("source and destination overlap"));
        }
        Ok(())
    }
}

/// Independent limits on expanded output, checked before extraction. Metadata
/// additionally has fixed limits: 16 MiB header, 32,768 files/directories,
/// 4,096 groups/components, 4 KiB strings and 32 MiB decoded names in total.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
    pub max_volumes: u16,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 8 << 30,
            max_total_bytes: 32 << 30,
            max_volumes: 256,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Component {
    pub name: String,
    pub file_groups: Vec<String>,
}
#[derive(Clone, Debug)]
pub struct FileGroup {
    pub name: String,
    pub files: std::ops::RangeInclusive<usize>,
    pub expanded_bytes: u64,
}
#[derive(Clone, Debug)]
pub struct File {
    /// Stable descriptor index, also accepted by `Selection::Files`.
    pub index: usize,
    pub name: String,
    /// A validated relative path, with canonical `/` separators.
    pub directory: String,
    pub expanded_bytes: u64,
    pub stored_bytes: u64,
    pub md5: [u8; 16],
    pub compressed: bool,
    pub obfuscated: bool,
    /// True when this descriptor has an extractable cabinet payload.
    pub valid: bool,
    /// A loose source file (zero data offset), listed but not in the cabinets.
    /// Setup must copy these separately; extraction never synthesizes them.
    pub external: bool,
    /// Why a descriptor that names a file cannot be extracted: an unsafe or
    /// undecodable stored name or directory, unsupported flags, sizes beyond
    /// the limits, or an inconsistent alias. Such descriptors are listed so the
    /// rest of the cabinet stays usable; `name` is then only decoded text for
    /// diagnostics, never a path, and `directory` is empty. `plan` refuses a
    /// selection that reaches one.
    pub unusable: Option<&'static str>,
    /// The descriptor's own cabinet data fields passed validation; aliases are
    /// checked against their owner's.
    payload: bool,
    flags: u16,
    offset: u64,
    volume: u16,
    previous: Option<usize>,
}

/// Explicit selection avoids extracting installer support code. File selections
/// still require a unique containing file group, used as the output prefix.
#[derive(Clone, Copy)]
pub enum Selection<'a> {
    All,
    Groups(&'a [&'a str]),
    Components(&'a [&'a str]),
    Files(&'a [usize]),
}
#[derive(Debug)]
pub struct Plan {
    pub total_bytes: u64,
    pub files: Vec<PlannedFile>,
}
#[derive(Debug)]
pub struct PlannedFile {
    pub index: usize,
    pub relative_path: PathBuf,
}
#[derive(Clone, Debug)]
pub struct Progress<'a> {
    pub total_bytes: u64,
    pub completed_bytes: u64,
    pub completed_files: usize,
    pub total_files: usize,
    pub path: Option<&'a Path>,
}

pub struct Cabinet<S> {
    source: S,
    version: u32,
    limits: Limits,
    files: Vec<File>,
    groups: Vec<FileGroup>,
    components: Vec<Component>,
}
impl<S: Source> Cabinet<S> {
    pub fn open(source: S) -> io::Result<Self> {
        Self::with_limits(source, Limits::default())
    }
    pub fn with_limits(source: S, limits: Limits) -> io::Result<Self> {
        parse::open(source, limits)
    }
    pub(crate) fn source_ref(&self) -> &S {
        &self.source
    }
    pub fn files(&self) -> &[File] {
        &self.files
    }
    pub fn file_groups(&self) -> &[FileGroup] {
        &self.groups
    }
    pub fn components(&self) -> &[Component] {
        &self.components
    }

    pub fn plan(&self, selection: Selection<'_>) -> io::Result<Plan> {
        let mut selected = HashSet::new();
        match selection {
            Selection::All => {
                selected.extend(0..self.groups.len());
            }
            Selection::Groups(names) => {
                for name in names {
                    selected.insert(
                        self.groups
                            .iter()
                            .position(|g| g.name == *name)
                            .ok_or_else(|| invalid("unknown file group"))?,
                    );
                }
            }
            Selection::Components(names) => {
                for name in names {
                    let component = self
                        .components
                        .iter()
                        .find(|c| c.name == *name)
                        .ok_or_else(|| invalid("unknown component"))?;
                    for group in &component.file_groups {
                        selected.insert(
                            self.groups
                                .iter()
                                .position(|g| g.name == *group)
                                .ok_or_else(|| invalid("component refers to missing file group"))?,
                        );
                    }
                }
            }
            Selection::Files(_) => {}
        }
        let wanted = if let Selection::Files(indices) = selection {
            let mut wanted = HashSet::new();
            for &index in indices {
                if index >= self.files.len() {
                    return Err(invalid("file index out of bounds"));
                }
                if !self.files[index].valid {
                    return Err(invalid("selected file is invalid"));
                }
                wanted.insert(index);
            }
            Some(wanted)
        } else {
            None
        };
        let mut paths = HashSet::new();
        let mut plan = Plan {
            total_bytes: 0,
            files: Vec::new(),
        };
        for file in &self.files {
            let groups: Vec<_> = self
                .groups
                .iter()
                .enumerate()
                .filter(|(i, g)| {
                    g.files.contains(&file.index)
                        && (wanted.as_ref().is_some_and(|w| w.contains(&file.index))
                            || selected.contains(i))
                })
                .collect();
            if !file.valid {
                // Placeholders and loose source files are not part of a plan,
                // but a descriptor that is unusable must not silently vanish
                // from a selection that reaches it.
                if let Some(reason) = file.unusable
                    && !groups.is_empty()
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "selected file descriptor {} is unusable: {reason}",
                            file.index
                        ),
                    ));
                }
                continue;
            }
            if groups.is_empty() {
                if wanted.as_ref().is_some_and(|w| w.contains(&file.index)) {
                    return Err(invalid("file has no group"));
                }
                continue;
            }
            if groups.len() != 1 {
                return Err(invalid("file belongs to overlapping selected groups"));
            }
            let group = &groups[0].1.name;
            safe_leaf(group)?;
            let path = PathBuf::from(group).join(&file.directory).join(&file.name);
            // Prevent platform-dependent overwrite and file/directory collisions.
            let key = path.to_string_lossy().to_lowercase();
            if !paths.insert(key) {
                return Err(invalid("duplicate output path"));
            }
            plan.total_bytes = plan
                .total_bytes
                .checked_add(file.expanded_bytes)
                .ok_or_else(|| invalid("total size overflow"))?;
            if plan.total_bytes > self.limits.max_total_bytes {
                return Err(invalid("selection exceeds output limit"));
            }
            plan.files.push(PlannedFile {
                index: file.index,
                relative_path: path,
            });
        }
        for file in &plan.files {
            for parent in file.relative_path.ancestors().skip(1) {
                if paths.contains(&parent.to_string_lossy().to_lowercase()) {
                    return Err(invalid("output file/directory collision"));
                }
            }
        }
        Ok(plan)
    }

    pub fn extract_to(
        &self,
        destination: impl AsRef<Path>,
        selection: Selection<'_>,
        progress: impl FnMut(Progress<'_>) -> bool,
    ) -> io::Result<()> {
        extract::extract(self, destination.as_ref(), self.plan(selection)?, progress)
    }

    /// Extract a crate-validated alternate layout using the same confined,
    /// integrity-checked writer as ordinary cabinet extraction.
    pub(crate) fn extract_plan(
        &self,
        destination: &Path,
        plan: Plan,
        progress: impl FnMut(Progress<'_>) -> bool,
    ) -> io::Result<()> {
        extract::extract(self, destination, plan, progress)
    }

    /// Stream a descriptor to a caller-owned writer, checking expanded length
    /// and recorded MD5. The writer can contain partial data on error; use
    /// `extract_to` for transactional filesystem output.
    pub fn extract_file(&self, index: usize, writer: impl Write) -> io::Result<()> {
        extract::file(self, index, writer, |_| Ok(()))
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cabinet extraction cancelled")
}
fn safe_leaf(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 255
        || name
            .chars()
            .any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        || name.ends_with([' ', '.'])
        // U+FFFD marks bytes that did not decode; never build a path from them.
        || name.contains('\u{fffd}')
    {
        return Err(invalid("unsafe stored path component"));
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ]
    .contains(&stem.as_str())
    {
        return Err(invalid("reserved stored path component"));
    }
    Ok(())
}
pub(crate) fn directory(name: &str) -> io::Result<String> {
    if name.is_empty() {
        return Ok(String::new());
    }
    let parts: Vec<_> = name.split(['/', '\\']).collect();
    for part in &parts {
        safe_leaf(part)?;
    }
    Ok(parts.join("/"))
}
fn range(offset: u64, length: u64, total: u64) -> io::Result<()> {
    if offset > total || length > total - offset {
        return Err(invalid("cabinet range out of bounds"));
    }
    Ok(())
}

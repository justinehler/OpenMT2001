use crate::{installshield, iso9660::IsoImage};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(super) enum Media {
    Folder {
        root: PathBuf,
        /// Entries left out of every listing so far, in the order met.
        skipped: Mutex<Vec<Skipped>>,
    },
    Iso {
        image: IsoImage<fs::File>,
        path: PathBuf,
    },
}
/// The file that holds a disc's data. A `.cue` sheet, a `.ccd` or a `.mds`
/// names it (or sits beside it) rather than being it; any other file is the
/// image itself.
fn data_file(path: PathBuf) -> io::Result<PathBuf> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let found = match extension.as_deref() {
        Some("cue") => crate::iso9660::resolve_cue_sheet_data_path(&path),
        Some("ccd" | "mds") => crate::iso9660::resolve_companion_image_path(&path),
        _ => return Ok(path),
    };
    found.ok_or_else(|| {
        super::invalid(
            "The disc description does not point to a disc image file in the same folder",
        )
    })
}
pub(super) struct Entry {
    pub name: String,
    pub directory: bool,
    pub bytes: u64,
}
/// An entry of a folder that a listing leaves out: a stray file the player's
/// own computer put there (a custom folder icon, a thumbnail cache, a link)
/// must not stop setup reading the rest of the disc.
pub(super) enum Skipped {
    /// A link or other entry that is not a plain file or folder.
    Link(String),
    /// A name that cannot be a game file (not Unicode, a control character,
    /// a reserved or ambiguous name) or an entry that could not be read.
    Stray,
}
impl Media {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_with(path, crate::path_resolve::system)
    }
    /// `open` with the way a path is resolved given, so a test can stand in
    /// for a drive the system refuses to canonicalize.
    pub fn open_with(
        path: &Path,
        canonicalize: crate::path_resolve::Canonicalize,
    ) -> io::Result<Self> {
        let (path, _) = crate::path_resolve::resolve_with(path, canonicalize)?;
        if path.is_dir() {
            Ok(Self::Folder {
                root: path,
                skipped: Mutex::new(Vec::new()),
            })
        } else {
            let path = data_file(path)?;
            Ok(Self::Iso {
                image: IsoImage::open(&path)?,
                path,
            })
        }
    }
    pub fn list(&self, relative: &str) -> io::Result<Vec<Entry>> {
        match self {
            Self::Iso { image, .. } => Ok(image
                .list_dir(relative)?
                .into_iter()
                .map(|e| Entry {
                    name: e.name,
                    directory: e.is_dir,
                    bytes: e.len,
                })
                .collect()),
            Self::Folder { skipped, .. } => {
                let mut entries: Vec<Entry> = Vec::new();
                let mut left = Vec::new();
                let mut counted = 0usize;
                for entry in fs::read_dir(self.resolve(relative)?)? {
                    counted += 1;
                    if counted > 100_000 {
                        return Err(super::invalid("Too many disc entries"));
                    }
                    let Ok(entry) = entry else {
                        left.push(Skipped::Stray);
                        continue;
                    };
                    let Ok(name) = entry.file_name().into_string() else {
                        left.push(Skipped::Stray);
                        continue;
                    };
                    if super::safe_name(&name).is_err() {
                        left.push(Skipped::Stray);
                        continue;
                    }
                    let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
                        left.push(Skipped::Stray);
                        continue;
                    };
                    if !metadata.is_dir() && !metadata.is_file() {
                        left.push(Skipped::Link(name));
                        continue;
                    }
                    entries.push(Entry {
                        name,
                        directory: metadata.is_dir(),
                        bytes: metadata.len(),
                    });
                }
                // Two names that differ only in letter case cannot both be
                // read on a case-insensitive disc: neither is.
                let mut counts = std::collections::HashMap::<String, usize>::new();
                for entry in &entries {
                    *counts.entry(entry.name.to_lowercase()).or_default() += 1;
                }
                entries.retain(|entry| {
                    let single = counts[&entry.name.to_lowercase()] == 1;
                    if !single {
                        left.push(Skipped::Stray);
                    }
                    single
                });
                if let Ok(mut held) = skipped.lock() {
                    held.extend(left);
                }
                Ok(entries)
            }
        }
    }
    /// The links folder listings left out so far.
    pub fn skipped_links(&self) -> Vec<String> {
        let Self::Folder { skipped, .. } = self else {
            return Vec::new();
        };
        skipped
            .lock()
            .map(|held| {
                held.iter()
                    .filter_map(|entry| match entry {
                        Skipped::Link(name) => Some(name.clone()),
                        Skipped::Stray => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    fn resolve(&self, relative: &str) -> io::Result<PathBuf> {
        let Self::Folder { root, .. } = self else {
            return Err(super::invalid("Not a folder"));
        };
        let mut path = root.clone();
        if relative.is_empty() {
            return Ok(path);
        }
        for name in relative.split('/') {
            super::safe_name(name)?;
            let mut found = None;
            for entry in fs::read_dir(&path)? {
                let entry = entry?;
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                {
                    if found.is_some() {
                        return Err(super::invalid("Ambiguous disc filename"));
                    }
                    found = Some(entry);
                }
            }
            let found = found.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    super::problem::MissingFiles(vec![relative.to_owned()]),
                )
            })?;
            path = found.path();
            let metadata = fs::symlink_metadata(&path)?;
            if !metadata.is_file() && !metadata.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    super::problem::Link(name.to_owned()),
                ));
            }
        }
        Ok(path)
    }
    pub fn open_file(&self, relative: &str) -> io::Result<Box<dyn installshield::ReadSeek + '_>> {
        match self {
            Self::Folder { .. } => {
                let path = self.resolve(relative)?;
                if !path.is_file() {
                    return Err(super::invalid("Disc input is not a regular file"));
                }
                Ok(Box::new(fs::File::open(path)?))
            }
            Self::Iso { image, .. } => Ok(Box::new(image.open_file(relative)?)),
        }
    }
    pub fn check_destination(&self, destination: &Path) -> io::Result<()> {
        let resolved = super::resolve_destination(destination)?;
        match self {
            Self::Folder { root, .. } => {
                if resolved.starts_with(root) || root.starts_with(&resolved) {
                    return Err(super::invalid("Source and destination overlap"));
                }
                Ok(())
            }
            Self::Iso { path, .. } => {
                // Destination is resolved through its nearest existing ancestor.
                if path.starts_with(&resolved) {
                    return Err(super::invalid("Source and destination overlap"));
                }
                Ok(())
            }
        }
    }
}
pub(super) struct CabinetSource {
    pub media: Media,
    pub root: String,
}
impl installshield::Source for CabinetSource {
    fn open(&self, name: &str) -> io::Result<Box<dyn installshield::ReadSeek + '_>> {
        super::safe_name(name)?;
        self.media.open_file(&join(&self.root, name))
    }
    fn check_destination(&self, destination: &Path) -> io::Result<()> {
        self.media.check_destination(destination)
    }
}
pub(super) fn join(parent: &str, child: &str) -> String {
    if parent.is_empty() {
        child.into()
    } else {
        format!("{parent}/{child}")
    }
}

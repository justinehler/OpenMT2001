use crate::{installshield, iso9660::IsoImage};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(super) enum Media {
    Folder(PathBuf),
    Iso {
        image: IsoImage<fs::File>,
        path: PathBuf,
    },
}
pub(super) struct Entry {
    pub name: String,
    pub directory: bool,
    pub bytes: u64,
}
impl Media {
    pub fn open(path: &Path) -> io::Result<Self> {
        let path = path.canonicalize()?;
        if path.is_dir() {
            Ok(Self::Folder(path))
        } else {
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
            Self::Folder(_) => {
                let mut entries = Vec::new();
                for entry in fs::read_dir(self.resolve(relative)?)? {
                    if entries.len() >= 100_000 {
                        return Err(super::invalid("Too many disc entries"));
                    }
                    let entry = entry?;
                    let name = entry
                        .file_name()
                        .into_string()
                        .map_err(|_| super::invalid("Non-Unicode disc filename"))?;
                    super::safe_name(&name)?;
                    let metadata = fs::symlink_metadata(entry.path())?;
                    if !metadata.is_dir() && !metadata.is_file() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            super::problem::Link(name),
                        ));
                    }
                    entries.push(Entry {
                        name,
                        directory: metadata.is_dir(),
                        bytes: metadata.len(),
                    });
                }
                let mut names = std::collections::HashSet::new();
                if entries.iter().any(|e| !names.insert(e.name.to_lowercase())) {
                    return Err(super::invalid("Ambiguous disc filenames"));
                }
                Ok(entries)
            }
        }
    }
    fn resolve(&self, relative: &str) -> io::Result<PathBuf> {
        let Self::Folder(root) = self else {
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
            Self::Folder(_) => {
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
            Self::Folder(root) => {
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

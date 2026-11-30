//! Finding the player's original files whatever letter case their names use.
//!
//! The original runs on Windows, so installs, discs, patches and hand-made
//! copies disagree about spelling (`net1` or `NET1`). Every name joined onto a
//! folder of original content goes through this module. Saves, profiles,
//! settings and the engine's own data pack are named by the engine and do not.
//!
//! One rule applies to every component of a name: the requested spelling if it
//! exists, otherwise the single entry that matches it ignoring ASCII case. Two
//! or more such entries are ambiguous and none of them is chosen.

use std::{
    collections::HashMap,
    ffi::OsString,
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, SystemTime},
};

pub trait ContentPath {
    /// `join` for a name inside original content. Only `name` is matched; the
    /// folder it is joined onto is used as given. A component with no
    /// unambiguous match keeps the requested spelling, so the caller's own
    /// open or test reports it.
    fn content_join(&self, name: impl AsRef<Path>) -> PathBuf;
}

impl ContentPath for Path {
    fn content_join(&self, name: impl AsRef<Path>) -> PathBuf {
        let name = name.as_ref();
        let joined = self.join(name);
        // One metadata query for content spelled as requested, which is every
        // lookup on a case-insensitive filesystem.
        if name.is_absolute() || fs::symlink_metadata(&joined).is_ok() {
            return joined;
        }
        let mut path = self.to_path_buf();
        for component in name.components() {
            let requested = path.join(component);
            path = match component {
                Component::Normal(part) if fs::symlink_metadata(&requested).is_err() => {
                    match part.to_str().map(|part| entry(&path, part)) {
                        Some(Ok(Some(found))) => found,
                        _ => requested,
                    }
                }
                _ => requested,
            };
        }
        path
    }
}

/// The entry of `directory` that `name` refers to, in the spelling stored on
/// disk (also on case-insensitive filesystems), or `None` when there is none.
/// Ambiguous names are an [`io::ErrorKind::InvalidData`] error.
pub fn entry(directory: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    let listing = listing(directory)?;
    let Some(spellings) = listing.get(&name.to_ascii_lowercase()) else {
        return Ok(None);
    };
    let found = match spellings.iter().find(|spelling| *spelling == name) {
        Some(exact) => exact,
        None if spellings.len() == 1 => &spellings[0],
        None => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{}: ambiguous case-folded original name {name}",
                    directory.display()
                ),
            ));
        }
    };
    Ok(Some(directory.join(found)))
}

/// Entry spellings of one directory, keyed by their ASCII-lowercase form.
type Listing = HashMap<String, Vec<OsString>>;

/// A directory changed this recently can change again without its timestamp
/// moving, so its listing is read again instead of remembered.
const SETTLED: Duration = Duration::from_secs(2);

/// Directory listings, read once and reused until the directory changes.
fn listing(directory: &Path) -> io::Result<Arc<Listing>> {
    type Cache = HashMap<PathBuf, (SystemTime, Arc<Listing>)>;
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

    let _stage = crate::stall_stage!("original file name lookup");
    let directory = if directory.as_os_str().is_empty() {
        Path::new(".")
    } else {
        directory
    };
    let modified = fs::metadata(directory)?.modified()?;
    let cache = || CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some((read_at, listing)) = cache().get(directory)
        && *read_at == modified
    {
        return Ok(listing.clone());
    }
    let mut listing = Listing::new();
    for found in fs::read_dir(directory)? {
        let name = found?.file_name();
        if let Some(key) = name.to_str().map(str::to_ascii_lowercase) {
            listing.entry(key).or_default().push(name);
        }
    }
    let listing = Arc::new(listing);
    // A relative folder means something else after a working-directory change.
    if directory.is_absolute() && modified.elapsed().is_ok_and(|age| age > SETTLED) {
        cache().insert(directory.to_path_buf(), (modified, listing.clone()));
    }
    Ok(listing)
}

#[cfg(test)]
#[path = "content_path_tests.rs"]
mod tests;

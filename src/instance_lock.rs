//! One running game per profile directory.
//!
//! Two games writing to the same profile overwrite each other's saves (the
//! last writer wins, and both autosave to the same file). The game therefore
//! takes an exclusive advisory lock on a marker file in the profile directory
//! and keeps it until the process ends. The operating system drops the lock
//! when the process exits or crashes, so a lock never goes stale. Games that
//! use different profile directories do not interfere.
use crate::durable_write::{create_directories, source_paths};
use std::{
    fmt, fs,
    fs::{File, OpenOptions, TryLockError},
    io,
    path::Path,
};

const MARKER: &str = ".openmt-instance.lock";

/// Held for the life of the game. Dropping it lets another game start.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
}

#[derive(Debug)]
pub enum Error {
    /// Another game process already holds this profile directory.
    AlreadyRunning,
    /// The profile directory could not be prepared or locked.
    Storage(io::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str(
                "OpenMT2001 is already running with this profile. Close the other OpenMT2001 window first, then start the game again.",
            ),
            Self::Storage(error) => write!(f, "Cannot check for another running OpenMT2001: {error}"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::AlreadyRunning => None,
            Self::Storage(error) => Some(error),
        }
    }
}

/// Take the profile directory for this process, creating the directory and the
/// marker file when needed. The marker stays in place: removing it would let
/// two processes lock different files.
pub fn acquire(directory: &Path) -> Result<InstanceLock, Error> {
    let file = open_marker(directory).map_err(Error::Storage)?;
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock { _file: file }),
        Err(TryLockError::WouldBlock) => Err(Error::AlreadyRunning),
        Err(TryLockError::Error(error)) => Err(Error::Storage(error)),
    }
}

fn open_marker(directory: &Path) -> io::Result<File> {
    source_paths::check(directory)?;
    create_directories(directory)?;
    let marker = directory.join(MARKER);
    if fs::symlink_metadata(&marker).is_ok_and(|m| !m.file_type().is_file()) {
        return Err(io::Error::other("Instance lock must be a regular file"));
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(&marker)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Instance lock must be a regular file"));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Both Unix (flock, per open file description) and Windows (LockFileEx,
    // per handle) make two handles in one process conflict, so these tests
    // stand in for two processes.
    #[test]
    fn second_acquire_in_same_directory_reports_already_running() {
        let directory = tempfile::tempdir().unwrap();
        let _first = acquire(directory.path()).unwrap();
        let error = acquire(directory.path()).unwrap_err();
        assert!(matches!(error, Error::AlreadyRunning), "{error:?}");
        assert!(error.to_string().contains("already running"));
    }

    #[test]
    fn lock_is_released_on_drop() {
        let directory = tempfile::tempdir().unwrap();
        drop(acquire(directory.path()).unwrap());
        let again = acquire(directory.path()).unwrap();
        assert!(matches!(
            acquire(directory.path()),
            Err(Error::AlreadyRunning)
        ));
        drop(again);
        acquire(directory.path()).unwrap();
    }

    #[test]
    fn different_directories_do_not_conflict() {
        let one = tempfile::tempdir().unwrap();
        let two = tempfile::tempdir().unwrap();
        let _first = acquire(one.path()).unwrap();
        let _second = acquire(two.path()).unwrap();
    }

    #[test]
    fn missing_directory_is_created() {
        let root = tempfile::tempdir().unwrap();
        let nested = root.path().join("a/b/profile");
        let _lock = acquire(&nested).unwrap();
        assert!(nested.join(MARKER).is_file());
    }

    #[test]
    fn unusable_directory_is_a_storage_error() {
        let root = tempfile::tempdir().unwrap();
        // A regular file where the directory must be.
        let file = root.path().join("not-a-directory");
        fs::write(&file, b"x").unwrap();
        assert!(matches!(acquire(&file), Err(Error::Storage(_))));
        assert!(matches!(
            acquire(&file.join("child")),
            Err(Error::Storage(_))
        ));
        // A directory where the marker file must be.
        let blocked = root.path().join("blocked");
        fs::create_dir_all(blocked.join(MARKER)).unwrap();
        assert!(matches!(acquire(&blocked), Err(Error::Storage(_))));
    }

    #[cfg(unix)]
    #[test]
    fn read_only_directory_is_a_storage_error() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("profile");
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o500)).unwrap();
        // Root ignores permission bits, so only assert where they apply.
        let writable = fs::write(directory.join("probe"), b"x").is_ok();
        let result = acquire(&directory);
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        if !writable {
            assert!(matches!(result, Err(Error::Storage(_))), "{result:?}");
        }
    }
}

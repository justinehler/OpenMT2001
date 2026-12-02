//! Durable publication of engine-owned files. Never use this for source assets.
//!
//! The retained advisory lock serializes writers in one directory. Removing it
//! would let two processes lock different inodes. The kernel releases it after
//! a crash, so the next writer can unlink the one stale staging name safely.
pub mod source_paths;
#[cfg(windows)]
mod windows;

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
};

const LOCK: &str = ".openmt-write.lock";
const STAGING: &str = ".openmt-write.tmp";

fn step<T>(what: &str, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|error| io::Error::new(error.kind(), format!("{what}: {error}")))
}

pub fn sync_directory(directory: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        match File::open(directory)?.sync_all() {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
                ) => {}
            result => return result,
        }
    }
    // std cannot portably flush a Windows directory handle. File publication
    // uses a write-through move and flushes the new file below; directory
    // creation/deletion remains best effort on that platform.
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
}

/// Sync newly created directory entries as well as the final file's parent.
pub fn create_directories(directory: &Path) -> io::Result<()> {
    source_paths::check(directory)?;
    if directory.is_dir() {
        return Ok(());
    }
    let parent = directory
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    create_directories(parent)?;
    match fs::create_dir(directory) {
        Ok(()) => sync_directory(parent),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && directory.is_dir() => Ok(()),
        Err(error) => Err(error),
    }
}

/// Retain this inode even after deleting a profile's saves: another process
/// may already hold or be opening it. An empty directory with this marker is
/// harmless and remains reusable by future engine writes.
pub(crate) fn lock_directory(directory: &Path) -> io::Result<File> {
    source_paths::check(directory)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let lock_path = directory.join(LOCK);
    if fs::symlink_metadata(&lock_path).is_ok_and(|m| !m.file_type().is_file()) {
        return Err(io::Error::other(
            "Engine storage lock must be a regular file",
        ));
    }
    let lock = step("open storage lock", options.open(lock_path))?;
    if !lock.metadata()?.is_file() {
        return Err(io::Error::other(
            "Engine storage lock must be a regular file",
        ));
    }
    step(
        "lock storage",
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                "Engine storage is busy; retry saving",
            ),
            TryLockError::Error(error) => error,
        }),
    )?;
    Ok(lock)
}

pub struct PreparedWrite {
    temporary: Option<tempfile::NamedTempFile>,
    destination: PathBuf,
    // Drop the temporary before releasing the lock, including on errors.
    _lock: File,
}
impl PreparedWrite {
    pub fn new(destination: &Path) -> io::Result<Self> {
        source_paths::check(destination)?;
        let name = destination
            .file_name()
            .ok_or_else(|| io::Error::other("File has no name"))?;
        if name == LOCK || name == STAGING {
            return Err(io::Error::other("File name is reserved for engine storage"));
        }
        let directory = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        step("create storage directory", create_directories(directory))?;
        // Keep canonical paths in the owner: retargeting a caller's directory
        // alias must not redirect publication or RAII temporary cleanup.
        let directory = step("resolve storage directory", fs::canonicalize(directory))?;
        let destination = directory.join(name);
        source_paths::check(&destination)?;
        let lock = lock_directory(&directory)?;
        // Unlink instead of truncating: a stale symlink/hard link must never
        // direct writes to its target. A directory is refused, never removed.
        match fs::remove_file(directory.join(STAGING)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let temporary = tempfile::Builder::new()
            .prefix(STAGING)
            .rand_bytes(0)
            .tempfile_in(&directory);
        let temporary = step("create staging file", temporary)?;
        // Establish directory-sync support before changing the destination.
        sync_directory(&directory)?;
        Ok(Self {
            temporary: Some(temporary),
            destination,
            _lock: lock,
        })
    }
    pub fn write_and_sync(&mut self, bytes: &[u8]) -> io::Result<()> {
        let file = self
            .temporary
            .as_mut()
            .ok_or_else(|| io::Error::other("Staging file already closed"))?;
        step("write staging file", file.write_all(bytes))?;
        step("flush staging file", file.flush())?;
        step("sync staging file", file.as_file().sync_all())
    }
    #[cfg(test)]
    pub(crate) fn staging_path(&self) -> &Path {
        self.temporary.as_ref().unwrap().path()
    }
    #[cfg(test)]
    pub(crate) fn fail_writes(&mut self) {
        let temp = self.temporary.as_mut().unwrap();
        *temp.as_file_mut() = File::open(temp.path()).unwrap();
    }
    /// Publication is the commit boundary. Every earlier failure leaves the
    /// destination untouched. A later directory-sync error reports uncertain
    /// durability; rolling back would introduce another unsafe replacement.
    pub fn publish(self, replace: bool) -> io::Result<()> {
        self.publish_and_hold(replace, || {}).map(drop)
    }
    /// The resolved destination to read during a storage transaction.
    pub fn destination(&self) -> &Path {
        &self.destination
    }
    /// Invoke `committed` immediately after rename, even if a later flush
    /// fails. Keep the returned lock alive through related cleanup; never
    /// unlink its retained marker. This lets callers track uncertain commits
    /// without replaying a logical edit on retry.
    pub fn publish_and_hold(mut self, replace: bool, committed: impl FnOnce()) -> io::Result<File> {
        source_paths::check(&self.destination)?;
        let temporary = self
            .temporary
            .take()
            .ok_or_else(|| io::Error::other("Staging file already closed"))?
            .into_temp_path();
        #[cfg(windows)]
        step(
            "publish staging file",
            windows::publish(&temporary, &self.destination, replace),
        )?;
        #[cfg(not(windows))]
        if replace {
            temporary.persist(&self.destination)
        } else {
            temporary.persist_noclobber(&self.destination)
        }
        .map_err(|error| {
            io::Error::new(
                error.error.kind(),
                format!("publish staging file: {}", error.error),
            )
        })?;
        committed();
        #[cfg(windows)]
        step(
            "File published, but storage durability could not be confirmed",
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.destination)
                .and_then(|file| file.sync_all()),
        )?;
        sync_directory(
            self.destination
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("File published, but storage durability could not be confirmed: {error}"),
            )
        })?;
        Ok(self._lock)
    }
}

/// Durable deletion uses the same directory lock as replacement. In
/// particular, saving defaults cannot race with a staged settings edit.
pub fn remove(destination: &Path) -> io::Result<()> {
    source_paths::check(destination)?;
    let directory = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let directory = fs::canonicalize(directory)?;
    let name = destination
        .file_name()
        .ok_or_else(|| io::Error::other("File has no name"))?;
    if name == LOCK || name == STAGING {
        return Err(io::Error::other("File name is reserved for engine storage"));
    }
    let _lock = lock_directory(&directory)?;
    sync_directory(&directory)?;
    fs::remove_file(directory.join(name))?;
    sync_directory(&directory)
}

pub fn write(destination: &Path, bytes: &[u8]) -> io::Result<()> {
    write_with(destination, bytes, || Ok(()))
}
fn write_with(
    destination: &Path,
    bytes: &[u8],
    before_publish: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let mut stage = PreparedWrite::new(destination)?;
    stage.write_and_sync(bytes)?;
    before_publish()?;
    stage.publish(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entries(root: &Path) -> Vec<String> {
        let mut entries: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        entries
    }
    #[test]
    fn success_and_replacement_leave_exact_content_without_staging() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"Bq7!prior#f2").unwrap();
        write(&target, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(entries(root.path()), [LOCK, "invented.dat"]);
    }
    #[test]
    fn sync_and_publication_faults_preserve_previous_bytes_and_clean_staging() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"Bq7!old#x9").unwrap();
        for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::StorageFull] {
            let error = write_with(&target, b"Bq7!new#z3", || {
                Err(io::Error::new(kind, "injected before publication"))
            })
            .unwrap_err();
            assert_eq!(error.kind(), kind);
            assert_eq!(fs::read(&target).unwrap(), b"Bq7!old#x9");
            assert_eq!(entries(root.path()), [LOCK, "invented.dat"]);
        }
        let mut stage = PreparedWrite::new(&target).unwrap();
        stage.write_and_sync(b"Bq7!new#z3").unwrap();
        fs::remove_file(root.path().join(STAGING)).unwrap();
        assert!(stage.publish(true).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"Bq7!old#x9");
        write(&target, b"retry").unwrap();
    }
    #[test]
    fn stale_staging_is_reclaimed_but_active_writers_are_never_stolen() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"old").unwrap();
        fs::write(root.path().join(STAGING), b"Bq7!half#j5").unwrap();
        let mut stage = PreparedWrite::new(&target).unwrap();
        stage.write_and_sync(b"new").unwrap();
        assert_eq!(
            PreparedWrite::new(&target).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        stage.publish(true).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"new");
        assert_eq!(entries(root.path()), [LOCK, "invented.dat"]);
    }
    #[test]
    fn new_slot_collision_preserves_existing_file() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        let mut stage = PreparedWrite::new(&target).unwrap();
        stage.write_and_sync(b"new").unwrap();
        fs::write(&target, b"Bq7!peer#r4").unwrap();
        assert_eq!(
            stage.publish(false).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(target).unwrap(), b"Bq7!peer#r4");
        assert_eq!(entries(root.path()), [LOCK, "invented.dat"]);
    }
    #[cfg(unix)]
    #[test]
    fn staging_alias_is_unlinked_without_writing_its_target() {
        let root = tempfile::tempdir().unwrap();
        let original = root.path().join("source.dat");
        fs::write(&original, b"Bq7!input#k6").unwrap();
        std::os::unix::fs::symlink(&original, root.path().join(STAGING)).unwrap();
        write(&root.path().join("engine.dat"), b"new").unwrap();
        assert_eq!(fs::read(original).unwrap(), b"Bq7!input#k6");
    }
    #[cfg(unix)]
    #[test]
    fn real_permission_errors_are_returned_without_panicking() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"old").unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let result = write(&target, b"new");
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(target).unwrap(), b"old");
    }
    #[test]
    fn publication_retains_transaction_exclusion_through_followup_cleanup() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        let mut stage = PreparedWrite::new(&target).unwrap();
        stage.write_and_sync(b"Nv8!committed#s2").unwrap();
        let mut committed = false;
        let lock = stage.publish_and_hold(true, || committed = true).unwrap();
        assert!(committed);
        assert_eq!(
            PreparedWrite::new(&target).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(lock);
        write(&target, b"Nv8!next#w3").unwrap();
    }

    #[test]
    fn deletion_does_not_race_an_active_replacement() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"old").unwrap();
        let stage = PreparedWrite::new(&target).unwrap();
        assert_eq!(
            remove(&target).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(fs::read(&target).unwrap(), b"old");
        drop(stage);
        remove(&target).unwrap();
        assert!(!target.exists());
        assert_eq!(entries(root.path()), [LOCK]);
    }
}

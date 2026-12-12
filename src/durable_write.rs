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

#[cfg(all(test, unix))]
thread_local! {
    static DIRECTORY_SYNC_FAILURE: std::cell::Cell<Option<(usize, io::ErrorKind)>> = const { std::cell::Cell::new(None) };
}
#[cfg(all(test, unix))]
pub(crate) fn fail_directory_sync_after(successes: usize, kind: io::ErrorKind) {
    DIRECTORY_SYNC_FAILURE.with(|failure| failure.set(Some((successes, kind))));
}
#[derive(Debug)]
struct PublishedUncertain(&'static str, std::io::Error);
impl std::fmt::Display for PublishedUncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.0, self.1)
    }
}
impl std::error::Error for PublishedUncertain {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.1)
    }
}
fn uncertain_with(what: &'static str, error: std::io::Error) -> std::io::Error {
    std::io::Error::new(error.kind(), PublishedUncertain(what, error))
}
fn uncertain(error: std::io::Error) -> std::io::Error {
    uncertain_with(
        "File published, but storage durability could not be confirmed",
        error,
    )
}
/// Publication succeeded even though its final durability confirmation failed.
pub fn publication_occurred(error: &std::io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|cause| cause.is::<PublishedUncertain>())
}
#[cfg(test)]
thread_local! { static FAIL_AFTER_PUBLICATION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
#[cfg(test)]
pub(crate) fn fail_next_post_publication_sync() {
    FAIL_AFTER_PUBLICATION.with(|flag| flag.set(true));
}

pub fn sync_directory(directory: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let file = File::open(directory)?;
        let result = sync_directory_file(&file);
        #[cfg(test)]
        let result = DIRECTORY_SYNC_FAILURE.with(|failure| match failure.take() {
            Some((0, kind)) => Err(io::Error::new(kind, "Synthetic directory flush failure")),
            Some((remaining, kind)) => {
                failure.set(Some((remaining - 1, kind)));
                result
            }
            None => result,
        });
        step("sync storage directory", result)
    }
    // std cannot portably flush a Windows directory handle. File publication
    // uses a write-through move and flushes the new file below; directory
    // creation/deletion remains best effort on that platform.
    #[cfg(not(unix))]
    {
        let _ = directory;
        Ok(())
    }
}

#[cfg(unix)]
fn sync_directory_file(file: &File) -> io::Result<()> {
    let result = file.sync_all();
    // On Apple, std uses F_FULLFSYNC, which some filesystems refuse for a
    // directory even though directory fsync is supported. Perform that real
    // metadata barrier instead of silently treating an unsupported sync as
    // success. Publication also full-syncs the new regular file afterward.
    // https://github.com/rust-lang/rust/blob/main/library/std/src/sys/fs/unix.rs
    #[cfg(target_vendor = "apple")]
    if result.as_ref().is_err_and(|error| {
        matches!(
            error.kind(),
            io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
        )
    }) {
        use std::os::fd::AsRawFd;
        loop {
            // SAFETY: the borrowed file owns a live directory descriptor for
            // this call. fsync neither retains nor closes the descriptor.
            if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
    result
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
    reclaim_staging(directory)?;
    Ok(lock)
}

// Only call while holding the retained directory lock. remove_file unlinks
// the exact name without following a staging symlink; directories are refused.
fn reclaim_staging(directory: &Path) -> io::Result<()> {
    match fs::remove_file(directory.join(STAGING)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Reclaim a crashed writer's staging file when opening engine-owned storage.
/// Listing callers may ignore failures (including an active writer's lock).
/// Never create a directory, follow the staging entry, or remove other names.
pub(crate) fn cleanup_stale_staging(directory: &Path) -> io::Result<()> {
    source_paths::check(directory)?;
    match fs::symlink_metadata(directory.join(STAGING)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let _lock = lock_directory(directory)?;
    sync_directory(directory)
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
    pub(crate) fn verify_staging_exists(&self) -> io::Result<()> {
        let path = self
            .temporary
            .as_ref()
            .ok_or_else(|| io::Error::other("Staging file already closed"))?
            .path();
        let metadata = step("inspect staging file", fs::symlink_metadata(path))?;
        if !metadata.file_type().is_file() {
            return Err(io::Error::other("Staging file is no longer a regular file"));
        }
        Ok(())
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
        #[cfg(test)]
        if FAIL_AFTER_PUBLICATION.with(|flag| flag.replace(false)) {
            return Err(uncertain(io::Error::other(
                "injected post-publication directory sync failure",
            )));
        }
        let directory = self
            .destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        // A create-only publish can fall back to hard-link plus best-effort
        // unlink in tempfile. Require removal before acknowledging success.
        reclaim_staging(directory)
            .map_err(|error| uncertain_with("File published, but staging cleanup failed", error))?;
        #[cfg(windows)]
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.destination)
            .and_then(|file| file.sync_all())
            .map_err(uncertain)?;
        sync_directory(directory).map_err(uncertain)?;
        #[cfg(target_vendor = "apple")]
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.destination)
            .and_then(|file| file.sync_all())
            .map_err(uncertain)?;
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

/// Atomically move `source` onto `destination` within the same storage
/// directory. Callers must already hold the directory lock (for example via a
/// live `PreparedWrite`) and validate that neither path is a symlink/directory.
pub(crate) fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    source_paths::check(source)?;
    source_paths::check(destination)?;
    for path in [source, destination] {
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::other("File has no name"))?;
        if name == LOCK || name == STAGING {
            return Err(io::Error::other("File name is reserved for engine storage"));
        }
    }
    #[cfg(windows)]
    {
        step(
            "rotate storage file",
            windows::publish(source, destination, true),
        )
    }
    #[cfg(not(windows))]
    {
        step("rotate storage file", fs::rename(source, destination))
    }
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
    fn invented_save() -> Vec<u8> {
        // Minimal save container with invented level metadata and no records.
        [0x2000u32, 16, 37, 19, 137, 5, u32::MAX, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect()
    }

    #[test]
    fn manual_save_reclaims_zero_length_staging_in_its_publish_directory() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("saves");
        fs::create_dir(&directory).unwrap();
        for target in [
            crate::save_menu::Target::NewName("invented".into()),
            crate::save_menu::Target::ExistingSlot("invented.sav".into()),
        ] {
            fs::write(directory.join(STAGING), []).unwrap();
            let path =
                crate::save_menu::write_target(root.path(), &target, &invented_save()).unwrap();
            assert_eq!(
                fs::canonicalize(path.parent().unwrap()).unwrap(),
                fs::canonicalize(&directory).unwrap()
            );
            assert_eq!(fs::read(path).unwrap(), invented_save());
            assert_eq!(entries(&directory), [LOCK, "invented.sav"]);
        }
    }

    #[test]
    fn autosave_reclaims_zero_length_staging_in_its_publish_directory() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("saves");
        fs::create_dir(&directory).unwrap();
        for step in 0..2 {
            fs::write(directory.join(STAGING), []).unwrap();
            let path = crate::save_menu::PreparedAutosave::prepare(root.path())
                .unwrap()
                .publish(invented_save())
                .unwrap();
            assert_eq!(
                fs::canonicalize(path.parent().unwrap()).unwrap(),
                fs::canonicalize(&directory).unwrap()
            );
            assert_eq!(fs::read(path).unwrap(), invented_save());
            let expected: &[&str] = if step == 0 {
                &[LOCK, "autosave.sav"]
            } else {
                &[LOCK, "autosave-2.sav", "autosave.sav"]
            };
            assert_eq!(entries(&directory), expected);
        }
    }

    #[test]
    fn save_list_reclaims_abandoned_staging_without_a_subsequent_write() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("saves");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join(STAGING), []).unwrap();
        fs::write(directory.join(".openmt-write.tmp-other"), b"retain").unwrap();
        assert!(
            crate::save_menu::list_slots(root.path())
                .unwrap()
                .is_empty()
        );
        assert!(!directory.join(STAGING).exists());
        assert_eq!(
            fs::read(directory.join(".openmt-write.tmp-other")).unwrap(),
            b"retain"
        );
    }

    #[test]
    fn legacy_save_list_reclaims_staging_left_in_the_old_publish_directory() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("saves");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join(STAGING), []).unwrap();
        fs::write(directory.join("retain.dat"), b"invented legacy neighbor").unwrap();
        // Current saves go to another directory and cannot reclaim this file.
        let profile = crate::save_menu::selected_profile_root(root.path(), b"Invented");
        crate::save_menu::write_target(
            &profile,
            &crate::save_menu::Target::NewName("invented".into()),
            &invented_save(),
        )
        .unwrap();
        assert!(directory.join(STAGING).exists());
        assert!(
            crate::save_menu::matching_legacy_paths(root.path(), "4a.lua")
                .unwrap()
                .is_empty()
        );
        assert_eq!(entries(&directory), [LOCK, "retain.dat"]);
    }

    #[test]
    fn save_list_does_not_reclaim_an_active_writers_staging() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("saves/invented.sav");
        let mut stage = PreparedWrite::new(&target).unwrap();
        stage.write_and_sync(&invented_save()).unwrap();
        assert!(
            crate::save_menu::list_slots(root.path())
                .unwrap()
                .is_empty()
        );
        assert!(stage.staging_path().exists());
        stage.publish(false).unwrap();
        assert_eq!(crate::save_menu::list_slots(root.path()).unwrap().len(), 1);
    }

    #[test]
    fn save_list_ignores_staging_cleanup_errors_and_keeps_directories() {
        let root = tempfile::tempdir().unwrap();
        let staging = root.path().join("saves").join(STAGING);
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("retain.dat"), b"invented neighbor").unwrap();
        assert!(
            crate::save_menu::list_slots(root.path())
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            fs::read(staging.join("retain.dat")).unwrap(),
            b"invented neighbor"
        );
    }

    #[cfg(unix)]
    #[test]
    fn save_list_unlinks_only_the_staging_symlink_without_following_it() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("saves");
        fs::create_dir(&directory).unwrap();
        let source = root.path().join("retain.dat");
        fs::write(&source, b"invented source").unwrap();
        std::os::unix::fs::symlink(&source, directory.join(STAGING)).unwrap();
        assert!(
            crate::save_menu::list_slots(root.path())
                .unwrap()
                .is_empty()
        );
        assert!(fs::symlink_metadata(directory.join(STAGING)).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"invented source");
        std::os::unix::fs::symlink(root.path(), directory.join(STAGING)).unwrap();
        assert!(
            crate::save_menu::list_slots(root.path())
                .unwrap()
                .is_empty()
        );
        assert!(fs::symlink_metadata(directory.join(STAGING)).is_err());
        assert_eq!(fs::read(source).unwrap(), b"invented source");
    }

    #[test]
    fn save_list_does_not_clean_protected_source_storage() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("saves");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join(STAGING), []).unwrap();
        source_paths::protect(std::slice::from_ref(&directory)).unwrap();
        assert!(
            crate::save_menu::list_slots(root.path())
                .unwrap()
                .is_empty()
        );
        assert!(directory.join(STAGING).exists());
        assert!(!directory.join(LOCK).exists());
    }

    #[test]
    fn durable_deletion_also_reclaims_crashed_staging_under_the_lock() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        fs::write(&target, b"Jq8!prior#m6").unwrap();
        fs::write(root.path().join(STAGING), []).unwrap();
        remove(&target).unwrap();
        assert_eq!(entries(root.path()), [LOCK]);
    }

    fn entries(root: &Path) -> Vec<String> {
        let mut entries: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        entries.sort();
        entries
    }
    #[cfg(unix)]
    #[test]
    fn unsupported_directory_sync_never_replaces_the_previous_file() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"Th5!old#g8").unwrap();
        for kind in [io::ErrorKind::Unsupported, io::ErrorKind::InvalidInput] {
            fail_directory_sync_after(0, kind);
            assert_eq!(write(&target, b"Th5!new#j9").unwrap_err().kind(), kind);
            assert_eq!(fs::read(&target).unwrap(), b"Th5!old#g8");
            assert_eq!(entries(root.path()), [LOCK, "invented.dat"]);
        }
    }
    #[cfg(unix)]
    #[test]
    fn unsupported_directory_sync_after_rename_reports_an_uncertain_commit() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.dat");
        write(&target, b"Th5!old#g8").unwrap();
        let mut stage = PreparedWrite::new(&target).unwrap();
        stage.write_and_sync(b"Th5!new#j9").unwrap();
        fail_directory_sync_after(0, io::ErrorKind::Unsupported);
        let mut committed = false;
        let error = stage
            .publish_and_hold(true, || committed = true)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        assert!(error.to_string().contains("File published"));
        assert!(committed);
        assert_eq!(fs::read(&target).unwrap(), b"Th5!new#j9");
        assert_eq!(entries(root.path()), [LOCK, "invented.dat"]);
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

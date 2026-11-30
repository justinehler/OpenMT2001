use super::*;
use std::{
    fs::{OpenOptions, TryLockError},
    io::Write,
    path::PathBuf,
};

/// Owns the installation's advisory build lock. The lock file is deliberately
/// retained: unlinking it would let another writer lock a different inode.
/// The kernel releases the lock on cancellation/crash. Never steals a lock.
pub struct BuildLock {
    directory: PathBuf,
    _lock: File,
}
impl BuildLock {
    /// The destination must already be a private, user-owned data directory.
    /// Owner is a bounded diagnostic attempt identity, not a path or secret.
    pub fn acquire(directory: &Path, owner: &str) -> Result<Self> {
        identity(owner)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(directory.join("pack-build.lock"))?;
        // The owner lives beside the lock: Windows locks are mandatory, so a
        // contender cannot read from the locked file itself.
        let owner_path = directory.join("pack-build.owner");
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let mut owner = String::new();
                // Diagnostic only: an owner not yet written still means busy.
                if let Ok(file) = File::open(&owner_path) {
                    let _ = file.take(MAX_IDENTITY as u64).read_to_string(&mut owner);
                }
                return Err(Error::Busy(owner));
            }
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut record = options.open(&owner_path)?;
        record.write_all(owner.as_bytes())?;
        record.sync_all()?;
        Ok(Self {
            directory: directory.to_owned(),
            _lock: lock,
        })
    }
    /// Publishes a new generation only. Existing generations, including future
    /// incompatible packs, are never overwritten. Config commit and retirement
    /// of previous/unreferenced generations belong to the setup transaction.
    pub fn write_generation(
        &self,
        generation: &str,
        manifest: &Manifest,
        items: &[Item],
    ) -> Result<PathBuf> {
        self.write_with(generation, manifest, items, |_, _| Ok(()))
    }
    pub(super) fn write_with(
        &self,
        generation: &str,
        manifest: &Manifest,
        items: &[Item],
        mut checkpoint: impl FnMut(Stage, &Path) -> io::Result<()>,
    ) -> Result<PathBuf> {
        identity(generation)?;
        let destination = self.directory.join(format!("pack-{generation}.omtdp"));
        let bytes = Pack::encode(manifest, items)?;
        // The random filename is the owned attempt marker. RAII removes only
        // this attempt on an error; other attempts/generations are never swept.
        let mut temporary = tempfile::Builder::new()
            .prefix(".omtdp-attempt-")
            .tempfile_in(&self.directory)?;
        checkpoint(Stage::Created, temporary.path())?;
        temporary.write_all(&bytes)?;
        checkpoint(Stage::Written, temporary.path())?;
        temporary.as_file().sync_all()?;
        checkpoint(Stage::Synced, temporary.path())?;
        let validated = Pack::open(temporary.path())?;
        // Integrity and all container/manifest references have been checked;
        // per-item semantic decoding remains the schema owner's obligation.
        drop(validated);
        checkpoint(Stage::Validated, temporary.path())?;
        // tempfile uses no-replace rename on supported platforms; its fallback
        // atomically links then unlinks the same synced inode without clobbering.
        temporary
            .persist_noclobber(&destination)
            .map_err(|e| Error::Io(e.error))?;
        sync_parent(&self.directory)?;
        Ok(destination)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Created,
    Written,
    Synced,
    Validated,
}
fn sync_parent(directory: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(directory)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = directory;
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn fault_write(
    lock: &BuildLock,
    generation: &str,
    manifest: &Manifest,
    items: &[Item],
    at: usize,
    corrupt: bool,
) -> Result<PathBuf> {
    lock.write_with(generation, manifest, items, |stage, path| {
        if at == 4 && stage == Stage::Created {
            std::fs::write(path, b"OMTDPACK-partial-write")?;
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "invented disk-full",
            ));
        }
        if corrupt && stage == Stage::Synced {
            std::fs::write(path, b"invented interrupted bytes")?;
            return Ok(());
        }
        if stage as usize == at {
            return Err(io::Error::other("invented interruption/disk-full"));
        }
        Ok(())
    })
}

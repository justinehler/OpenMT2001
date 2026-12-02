//! Windows publication: same-volume move with write-through requested.
use std::{io, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_NORMAL, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    SetFileAttributesW,
};

fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut units: Vec<_> = path.as_os_str().encode_wide().collect();
    if units.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Storage path contains a NUL",
        ));
    }
    units.push(0);
    Ok(units)
}

pub(super) fn publish(source: &Path, destination: &Path, replace: bool) -> io::Result<()> {
    let source = wide(source)?;
    let destination = wide(destination)?;
    // tempfile 3.27's persist clears TEMPORARY, then uses MoveFileExW with
    // REPLACE_EXISTING alone. std::fs::rename does not promise write-through
    // either. Keep tempfile's attribute step, but request WRITE_THROUGH for
    // both replacement and create-only publication, without a copy fallback.
    // The file has already been sync_all'd and is flushed again after moving.
    // This is best effort: Windows exposes no portable directory-fsync barrier
    // through std, and filesystem/device caches can weaken crash guarantees.
    // https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-movefileexw
    // SAFETY: both paths are NUL-terminated UTF-16, live for each call, with no
    // interior NUL. These APIs do not retain the pointers.
    unsafe {
        if SetFileAttributesW(source.as_ptr(), FILE_ATTRIBUTE_NORMAL) == 0 {
            return Err(io::Error::last_os_error());
        }
        let flags = MOVEFILE_WRITE_THROUGH
            | if replace {
                MOVEFILE_REPLACE_EXISTING
            } else {
                0
            };
        if MoveFileExW(source.as_ptr(), destination.as_ptr(), flags) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_through_move_preserves_both_files_on_a_create_only_collision() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-stage.dat");
        let destination = root.path().join("invented-ß.dat");
        std::fs::write(&source, b"Qf7!stage#k2").unwrap();
        std::fs::write(&destination, b"Qf7!prior#m5").unwrap();
        assert!(publish(&source, &destination, false).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"Qf7!stage#k2");
        assert_eq!(std::fs::read(&destination).unwrap(), b"Qf7!prior#m5");
        publish(&source, &destination, true).unwrap();
        assert!(!source.exists());
        assert_eq!(std::fs::read(&destination).unwrap(), b"Qf7!stage#k2");
    }
}

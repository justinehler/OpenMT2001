use std::{io, path::Path};

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)] // libc field widths differ between Unix targets.
pub(super) fn available(path: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL-terminated; statvfs initializes stats on success.
    if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call above succeeded and initialized the whole structure.
    let stats = unsafe { stats.assume_init() };
    (stats.f_bavail as u64)
        .checked_mul(stats.f_frsize as u64)
        .ok_or_else(|| io::Error::other("Available disk space overflow"))
}
#[cfg(windows)]
pub(super) fn available(path: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let mut path: Vec<u16> = path.as_os_str().encode_wide().collect();
    if path.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "NUL in disk path",
        ));
    }
    path.push(0);
    let mut bytes = 0;
    // SAFETY: path is a NUL-terminated UTF-16 string, bytes is writable;
    // the API permits NULL for the two unneeded output parameters.
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(bytes)
}
#[cfg(not(any(unix, windows)))]
pub(super) fn available(_: &Path) -> io::Result<u64> {
    Err(io::Error::other(
        "Disk space queries are unsupported on this platform",
    ))
}

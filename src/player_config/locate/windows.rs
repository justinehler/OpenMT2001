//! The Windows-only reads: the drive list, the original installer's registry
//! entry, and a thread setting that stops Windows asking "insert a disc" when
//! the search touches an empty drive. Nothing here writes.
use super::environment::{Drive, DriveKind};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::{
    Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
    System::{
        Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
        Registry::{
            HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY,
            RRF_ZEROONFAILURE, RegGetValueW,
        },
    },
};

// GetDriveTypeW results (winbase.h); windows-sys keeps them in a feature the
// engine does not otherwise use.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_CDROM: u32 = 5;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Local drives and optical drives. Floppy letters and network drives are
/// left out.
#[allow(unused_unsafe)]
pub fn drives() -> Vec<Drive> {
    // SAFETY: no arguments; returns a bit mask.
    let mask = unsafe { GetLogicalDrives() };
    (2..26u8)
        .filter(|bit| mask & (1 << bit) != 0)
        .filter_map(|bit| {
            let root = format!("{}:\\", char::from(b'A' + bit));
            let name = wide(&root);
            // SAFETY: `name` is a NUL-terminated drive root that outlives the call.
            let kind = match unsafe { GetDriveTypeW(name.as_ptr()) } {
                DRIVE_FIXED => DriveKind::Fixed,
                DRIVE_REMOVABLE => DriveKind::Removable,
                DRIVE_CDROM => DriveKind::Optical,
                other => {
                    // Network, RAM and unknown drives are never searched; say
                    // so, so a missing drive can be told from a skipped one.
                    eprintln!("setup search: drive {root} has type {other}, not searched");
                    return None;
                }
            };
            Some(Drive {
                root: PathBuf::from(root),
                kind,
            })
        })
        .collect()
}

/// The `Path` value the original installer wrote under
/// `HKLM\Software\Infogrames Interactive\Monopoly Tycoon`, in the 32-bit and
/// the 64-bit registry view.
#[allow(unused_unsafe)]
pub fn install_directories() -> Vec<PathBuf> {
    let key = wide("Software\\Infogrames Interactive\\Monopoly Tycoon");
    let value = wide("Path");
    let mut found: Vec<PathBuf> = Vec::new();
    for view in [RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY] {
        let mut data = [0u16; 520];
        let mut bytes = std::mem::size_of_val(&data) as u32;
        // SAFETY: both names are NUL-terminated, and `data` is writable for
        // `bytes` bytes; this is a read-only REG_SZ query.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ | RRF_ZEROONFAILURE | view,
                std::ptr::null_mut(),
                data.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status == 0 {
            let length = data
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(data.len());
            let path = PathBuf::from(OsString::from_wide(&data[..length]));
            if path.is_absolute() && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// Without this, reading an empty CD drive can raise a system dialog.
#[allow(unused_unsafe)]
pub fn do_not_ask_about_empty_drives() {
    let mut previous = 0;
    // SAFETY: changes this thread's error mode only; `previous` is writable.
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut previous) };
}

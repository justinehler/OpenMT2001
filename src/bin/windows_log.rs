//! Desktop launches have no console. Keep diagnostics without losing CLI pipes.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

const ROTATE_BYTES: u64 = 8 * 1024 * 1024;

fn log_directory(local_app_data: &Path) -> io::Result<PathBuf> {
    if !local_app_data.is_absolute() {
        return Err(io::Error::other(
            "LOCALAPPDATA must be an absolute directory",
        ));
    }
    Ok(local_app_data.join("OpenMT2001"))
}

fn open_log(directory: &Path) -> io::Result<File> {
    fs::create_dir_all(directory)?;
    let path = directory.join("openmt2001.log");
    match fs::metadata(&path) {
        Ok(metadata) if metadata.len() >= ROTATE_BYTES => {
            let previous = directory.join("openmt2001.previous.log");
            // Windows rename cannot replace an existing destination.
            match fs::remove_file(&previous) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            fs::rename(&path, previous)?;
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(windows)]
mod console {
    use super::*;
    use std::os::windows::io::IntoRawHandle;
    use windows_sys::Win32::{
        Foundation::{HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
        System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetConsoleMode, GetConsoleProcessList,
            GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
            SetStdHandle,
        },
    };

    fn redirected(handle: HANDLE) -> bool {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return false;
        }
        // SAFETY: querying an inherited handle is safe even if it is invalid.
        match unsafe { GetFileType(handle) } {
            FILE_TYPE_DISK | FILE_TYPE_PIPE => true,
            FILE_TYPE_CHAR => {
                let mut mode = 0;
                // Preserve redirections to character devices such as NUL too.
                // SAFETY: mode is writable and the handle is only queried.
                unsafe { GetConsoleMode(handle, &mut mode) == 0 }
            }
            _ => false,
        }
    }

    fn set_standard(which: STD_HANDLE, handle: HANDLE) -> io::Result<()> {
        // SAFETY: handle stays open for the lifetime of the process. Rust's
        // standard streams retrieve these Win32 handles on each write.
        if unsafe { SetStdHandle(which, handle) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn has_console() -> bool {
        let mut process = 0;
        // SAFETY: process is a writable one-entry buffer. The result may be
        // greater than one when the console has multiple attached processes.
        unsafe { GetConsoleProcessList(&mut process, 1) != 0 }
    }

    pub fn initialize() -> io::Result<()> {
        // AttachConsole can replace the standard handle table. Snapshot all
        // redirected streams first, including stdin for the headless command.
        let streams = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
            // SAFETY: these are the documented standard stream identifiers.
            let handle = unsafe { GetStdHandle(which) };
            (which, handle, redirected(handle))
        });
        if !has_console() {
            // SAFETY: attaching to the parent's console allocates no window;
            // Explorer has no console, so its ordinary failure is expected.
            unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        }
        for &(which, handle, preserve) in &streams {
            if preserve {
                set_standard(which, handle)?;
            }
        }
        if has_console() {
            for &(which, _, preserve) in &streams[1..] {
                if !preserve {
                    let output = OpenOptions::new().write(true).open("CONOUT$")?;
                    // The process standard handle table owns this until exit.
                    set_standard(which, output.into_raw_handle())?;
                }
            }
            return Ok(());
        }
        let local = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?;
        let directory = log_directory(Path::new(&local))?;
        let mut file = open_log(&directory)?;
        writeln!(
            file,
            "\nOpenMT2001 launch: pid={} time={} log={}",
            std::process::id(),
            chrono::Local::now().to_rfc3339(),
            directory.join("openmt2001.log").display()
        )?;
        let handle = file.into_raw_handle();
        for &(which, _, preserve) in &streams[1..] {
            if !preserve {
                set_standard(which, handle)?;
            }
        }
        // eprintln!, startup lines and the default panic hook now use the log.
        Ok(())
    }
}

#[cfg(windows)]
pub use console::initialize;

#[cfg(windows)]
pub fn show_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let message: Vec<u16> = message
        .replace('\0', "")
        .encode_utf16()
        .chain([0])
        .collect();
    let title: Vec<u16> = "OpenMT2001".encode_utf16().chain([0]).collect();
    // SAFETY: both UTF-16 buffers are terminated and live through this modal call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_appends_and_rotates_replacing_the_previous_run() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("windows-log");
        let directory = scratch.0.join("logs");
        let mut log = open_log(&directory).unwrap();
        log.write_all(b"first run\n").unwrap();
        drop(log);
        let mut log = open_log(&directory).unwrap();
        log.write_all(b"second run\n").unwrap();
        assert_eq!(
            fs::read(directory.join("openmt2001.log")).unwrap(),
            b"first run\nsecond run\n"
        );
        // Append-only handles cannot be resized on Windows: write the rotation threshold instead.
        log.write_all(&vec![b'x'; ROTATE_BYTES as usize - 21])
            .unwrap();
        drop(log);
        fs::write(directory.join("openmt2001.previous.log"), b"older run").unwrap();
        let log = open_log(&directory).unwrap();
        assert_eq!(log.metadata().unwrap().len(), 0);
        assert_eq!(
            fs::metadata(directory.join("openmt2001.previous.log"))
                .unwrap()
                .len(),
            ROTATE_BYTES
        );
    }

    #[test]
    fn log_path_never_falls_back_to_the_working_directory() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("windows-log");
        assert_eq!(
            log_directory(&scratch.0).unwrap(),
            scratch.0.join("OpenMT2001")
        );
        assert!(log_directory(Path::new("")).is_err());
        assert!(log_directory(Path::new("relative")).is_err());
    }
}

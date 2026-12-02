//! Finder has no terminal. Retain host messages and panics before startup.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, IsTerminal, Write},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
};

const ROTATE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
struct OutputHandle {
    terminal: bool,
    file_type: Option<libc::mode_t>,
}

impl OutputHandle {
    fn inspect(descriptor: i32, terminal: bool) -> Self {
        let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: fstat writes the entire stat on success; no fields are read
        // if the descriptor is closed or fstat otherwise fails.
        let file_type = if unsafe { libc::fstat(descriptor, stat.as_mut_ptr()) } == 0 {
            Some(unsafe { stat.assume_init() }.st_mode & libc::S_IFMT)
        } else {
            None
        };
        Self {
            terminal,
            file_type,
        }
    }

    fn caller_provided(self) -> bool {
        self.terminal
            || matches!(
                self.file_type,
                Some(libc::S_IFIFO | libc::S_IFREG | libc::S_IFSOCK)
            )
    }
}

fn should_redirect(stdout: OutputHandle, stderr: OutputHandle) -> bool {
    !stdout.caller_provided() && !stderr.caller_provided()
}

fn log_directory(home: &Path) -> io::Result<PathBuf> {
    if !home.is_absolute() {
        return Err(io::Error::other("HOME must be an absolute directory"));
    }
    Ok(home.join("Library/Logs/OpenMT2001"))
}

fn open_log(directory: &Path) -> io::Result<File> {
    fs::create_dir_all(directory)?;
    let path = directory.join("openmt2001.log");
    match fs::metadata(&path) {
        Ok(metadata) if metadata.len() >= ROTATE_BYTES => {
            fs::rename(&path, directory.join("openmt2001.previous.log"))?;
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
}

pub fn initialize() -> io::Result<()> {
    // Preserve command-line output, including shell pipes and file redirects.
    let executable = std::env::current_exe()?;
    if !executable
        .parent()
        .is_some_and(|parent| parent.ends_with("Contents/MacOS"))
        || !should_redirect(
            OutputHandle::inspect(1, io::stdout().is_terminal()),
            OutputHandle::inspect(2, io::stderr().is_terminal()),
        )
    {
        return Ok(());
    }
    let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;
    let directory = log_directory(Path::new(&home))?;
    let mut file = open_log(&directory)?;
    writeln!(
        file,
        "\nOpenMT2001 launch: pid={} time={} log={}",
        std::process::id(),
        chrono::Local::now().to_rfc3339(),
        directory.join("openmt2001.log").display()
    )?;
    // Redirect the descriptors so existing eprintln!/println!, panic output,
    // native libraries and background workers all reach the same log.
    unsafe extern "C" {
        fn dup2(old: i32, new: i32) -> i32;
    }
    for descriptor in [1, 2] {
        // SAFETY: file owns a live descriptor. POSIX dup2 duplicates it onto
        // stdout/stderr; dropping file afterwards leaves both duplicates open.
        if unsafe { dup2(file.as_raw_fd(), descriptor) } == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn redirects_only_when_both_outputs_have_no_caller_destination() {
        let unavailable = [
            OutputHandle {
                terminal: false,
                file_type: None,
            },
            // /dev/null and other non-terminal character devices.
            OutputHandle {
                terminal: false,
                file_type: Some(libc::S_IFCHR),
            },
        ];
        for stdout in unavailable {
            for stderr in unavailable {
                assert!(should_redirect(stdout, stderr));
            }
        }
        let destinations = [
            OutputHandle {
                terminal: true,
                file_type: Some(libc::S_IFCHR),
            },
            OutputHandle {
                terminal: false,
                file_type: Some(libc::S_IFIFO),
            },
            OutputHandle {
                terminal: false,
                file_type: Some(libc::S_IFREG),
            },
            OutputHandle {
                terminal: false,
                file_type: Some(libc::S_IFSOCK),
            },
        ];
        for destination in destinations {
            for other in unavailable.into_iter().chain(destinations) {
                assert!(!should_redirect(destination, other));
                assert!(!should_redirect(other, destination));
            }
        }
    }

    #[test]
    fn log_is_private_appends_and_rotates_the_previous_run() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("macos-log");
        let directory = scratch.0.clone();
        let mut log = open_log(&directory).unwrap();
        log.write_all(b"first run\n").unwrap();
        drop(log);
        let mut log = open_log(&directory).unwrap();
        log.write_all(b"second run\n").unwrap();
        assert_eq!(
            fs::read(directory.join("openmt2001.log")).unwrap(),
            b"first run\nsecond run\n"
        );
        assert_eq!(log.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        log.set_len(ROTATE_BYTES).unwrap();
        drop(log);
        let log = open_log(&directory).unwrap();
        assert_eq!(log.metadata().unwrap().len(), 0);
        assert_eq!(
            fs::metadata(directory.join("openmt2001.previous.log"))
                .unwrap()
                .len(),
            ROTATE_BYTES
        );
        drop(log);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn log_path_never_falls_back_to_the_working_directory() {
        assert_eq!(
            log_directory(Path::new("/Users/player")).unwrap(),
            Path::new("/Users/player/Library/Logs/OpenMT2001")
        );
        assert!(log_directory(Path::new("")).is_err());
        assert!(log_directory(Path::new("relative")).is_err());
    }
}

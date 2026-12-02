//! Explicit, per-user Linux menu integration. Never called during game startup.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Install,
    Uninstall,
}

pub(crate) fn run(action: Action) -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    {
        let result = linux::data_home(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
            .and_then(|data| match action {
                Action::Install => linux::install(&data, &std::env::current_exe()?),
                Action::Uninstall => linux::uninstall(&data),
            });
        match result {
            Ok(()) => {
                println!("OpenMT2001 desktop entry {action:?} completed.");
                std::process::ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Cannot update the OpenMT2001 desktop entry: {error}");
                std::process::ExitCode::FAILURE
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = action;
        eprintln!("Desktop entry installation and removal are supported only on Linux.");
        std::process::ExitCode::from(2)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        ffi::OsString,
        fs,
        io::{self, Write},
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
    };

    const ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/openmt2001.png"));
    const TEMPLATE: &str = include_str!("../../../packaging/linux/OpenMT2001.desktop");
    const ENTRY: &str = "applications/openmt2001.desktop";
    const ICON_PATH: &str = "icons/hicolor/256x256/apps/openmt2001.png";

    pub(super) fn data_home(xdg: Option<OsString>, home: Option<OsString>) -> io::Result<PathBuf> {
        if let Some(path) = xdg.map(PathBuf::from).filter(|path| path.is_absolute()) {
            return Ok(path);
        }
        home.map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| path.join(".local/share"))
            .ok_or_else(|| io::Error::other("XDG_DATA_HOME or HOME must be an absolute path"))
    }

    fn path_text(path: &Path) -> io::Result<&str> {
        path.to_str()
            .filter(|text| path.is_absolute() && !text.chars().any(char::is_control))
            .ok_or_else(|| {
                io::Error::other(
                    "Desktop entry paths must be absolute UTF-8 without control characters",
                )
            })
    }

    // Desktop string escaping is applied before Exec argument unquoting.
    fn exec_path(path: &Path) -> io::Result<String> {
        let mut quoted = String::from("\"");
        for ch in path_text(path)?.chars() {
            match ch {
                '\\' => quoted.push_str("\\\\\\\\"),
                '"' | '$' | '`' => {
                    quoted.push_str("\\\\");
                    quoted.push(ch);
                }
                '%' => quoted.push_str("%%"),
                _ => quoted.push(ch),
            }
        }
        quoted.push('"');
        Ok(quoted)
    }

    fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let parent = path.parent().expect("desktop entry has a parent");
        fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(bytes)?;
        temporary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))?;
        temporary.as_file().sync_all()?;
        temporary.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    pub(super) fn install(data: &Path, executable: &Path) -> io::Result<()> {
        let exec = exec_path(executable)?;
        let icon = data.join(ICON_PATH);
        let icon_text = path_text(&icon)?.replace('\\', "\\\\");
        let mut entry = String::new();
        for line in TEMPLATE.lines() {
            if line.starts_with("Exec=") {
                entry.push_str(&format!("Exec={exec}\n"));
            } else if line.starts_with("Icon=") {
                entry.push_str(&format!("Icon={icon_text}\n"));
            } else {
                entry.push_str(line);
                entry.push('\n');
            }
        }
        // Publish the launcher only after its embedded icon is in place.
        atomic_write(&icon, ICON)?;
        atomic_write(&data.join(ENTRY), entry.as_bytes())
    }

    pub(super) fn uninstall(data: &Path) -> io::Result<()> {
        for path in [data.join(ENTRY), data.join(ICON_PATH)] {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn install_and_remove_in_temporary_xdg_data_home_are_idempotent() {
            let temp = tempfile::tempdir().unwrap();
            let data = data_home(Some(temp.path().join("user's data").into()), None).unwrap();
            let executable = temp.path().join("user's games/openmt2001");
            fs::create_dir_all(data.join("applications")).unwrap();
            let unrelated = data.join("applications/another.desktop");
            fs::write(&unrelated, "unrelated entry").unwrap();
            for _ in 0..2 {
                install(&data, &executable).unwrap();
                let entry = fs::read_to_string(data.join(ENTRY)).unwrap();
                assert!(entry.contains(&format!("Exec=\"{}\"\n", executable.display())));
                assert!(entry.contains(&format!("Icon={}\n", data.join(ICON_PATH).display())));
                assert!(entry.contains("StartupWMClass=openmt2001\n"));
                assert!(!entry.contains("%k"));
                let icon = fs::read(data.join(ICON_PATH)).unwrap();
                assert_eq!(&icon[..8], b"\x89PNG\r\n\x1a\n");
                assert_eq!(&icon[16..24], &[0, 0, 1, 0, 0, 0, 1, 0]);
                assert_eq!(fs::read_dir(data.join("applications")).unwrap().count(), 2);
            }
            for _ in 0..2 {
                uninstall(&data).unwrap();
                assert!(!data.join(ENTRY).exists());
                assert!(!data.join(ICON_PATH).exists());
                assert_eq!(fs::read_to_string(&unrelated).unwrap(), "unrelated entry");
            }
        }

        #[test]
        fn xdg_resolution_uses_absolute_paths_and_home_fallback() {
            assert_eq!(
                data_home(Some("/invented/data".into()), None).unwrap(),
                Path::new("/invented/data")
            );
            for value in [None, Some("".into()), Some("relative".into())] {
                assert_eq!(
                    data_home(value, Some("/invented/home".into())).unwrap(),
                    Path::new("/invented/home/.local/share")
                );
            }
            assert!(data_home(None, None).is_err());
        }

        #[test]
        fn desktop_paths_escape_exec_metacharacters_and_reject_injection() {
            assert_eq!(
                exec_path(Path::new("/games/a b'c%\"$`\\/openmt2001")).unwrap(),
                "\"/games/a b'c%%\\\\\"\\\\$\\\\`\\\\\\\\/openmt2001\""
            );
            for value in ["relative", "/invented\nExec=other", "/invented\rfile"] {
                assert!(exec_path(Path::new(value)).is_err());
            }
        }

        #[test]
        fn installed_entry_launches_through_gio_with_special_path_characters() {
            use std::process::Command;
            // Optional freedesktop implementation check; no desktop session needed.
            if Command::new("gio").arg("version").output().is_err() {
                return;
            }
            let temp = tempfile::tempdir().unwrap();
            let folder = temp.path().join("player's games % \" $ ` \\");
            fs::create_dir(&folder).unwrap();
            let executable = folder.join("openmt2001");
            fs::write(&executable, "#!/bin/sh\nprintf launched > \"$0.result\"\n").unwrap();
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
            let data = temp.path().join("xdg data");
            install(&data, &executable).unwrap();
            if let Ok(result) = Command::new("desktop-file-validate")
                .arg(data.join(ENTRY))
                .output()
            {
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
            let result = Command::new("gio")
                .arg("launch")
                .arg(data.join(ENTRY))
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&result.stderr);
            if stderr.contains("Unable to load application information") {
                // Some minimal GIO installs (CI runners) refuse desktop files outside the standard
                // application directories; the quoting is still covered by the Exec-line tests.
                eprintln!("skipping GIO launch check: {stderr}");
                return;
            }
            assert!(result.status.success(), "{stderr}");
            let marker = executable.with_extension("result");
            for _ in 0..100 {
                if marker.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(fs::read_to_string(marker).unwrap(), "launched");
        }

        #[test]
        fn failed_install_leaves_existing_entry_untouched() {
            let temp = tempfile::tempdir().unwrap();
            let data = temp.path();
            fs::create_dir(data.join("applications")).unwrap();
            fs::write(data.join(ENTRY), "existing entry").unwrap();
            fs::write(data.join("icons"), "blocked parent directory").unwrap();
            assert!(install(data, Path::new("/invented/openmt2001")).is_err());
            assert_eq!(
                fs::read_to_string(data.join(ENTRY)).unwrap(),
                "existing entry"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_flags_parse_before_launch_validation() {
        for (flag, expected) in [
            ("--install-desktop-entry", Action::Install),
            ("--uninstall-desktop-entry", Action::Uninstall),
        ] {
            let args = ["--intro-quality", "invented", flag];
            assert!(
                matches!(crate::app::parse_args(args.into_iter().map(str::to_owned)),
                Ok(crate::app::CommandLine::DesktopEntry(action)) if action == expected)
            );
            assert!(crate::app::HELP.contains(flag));
        }
    }
}

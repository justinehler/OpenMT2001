#![cfg(feature = "native")]
use std::{path::Path, process::Command};

fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_game"));
    command
        .env("HOME", home)
        .env("APPDATA", home)
        .env("LOCALAPPDATA", home)
        .env("XDG_CONFIG_HOME", home)
        .env("XDG_DATA_HOME", home)
        .env("CI", "1");
    command
}

#[test]
fn headless_help_prints_usage_to_stdout_and_unknown_options_still_fail() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("CLI_HEADLESS_HELP");
    for flag in ["--help", "-h"] {
        let output = command(&scratch.0)
            .args(["headless", flag])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&output.stdout).starts_with("Usage:\n  game headless"));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("Usage:"));
    }
    let output = command(&scratch.0)
        .args(["headless", "--invented-option"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown option --invented-option"));
}

#[test]
fn information_flags_exit_before_logging_or_setup() {
    let scratch = openmt2001::fixtures::ScratchDirectory::new("CLI_INFORMATION_FLAGS");
    // An invalid HOME would make log/setup access fail. The flags must still
    // succeed without diagnostics or any configuration writes.
    let home = scratch.0.join("not-a-directory");
    std::fs::write(&home, b"invented home sentinel").unwrap();
    for flag in ["--version", "-V", "--help"] {
        let output = command(&home).arg(flag).output().unwrap();
        assert_eq!(output.status.code(), Some(0));
        assert!(!output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
    assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 1);
    assert_eq!(std::fs::read(home).unwrap(), b"invented home sentinel");
}

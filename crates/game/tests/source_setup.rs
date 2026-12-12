// Process checks isolate configuration with APPDATA/XDG_CONFIG_HOME, and on
// macOS (where the configuration and data folders follow HOME) with HOME.
#![cfg(feature = "native")]
use openmt2001::{fixtures::ScratchDirectory, player_config::Config};
use std::{fs, path::Path, process::Command};

fn command(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_game"));
    command
        .env("CI", "1")
        .env("APPDATA", root.join("config"))
        .env("LOCALAPPDATA", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .arg("--profile-dir")
        .arg(root.join("profile"))
        .arg("--non-interactive")
        .args(["--exit-after", "5"]);
    if cfg!(target_os = "macos") {
        // The per-user folders sit under `Library/Application Support` in HOME.
        command.env("HOME", root);
    }
    command
}
fn config(root: &Path) -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        root.join("Library/Application Support/OpenMT2001/config.json")
    } else {
        root.join("config/OpenMT2001/config.json")
    }
}
fn synthetic(root: &Path) {
    for name in [
        "mc.exe",
        "parameters/example.prm",
        "scripts/DEFAULT/general.lua",
        "scripts/DEFAULT/hub.lua",
        "gamedata/fonts/tahoma12bldnoantip.tab",
        "gamedata/fonts/tahoma10bldnoantip.tab",
        "scripts/MAPS/intromap.lua",
        "language/usa/tycoon.off",
        "language/usa/tycoon.bin",
        "language/usa/Warning.tga",
        "language/usa/loading.tga",
        "max/archive.DIR",
        "max/archive.bin",
        "max/BuildEditorModels/BuildFile.dat",
        "gamedata/Screens/DeepRed.tga",
        "gamedata/infogrames.mpg",
        "gamedata/sound/high/spot_any_ui_lightclick.wav",
    ]
    .map(String::from)
    // Setup also needs every other file the engine reads at startup.
    .into_iter()
    .chain(
        openmt2001::player_config::content::engine_content()
            .into_iter()
            .map(|item| item.path.replacen("Standard", "gamedata", 1)),
    ) {
        let path = root.join(&name);
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, openmt2001::fixtures::setup_media::bytes(&name)).unwrap();
        }
    }
}
#[test]
fn unattended_valid_source_reports_once_exits_without_loading_media_and_saves_only_on_request() {
    let scratch = ScratchDirectory::new("SOURCE_SETUP_PROCESS");
    let root = &scratch.0;
    let source = root.join("source");
    synthetic(&source);
    for save in [false, true] {
        let mut command = command(root);
        command.arg("--source").arg(&source);
        if save {
            command.arg("--setup");
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(stdout.lines().count(), 1);
        let result = Config::parse(&format!(r#"{{"version":1,"result":{stdout}}}"#)).unwrap();
        assert_eq!(
            result.extensions["result"]["effective_version"],
            "unrecognized"
        );
        assert_eq!(config(root).exists(), save);
    }
    assert!(Config::load(&config(root)).unwrap().game.is_some());
}
#[test]
fn unattended_incomplete_source_returns_usage_status_and_one_json_error_without_a_dialog() {
    let scratch = ScratchDirectory::new("SOURCE_SETUP_PROCESS");
    let output = command(&scratch.0).arg("--setup").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    let result = Config::parse(&format!(r#"{{"version":1,"result":{stdout}}}"#)).unwrap();
    assert_eq!(result.extensions["result"]["status"], "error");
    assert!(!config(&scratch.0).exists());
}

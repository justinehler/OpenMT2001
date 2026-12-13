//! First-run setup in one window. The player picks a game (an ISO, a disc
//! folder or an installed game) once, sees what was found, and presses one
//! button: no chain of alerts, and the window never stops responding while
//! a disc is read or files are copied.
//!
//! Two processes share the work. The setup process (the game's own, before it
//! opens its game window) keeps every decision that writes anything: copying,
//! patching, saving settings. The window process draws and asks; its worker
//! thread does every slow read. Lines of JSON over pipes join them
//! (`protocol`). If a window cannot be shown at all, setup carries on with its
//! classic dialogs.
mod copy;
mod dialogs;
mod font;
mod gpu;
mod inspect;
mod model;
mod protocol;
mod session;
mod view;
mod window;
mod worker;

pub(super) use dialogs::Adaptive;
use std::path::Path;

/// Set (to "1") in the window process.
pub(crate) const ENV: &str = "OPENMT2001_SETUP_ONBOARDING_WINDOW";
/// Set to anything to use the classic dialogs instead of the window.
const CLASSIC: &str = "OPENMT2001_SETUP_CLASSIC";

/// Whether setup tries the window first.
pub(super) fn enabled() -> bool {
    std::env::var_os(CLASSIC).is_none()
}

/// Starts the window process; used by `Adaptive` the first time a question
/// needs the person.
pub(super) fn open_window() -> Result<Box<dyn session::Link>, String> {
    session::open()
}

/// The window process's whole life: `Some` when this process was started as
/// the window, with the code it exits with.
pub(crate) fn window_process() -> Option<std::process::ExitCode> {
    if std::env::var_os(ENV).as_deref() != Some(std::ffi::OsStr::new("1")) {
        return None;
    }
    Some(match window::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}",
                crate::player_config::plain_error::plain(&error.to_string())
            );
            std::process::ExitCode::FAILURE
        }
    })
}

/// The last part of a path: the name the player recognises.
fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
/// A folder as the player would write it: their home as `~`, no `\\?\`.
fn compact(path: &Path) -> String {
    crate::player_config::setup_report::compact_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_process_only_starts_when_asked_to() {
        assert!(std::env::var_os(ENV).is_none());
        assert!(window_process().is_none());
    }

    #[test]
    fn names_and_places_read_the_way_players_write_them() {
        assert_eq!(
            display_name(Path::new("/games/Monopoly Tycoon.iso")),
            "Monopoly Tycoon.iso"
        );
        assert_eq!(display_name(Path::new("/")), "/");
        assert!(compact(Path::new("/data/OpenMT2001/game-data")).ends_with("game-data"));
    }
}

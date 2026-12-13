//! What the player reads when the game has to stop for good.
//!
//! A fatal stop (a dead worker thread, a broken protocol, an unrecoverable
//! device) first tries one emergency save of the running game, then ends with a
//! message that says the game stopped, why in one plain sentence, whether the
//! game was saved, and where the log is. It never ends with a bare black window
//! or a silent exit.
use std::{fmt, path::PathBuf};

/// What the emergency save of the running game achieved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rescue {
    /// No city was running, so there was nothing to save.
    NoGame,
    Saved(PathBuf),
    /// The save was tried and failed, or the game could not be asked to save.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    why: String,
    rescue: Rescue,
    /// A copy of this message written next to the player's data, if it could be.
    report: Option<PathBuf>,
}
impl Stopped {
    pub fn new(error: &str, rescue: Rescue) -> Self {
        Self {
            why: plain_reason(error),
            rescue,
            report: None,
        }
    }
    pub fn with_report(mut self, path: Option<PathBuf>) -> Self {
        self.report = path;
        self
    }
    /// Where the player finds the log on this system.
    fn log_line(&self) -> String {
        let log = if cfg!(windows) {
            "Log: %LOCALAPPDATA%\\OpenMT2001\\openmt2001.log"
        } else if cfg!(target_os = "macos") {
            "Log: ~/Library/Logs/OpenMT2001/openmt2001.log"
        } else {
            "Check the terminal output for the full log."
        };
        match &self.report {
            Some(path) => format!("{log}\nSaved this report to {}.", path.display()),
            None => log.to_owned(),
        }
    }
}
impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "OpenMT2001 stopped unexpectedly.")?;
        writeln!(f)?;
        writeln!(f, "{}", self.why)?;
        match &self.rescue {
            Rescue::NoGame => {}
            Rescue::Saved(path) => {
                writeln!(f)?;
                writeln!(
                    f,
                    "An emergency save was written to {}. Open Load Game from the main menu to continue.",
                    path.display()
                )?;
            }
            Rescue::Failed(error) => {
                writeln!(f)?;
                writeln!(
                    f,
                    "Couldn't write an emergency save ({error}). Your last autosave (if any) is still in your saves folder."
                )?;
            }
        }
        writeln!(f)?;
        write!(f, "{}", self.log_line())
    }
}
impl std::error::Error for Stopped {}

/// One plain sentence for the dialog. The raw error stays in the log.
///
/// Errors that already are whole sentences for the player (the drawing-surface
/// and graphics-device messages in `present.rs`) pass through unchanged.
pub fn plain_reason(error: &str) -> String {
    let error = error.trim();
    let first_line = error.lines().next().unwrap_or(error);
    let first_line = openmt2001::player_config::plain_error::without_build_paths(first_line);
    if already_plain(&first_line) {
        return first_line;
    }
    let detail: String = first_line.chars().take(200).collect();
    let lower = detail.to_ascii_lowercase();
    let cause = if lower.contains("disconnected")
        || lower.contains("closed channel")
        || lower.contains("worker")
    {
        "The simulation worker stopped unexpectedly"
    } else {
        "The game hit an unrecoverable error"
    };
    format!("{cause}: {detail}")
}

/// A message written for the player: a capitalised sentence that ends in a
/// full stop and does not read like a log line.
fn already_plain(text: &str) -> bool {
    let starts_like_prose = text.starts_with("The ") || text.starts_with("OpenMT2001 ");
    starts_like_prose && text.ends_with('.') && text.split_whitespace().count() >= 8
}

/// Save a copy of the message beside the player's data so there is a file to
/// find on every system.
pub fn write_report(message: &str) -> Option<PathBuf> {
    let directory = openmt2001::player_config::disc::data_directory()
        .ok()?
        .parent()?
        .to_owned();
    std::fs::create_dir_all(&directory).ok()?;
    let path = directory.join("last-stop.txt");
    openmt2001::durable_write::write(&path, message.as_bytes()).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_says_stopped_why_saved_and_where_the_log_is() {
        let stopped = Stopped::new(
            "Result worker disconnected",
            Rescue::Saved("/saves/Emergency save.sav".into()),
        );
        let text = stopped.to_string();
        assert!(
            text.starts_with("OpenMT2001 stopped unexpectedly."),
            "{text}"
        );
        assert!(text.contains("stopped unexpectedly: Result worker disconnected"));
        assert!(text.contains("emergency save was written to /saves/Emergency save.sav"));
        assert!(text.contains("log") || text.contains("Log:"), "{text}");
    }
    #[test]
    fn a_failed_emergency_save_is_said_plainly() {
        let text = Stopped::new(
            "Camera worker disconnected",
            Rescue::Failed("No space left on device".into()),
        )
        .to_string();
        assert!(text.contains("Couldn't write an emergency save (No space left on device)"));
        assert!(text.contains("last autosave"));
        assert!(!text.contains("emergency save was written"));
    }
    #[test]
    fn no_running_game_has_no_save_line() {
        let text = Stopped::new("device lost", Rescue::NoGame).to_string();
        assert!(!text.contains("saved") && !text.contains("save "), "{text}");
        assert!(text.contains("unrecoverable error: device lost"), "{text}");
    }
    /// The drawing-surface and graphics-device messages already say what to do;
    /// they are shown whole, not wrapped in a second sentence.
    #[test]
    fn messages_written_for_the_player_pass_through_whole() {
        for message in [
            "The graphics device stopped working (Device lost), so OpenMT2001 has to close. The game is autosaved regularly; the most recent autosave, if one was made, is autosave.sav in your profile's saves folder.".to_owned(),
            "The window's drawing surface was lost again right after OpenMT2001 created it anew, so the game has to close.".to_owned(),
        ] {
            assert_eq!(plain_reason(&message), message);
            let text = Stopped::new(&message, Rescue::NoGame).to_string();
            assert!(text.contains(&message) && !text.contains("unrecoverable error"), "{text}");
        }
    }
    #[test]
    fn build_paths_never_reach_the_player() {
        let reason = plain_reason(
            "worker failed at /home/x/.cargo/registry/src/index/y-1.0/src/lib.rs:12: closed channel",
        );
        assert!(
            !reason.contains("registry") && !reason.contains(".rs:"),
            "{reason}"
        );
    }
    #[test]
    fn long_or_multiline_errors_become_one_short_sentence() {
        let reason = plain_reason(&format!("first\nsecond {}", "x".repeat(500)));
        assert!(!reason.contains("second"));
        let long = plain_reason(&"y".repeat(500));
        assert!(long.chars().count() < 260);
    }
    #[test]
    fn the_report_names_its_file_when_one_was_written() {
        let text = Stopped::new("x", Rescue::NoGame)
            .with_report(Some("/data/OpenMT2001/last-stop.txt".into()))
            .to_string();
        assert!(text.contains("Saved this report to /data/OpenMT2001/last-stop.txt"));
    }
}

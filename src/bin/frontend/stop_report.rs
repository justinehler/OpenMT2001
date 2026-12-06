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
            "The log is %LOCALAPPDATA%\\OpenMT2001\\openmt2001.log."
        } else if cfg!(target_os = "macos") {
            "The log is ~/Library/Logs/OpenMT2001/openmt2001.log."
        } else {
            "The log is the terminal or launcher output that started the game."
        };
        match &self.report {
            Some(path) => format!("{log} This message is also saved in {}.", path.display()),
            None => log.to_owned(),
        }
    }
}
impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "OpenMT2001 has stopped.")?;
        writeln!(f)?;
        writeln!(f, "{}", self.why)?;
        match &self.rescue {
            Rescue::NoGame => {}
            Rescue::Saved(path) => {
                writeln!(f)?;
                writeln!(
                    f,
                    "Your game was saved just now to {}. Open Load Game from the main menu to carry on from it.",
                    path.display()
                )?;
            }
            Rescue::Failed(error) => {
                writeln!(f)?;
                writeln!(
                    f,
                    "Your game could not be saved before stopping ({error}). The last automatic save, if there is one, is still in your saves folder."
                )?;
            }
        }
        writeln!(f)?;
        write!(f, "{}", self.log_line())
    }
}
impl std::error::Error for Stopped {}

/// One plain sentence for the dialog. The raw error stays in the log.
pub fn plain_reason(error: &str) -> String {
    let error = error.trim();
    let first_line = error.lines().next().unwrap_or(error);
    let detail: String = first_line.chars().take(200).collect();
    let lower = detail.to_ascii_lowercase();
    let cause = if lower.contains("disconnected")
        || lower.contains("closed channel")
        || lower.contains("worker")
    {
        "A part of the game that runs your city stopped working"
    } else if lower.contains("surface") || lower.contains("device") || lower.contains("gpu") {
        "Your graphics card or its driver stopped answering"
    } else {
        "The game met an error it cannot carry on from"
    };
    format!("{cause}: {detail}")
}

/// Show `message` to a player who launched from the desktop. Linux has no
/// system message box, so the usual helpers are tried and, with none, the
/// text stays on standard error (already printed by the caller).
pub fn show(message: &str) {
    #[cfg(windows)]
    crate::windows_log::show_error(message);
    #[cfg(target_os = "macos")]
    openmt2001::player_config::native::show_error(message);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        use std::process::{Command, Stdio};
        let attempts: [(&str, Vec<&str>); 3] = [
            (
                "zenity",
                vec![
                    "--error",
                    "--no-markup",
                    "--title",
                    "OpenMT2001",
                    "--text",
                    message,
                ],
            ),
            ("kdialog", vec!["--title", "OpenMT2001", "--error", message]),
            ("xmessage", vec!["-center", message]),
        ];
        for (program, args) in attempts {
            let shown = Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .status()
                .is_ok_and(|status| status.success() || status.code() == Some(1));
            if shown {
                return;
            }
        }
    }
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
        assert!(text.starts_with("OpenMT2001 has stopped."), "{text}");
        assert!(text.contains("stopped working: Result worker disconnected"));
        assert!(text.contains("saved just now to /saves/Emergency save.sav"));
        assert!(text.contains("The log is"), "{text}");
    }
    #[test]
    fn a_failed_emergency_save_is_said_plainly() {
        let text = Stopped::new(
            "Camera worker disconnected",
            Rescue::Failed("No space left on device".into()),
        )
        .to_string();
        assert!(text.contains("could not be saved before stopping (No space left on device)"));
        assert!(text.contains("last automatic save"));
        assert!(!text.contains("saved just now"));
    }
    #[test]
    fn no_running_game_has_no_save_line() {
        let text = Stopped::new("device lost", Rescue::NoGame).to_string();
        assert!(!text.contains("saved") && !text.contains("save "), "{text}");
        assert!(text.contains("graphics card"));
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
        assert!(text.contains("also saved in /data/OpenMT2001/last-stop.txt"));
    }
}

//! The two sides of setup talk in single JSON lines: the window process draws
//! and asks, the setup process (the game's own process) checks, copies and
//! decides. Nothing here is ever executed: paths are data, and a line that is
//! too long or does not parse is dropped.
use serde::{Deserialize, Serialize};
use std::{io::BufRead, path::PathBuf};

/// A line longer than this is not a message of ours.
pub(super) const MAX_LINE: u64 = 64 * 1024;

/// From the setup process to the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub(in crate::player_config::native) enum ToWindow {
    /// What setup is doing now, before any copying can be measured.
    Phase {
        text: String,
    },
    Progress {
        done: u64,
        total: u64,
        file: String,
    },
    /// The attempt failed: back to the form, with these words in a banner.
    Problem {
        text: String,
    },
    /// Setup is finished; the window can close.
    Close,
}

/// From the window to the setup process.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub(in crate::player_config::native) enum FromWindow {
    /// The window is on screen and drawing.
    Ready,
    /// The person chose a source and pressed the main button.
    Install {
        source: PathBuf,
        patch: Option<PathBuf>,
        destination: Option<PathBuf>,
    },
    /// Technical text for `setup.log`, never for the screen.
    Log { text: String },
    /// The person closed the window or pressed Cancel.
    Cancel,
}

pub(super) fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

/// Reads one bounded line; `None` at the end of the stream or on a read error.
/// A line that is too long is skipped to its end and read as `Some("")`.
pub(super) fn read_line(reader: &mut impl BufRead) -> Option<String> {
    let mut line = Vec::new();
    let read = std::io::Read::take(&mut *reader, MAX_LINE + 1)
        .read_until(b'\n', &mut line)
        .ok()?;
    if read == 0 {
        return None;
    }
    if line.len() as u64 > MAX_LINE {
        // Drop the rest of an over-long line.
        let mut rest = Vec::new();
        while !line.ends_with(b"\n") {
            rest.clear();
            if reader.read_until(b'\n', &mut rest).ok()? == 0 {
                return None;
            }
            line = rest.clone();
        }
        return Some(String::new());
    }
    Some(String::from_utf8_lossy(&line).trim().to_owned())
}

pub(super) fn decode<'a, T: Deserialize<'a>>(line: &'a str) -> Option<T> {
    serde_json::from_str(line).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_as_single_lines() {
        let install = FromWindow::Install {
            source: "/games/Monopoly Tycoon.iso".into(),
            patch: Some("/games/mtpatch1_4.exe".into()),
            destination: None,
        };
        let line = encode(&install);
        assert_eq!(line.matches('\n').count(), 1);
        assert_eq!(decode::<FromWindow>(line.trim()), Some(install));
        let progress = ToWindow::Progress {
            done: 5,
            total: 9,
            file: "max/archive.bin".into(),
        };
        assert_eq!(decode::<ToWindow>(encode(&progress).trim()), Some(progress));
        assert!(encode(&ToWindow::Close).contains("\"t\":\"close\""));
    }

    #[test]
    fn a_line_that_is_not_ours_is_dropped() {
        assert_eq!(decode::<FromWindow>("not json"), None);
        assert_eq!(decode::<ToWindow>("{\"t\":\"launch_rockets\"}"), None);
    }

    #[test]
    fn reading_stops_at_the_end_and_skips_over_long_lines() {
        let mut data = b"{\"t\":\"ready\"}\n".to_vec();
        data.extend(std::iter::repeat_n(b'x', MAX_LINE as usize + 10));
        data.extend(b"\n{\"t\":\"cancel\"}\n");
        let mut reader = std::io::BufReader::new(&data[..]);
        assert_eq!(read_line(&mut reader).as_deref(), Some("{\"t\":\"ready\"}"));
        assert_eq!(read_line(&mut reader).as_deref(), Some(""));
        assert_eq!(
            read_line(&mut reader).as_deref(),
            Some("{\"t\":\"cancel\"}")
        );
        assert_eq!(read_line(&mut reader), None);
    }
}

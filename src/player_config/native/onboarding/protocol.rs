//! The two sides of setup talk in single JSON lines: the window process draws
//! and asks, the setup process (the game's own process) checks, copies and
//! decides. Nothing here is ever executed: paths are data, and a line that is
//! too long or does not parse is dropped.
use serde::{Deserialize, Serialize};
use std::{
    io::BufRead,
    path::{Path, PathBuf},
};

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
        #[serde(with = "lossless_path")]
        source: PathBuf,
        #[serde(with = "lossless_path::optional", default)]
        patch: Option<PathBuf>,
        #[serde(with = "lossless_path::optional", default)]
        destination: Option<PathBuf>,
        /// The language folder chosen in the window ("gb"), when it shows one.
        #[serde(default)]
        locale: Option<String>,
    },
    /// Technical text for `setup.log`, never for the screen.
    Log { text: String },
    /// The person closed the window or pressed Cancel.
    Cancel,
}

/// One message as a single line, or `None` when it cannot be written as JSON.
/// Never an empty line: the other side would wait for an answer that was
/// never sent.
pub(super) fn encode<T: Serialize>(message: &T) -> Option<String> {
    let mut line = serde_json::to_string(message).ok()?;
    line.push('\n');
    Some(line)
}

/// Paths in messages. A path is usually text, and then it is plain JSON text,
/// but on Linux a file name can be any bytes and on Windows any 16-bit units;
/// JSON text cannot carry those, and `serde` refuses such a path outright. A
/// path that is not text is sent as its raw units instead, so the other side
/// gets back exactly the file the person chose.
mod lossless_path {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Wire {
        Text(String),
        /// The bytes of a Unix path that is not UTF-8.
        Bytes {
            bytes: Vec<u8>,
        },
        /// The 16-bit units of a Windows path that is not valid UTF-16.
        Wide {
            wide: Vec<u16>,
        },
    }

    fn to_wire(path: &Path) -> Wire {
        if let Some(text) = path.to_str() {
            return Wire::Text(text.to_owned());
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;
            Wire::Bytes {
                bytes: path.as_os_str().as_bytes().to_vec(),
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt as _;
            Wire::Wide {
                wide: path.as_os_str().encode_wide().collect(),
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            Wire::Text(path.to_string_lossy().into_owned())
        }
    }

    fn from_wire(wire: Wire) -> Result<PathBuf, &'static str> {
        match wire {
            Wire::Text(text) => Ok(PathBuf::from(text)),
            #[cfg(unix)]
            Wire::Bytes { bytes } => {
                use std::os::unix::ffi::OsStringExt as _;
                Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
            }
            #[cfg(windows)]
            Wire::Wide { wide } => {
                use std::os::windows::ffi::OsStringExt as _;
                Ok(PathBuf::from(std::ffi::OsString::from_wide(&wide)))
            }
            #[allow(unreachable_patterns)]
            _ => Err("a path in another system's spelling"),
        }
    }

    pub fn serialize<S: serde::Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        to_wire(path).serialize(serializer)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<PathBuf, D::Error> {
        from_wire(Wire::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }

    /// The same for `Option<PathBuf>`.
    pub mod optional {
        use super::*;

        pub fn serialize<S: serde::Serializer>(
            path: &Option<PathBuf>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            path.as_deref().map(to_wire).serialize(serializer)
        }
        pub fn deserialize<'de, D: serde::Deserializer<'de>>(
            deserializer: D,
        ) -> Result<Option<PathBuf>, D::Error> {
            Option::<Wire>::deserialize(deserializer)?
                .map(from_wire)
                .transpose()
                .map_err(serde::de::Error::custom)
        }
    }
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
            locale: Some("gb".into()),
        };
        let line = encode(&install).unwrap();
        assert_eq!(line.matches('\n').count(), 1);
        assert_eq!(decode::<FromWindow>(line.trim()), Some(install));
        // A line without a language is still a decision: the copy's own is used.
        assert_eq!(
            decode::<FromWindow>(
                "{\"t\":\"install\",\"source\":\"/g\",\"patch\":null,\"destination\":null}"
            ),
            Some(FromWindow::Install {
                source: "/g".into(),
                patch: None,
                destination: None,
                locale: None,
            })
        );
        let progress = ToWindow::Progress {
            done: 5,
            total: 9,
            file: "max/archive.bin".into(),
        };
        assert_eq!(
            decode::<ToWindow>(encode(&progress).unwrap().trim()),
            Some(progress)
        );
        assert!(
            encode(&ToWindow::Close)
                .unwrap()
                .contains("\"t\":\"close\"")
        );
    }

    /// A Linux file name is any bytes but `/` and NUL, and not always UTF-8
    /// (an old archive, a disc ripped under another locale). It used to be
    /// written as an empty line, which left the window waiting on a progress
    /// screen for a setup that never heard the choice.
    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_reaches_setup_byte_for_byte() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};
        let odd = |bytes: &[u8]| PathBuf::from(OsStr::from_bytes(bytes));
        let source_bytes = [b"/games/".as_slice(), b"Tycoon ", &[0xe9, 0xff], b".iso"].concat();
        let install = FromWindow::Install {
            source: odd(&source_bytes),
            patch: Some(odd(
                &[b"/patches/".as_slice(), b"p1", &[0x80], b".exe"].concat()
            )),
            destination: Some(odd(&[b"/data/caf".as_slice(), &[0xe9], b"/game"].concat())),
            locale: None,
        };
        let line = encode(&install).expect("a path that is not text is still a message");
        assert!(
            line.len() > 1 && line.matches('\n').count() == 1,
            "one real line: {line:?}"
        );
        let heard = decode::<FromWindow>(line.trim()).expect("setup can read it");
        assert_eq!(heard, install);
        let FromWindow::Install { source, .. } = heard else {
            panic!()
        };
        assert_eq!(source.as_os_str().as_bytes(), source_bytes.as_slice());
    }

    #[test]
    fn ordinary_paths_stay_plain_text_and_missing_ones_stay_missing() {
        let install = FromWindow::Install {
            source: "/games/Monopoly Tycoon.iso".into(),
            patch: None,
            destination: None,
            locale: None,
        };
        let line = encode(&install).unwrap();
        assert!(
            line.contains("\"source\":\"/games/Monopoly Tycoon.iso\""),
            "{line}"
        );
        assert!(line.contains("\"patch\":null"), "{line}");
        // A line from a window that leaves the optional paths out reads the same.
        let short = "{\"t\":\"install\",\"source\":\"/g.iso\"}";
        assert_eq!(
            decode::<FromWindow>(short),
            Some(FromWindow::Install {
                source: "/g.iso".into(),
                patch: None,
                destination: None,
                locale: None,
            })
        );
        // A path spelled for another system is dropped, not guessed at.
        #[cfg(unix)]
        assert_eq!(
            decode::<FromWindow>("{\"t\":\"install\",\"source\":{\"wide\":[65]}}"),
            None
        );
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

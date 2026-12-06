//! Plain words for a setup failure. One builder shapes every failure message:
//! what was chosen, what is wrong in a sentence a person understands, and what
//! to do next. The technical text (file names inside the game, raw errors)
//! travels beside the message and goes to `setup.log`, never to the dialog.
use super::content;
use std::{fmt, io, path::Path};

/// A failure ready to show. `technical` is for the log and the terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    pub technical: String,
}
impl Problem {
    /// `picked` is what the person chose, when they chose something.
    pub fn new(picked: Option<&str>, wrong: &str, next: &str, technical: String) -> Self {
        let message = match picked {
            Some(name) => format!("You chose '{name}'.\n\n{wrong}\n\n{next}"),
            None => format!("{wrong}\n\n{next}"),
        };
        Self { message, technical }
    }
}

/// The name a person knows a chosen file or folder by, kept short enough for
/// a narrow dialog.
pub fn short_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
    clip(&name, 30)
}
/// Control characters would break a dialog's layout; a long name keeps both
/// ends, because the end is usually what tells files apart.
fn clip(text: &str, limit: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let length = text.chars().count();
    if length <= limit {
        return text;
    }
    let head: String = text.chars().take(limit / 2 - 1).collect();
    let tail: String = text.chars().skip(length - limit / 2).collect();
    format!("{head}…{tail}")
}

/// Why a chosen game folder, disc folder or disc image cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// A folder with no game and no disc in it.
    NoGame,
    /// Installer or patch pieces, not the whole game.
    InstallerPieces,
    /// A file that is not a disc image, or one that is damaged.
    NotAnImage,
    /// A disc image that stops early, such as an interrupted download.
    CutShort,
    /// A disc image in a format setup does not read.
    ImageFormat,
    /// A shortcut (symbolic link) or other special entry, by name.
    Link(String),
    /// Files the game needs are absent. `disc` is true for a disc or image.
    Missing {
        files: Vec<String>,
        disc: bool,
    },
    /// An installed game from the original installer's Minimum setup type: it
    /// keeps the scene archive (`max`) on the disc.
    MinimumInstall,
    Unreadable,
    Gone,
    /// A disc layout setup refuses (too many entries, doubled names).
    Unusual,
    Other,
}

/// A shortcut inside a disc folder; names the entry for the person.
#[derive(Debug)]
pub(super) struct Link(pub String);
impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Disc folders must not contain symlinks or special files: {}",
            self.0
        )
    }
}
impl std::error::Error for Link {}

/// Files absent from a disc, named relative to the disc.
#[derive(Debug)]
pub(super) struct MissingFiles(pub Vec<String>);
impl fmt::Display for MissingFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Incomplete disc: missing {}", self.0.join(", "))
    }
}
impl std::error::Error for MissingFiles {}

/// Maps a disc or image error to the cause a person can act on. The raw
/// messages come from the disc reader and the ISO reader; each known one has a
/// test that produces it from a real (invented) source.
pub fn classify(error: &io::Error) -> Cause {
    if let Some(inner) = error.get_ref() {
        if let Some(link) = inner.downcast_ref::<Link>() {
            return Cause::Link(link.0.clone());
        }
        if let Some(missing) = inner.downcast_ref::<MissingFiles>() {
            return Cause::Missing {
                files: missing.0.clone(),
                disc: true,
            };
        }
    }
    let text = error.to_string();
    let has = |part: &str| text.contains(part);
    match error.kind() {
        io::ErrorKind::PermissionDenied => return Cause::Unreadable,
        // A raw OS "not found" means the chosen file is not there; the disc
        // reader's own not-found errors carry a message of their own.
        io::ErrorKind::NotFound if error.raw_os_error().is_some() => return Cause::Gone,
        io::ErrorKind::NotFound => {
            return Cause::Missing {
                files: Vec::new(),
                disc: true,
            };
        }
        io::ErrorKind::UnexpectedEof => return Cause::NotAnImage,
        _ => {}
    }
    if has("data1.hdr was not found") {
        Cause::NoGame
    } else if has("exceeds image bounds") || has("exceeds volume bounds") {
        Cause::CutShort
    } else if has("ISO volume descriptor")
        || has("no primary volume")
        || has("invalid ISO root")
        || has("short ISO")
        || has("byte-order copies")
    {
        Cause::NotAnImage
    } else if has("raw 2352-byte") || has("2048-byte ISO logical blocks") || has("multi-volume") {
        Cause::ImageFormat
    } else if has("Incomplete disc") {
        Cause::Missing {
            files: Vec::new(),
            disc: true,
        }
    } else if has("limit exceeded")
        || has("Duplicate planned path")
        || has("collision")
        || has("Ambiguous")
        || has("Non-Unicode")
        || has("Unsafe disc filename")
        || has("Reserved disc filename")
        || has("Too many disc entries")
        || has("unsupported")
    {
        Cause::Unusual
    } else {
        Cause::Other
    }
}

/// What a person is told about a Minimum install, and what to do about it.
const MINIMUM_WRONG: &str =
    "This looks like a Minimum install: the original installer left part of the game on the disc.";
const MINIMUM_NEXT: &str = "Choose your game disc or its ISO file instead (it has everything).";

const WHERE_TO_LOOK: &str = "Choose the folder where the game is installed, the folder of the game disc, or an ISO file of the disc.";

/// The one failure message for a chosen source.
pub fn explain(picked: &Path, cause: &Cause, technical: String) -> Problem {
    let name = short_name(picked);
    let thing = if picked.is_dir() { "folder" } else { "file" };
    let (wrong, next): (String, String) = match cause {
        Cause::NoGame => (
            "This folder does not look like Monopoly Tycoon.".into(),
            WHERE_TO_LOOK.into(),
        ),
        Cause::InstallerPieces => (
            "This folder has installer or patch pieces, not the whole game.".into(),
            WHERE_TO_LOOK.into(),
        ),
        Cause::NotAnImage => (
            "This file is not a game disc image, or it is damaged.".into(),
            "If you downloaded it, it may have been cut short: download it again. Otherwise choose the ISO file of your game disc.".into(),
        ),
        Cause::CutShort => (
            "This disc image looks cut short or damaged.".into(),
            "If you downloaded it, download it again. Otherwise choose another ISO file of the disc.".into(),
        ),
        Cause::ImageFormat => (
            "Setup cannot read this kind of disc image.".into(),
            "Choose a standard ISO file of the disc, or the folder of the disc.".into(),
        ),
        Cause::Link(entry) => (
            format!(
                "This folder contains a shortcut (link) that setup cannot read: '{}'.",
                clip(entry, 24)
            ),
            "Copy the game or disc into a normal folder, or choose an ISO file.".into(),
        ),
        Cause::Missing { files, disc } => missing_words(files, *disc),
        Cause::MinimumInstall => (MINIMUM_WRONG.into(), MINIMUM_NEXT.into()),
        Cause::Unreadable => (
            format!("Setup is not allowed to read this {thing}."),
            "Choose another one, or change who may open it and try again.".into(),
        ),
        Cause::Gone => (
            format!("Setup cannot find this {thing} any more."),
            "It may have moved, or a disc or drive may have been removed. Choose it again.".into(),
        ),
        Cause::Unusual => (
            format!("Setup cannot read this {thing}: it is laid out in an unexpected way."),
            "Choose the installed game folder, or an ISO file of the original disc.".into(),
        ),
        Cause::Other => (
            format!("Setup could not read this {thing} as a game."),
            format!("{WHERE_TO_LOOK} More detail is in setup.log."),
        ),
    };
    Problem::new(Some(&name), &wrong, &next, technical)
}

/// The sentence for absent files: one to three by name, more by folder.
fn missing_words(files: &[String], disc: bool) -> (String, String) {
    let whole = if disc { "This disc" } else { "This folder" };
    let base = |path: &String| path.rsplit('/').next().unwrap_or(path).to_owned();
    let wrong = match files {
        [] => format!("{whole} is incomplete: part of it is missing."),
        [one] => format!("{whole} is missing a game file: {}.", base(one)),
        [a, b] => format!(
            "{whole} is missing 2 game files: {} and {}.",
            base(a),
            base(b)
        ),
        [a, b, c] => format!(
            "{whole} is missing 3 game files: {}, {} and {}.",
            base(a),
            base(b),
            base(c)
        ),
        many => {
            let mut areas: Vec<&str> = Vec::new();
            for file in many {
                let label = content::area_label(file);
                if !areas.contains(&label) {
                    areas.push(label);
                }
            }
            let areas = match areas.as_slice() {
                [one] => (*one).to_owned(),
                [a, b] => format!("{a} and {b}"),
                _ => "several folders".into(),
            };
            format!(
                "{whole} is missing {} game files, in {areas}, such as {}.",
                many.len(),
                base(&many[0])
            )
        }
    };
    let next = if disc {
        "Copy the whole disc again, or choose an ISO file of it."
    } else {
        "Choose the folder where the game is installed, or use the game disc or an ISO file."
    };
    (wrong, next.into())
}

/// A saved or copied game that fails the engine's own check.
pub fn explain_files(missing: &[String], technical: String) -> Problem {
    if content::only_scene_files(missing) {
        return Problem::new(None, MINIMUM_WRONG, MINIMUM_NEXT, technical);
    }
    let (wrong, next) = missing_words(missing, false);
    Problem::new(None, &wrong, &next, technical)
}

/// Words for the engine's startup check of a game folder (`GamePaths::validate`),
/// which reports the first thing it cannot use.
pub fn explain_validation(error: &str) -> Problem {
    let first = error.lines().next().unwrap_or(error);
    let technical = error.to_owned();
    let missing = ["Missing file: '", "Missing folder: '"]
        .iter()
        .find_map(|prefix| first.strip_prefix(prefix))
        .and_then(|rest| rest.split("'. ").next());
    let (wrong, next) = if let Some(path) = missing {
        (
            format!("Part of the game is missing: {}.", part_label(path)),
            "Choose the folder where the game is installed, or use the game disc or an ISO file."
                .to_owned(),
        )
    } else if let Some(rest) = first.strip_prefix("OpenMT2001 cannot use '") {
        let name = short_name(Path::new(rest.split('\'').next().unwrap_or("")));
        (
            format!("The game file '{name}' is damaged or is not the file the game expects."),
            "Copy it again from your own full copy of the game, or choose another folder, disc or ISO file.".to_owned(),
        )
    } else {
        (
            "Setup could not use these game files.".to_owned(),
            format!("{WHERE_TO_LOOK} More detail is in setup.log."),
        )
    };
    Problem::new(None, &wrong, &next, technical)
}
/// What a person calls the part of the game a path belongs to.
fn part_label(path: &str) -> String {
    let parts: Vec<String> = path
        .split(['/', '\\'])
        .map(str::to_ascii_lowercase)
        .collect();
    let has = |name: &str| parts.iter().any(|part| part == name);
    if parts.last().is_some_and(|name| name == "mc.exe") {
        "the game program (mc.exe)".into()
    } else if has("scripts") {
        "the scripts folder".into()
    } else if has("max") {
        "the max folder".into()
    } else if has("parameters") {
        "the parameters folder".into()
    } else if has("language") {
        "the language folder".into()
    } else if has("gamedata") || has("standard") {
        "the gamedata folder".into()
    } else {
        format!("'{}'", short_name(Path::new(path)))
    }
}

/// Separates the words from the technical text when a failure travels as a
/// plain `String` through the setup steps.
const SEPARATOR: char = '\u{1f}';
impl Problem {
    /// The failure as a `String` error. `from_error` restores it.
    pub fn into_error(self) -> String {
        format!("{}{SEPARATOR}{}", self.message, self.technical)
    }
    /// Words for any setup error string: one made by `into_error`, or a raw
    /// message from a step that does not build a `Problem` itself.
    pub fn from_error(error: &str) -> Self {
        match error.split_once(SEPARATOR) {
            Some((message, technical)) => Self {
                message: message.to_owned(),
                technical: technical.to_owned(),
            },
            None => explain_runtime(error),
        }
    }
}

/// Words for the failures of the copy and check steps.
pub fn explain_runtime(error: &str) -> Problem {
    let inner = [
        "Disc extraction did not finish: ",
        "Patch overlay did not finish: ",
    ]
    .iter()
    .find_map(|prefix| error.strip_prefix(prefix))
    .unwrap_or(error);
    if inner.starts_with("Missing file: '")
        || inner.starts_with("Missing folder: '")
        || inner.starts_with("OpenMT2001 cannot use '")
    {
        return explain_validation(inner);
    }
    if let Some(names) = inner.strip_prefix("Incomplete disc: missing ") {
        let files: Vec<String> = names.split(", ").map(str::to_owned).collect();
        let (wrong, next) = missing_words(&files, true);
        return Problem::new(None, &wrong, &next, error.to_owned());
    }
    let kept = "Your original files were not changed.";
    let (wrong, next) = if inner.contains("Not enough free disk space") {
        (
            "There is not enough free disk space for the copy.".to_owned(),
            format!("Free some space or choose another place for the copy, then try again. {kept}"),
        )
    } else if inner.contains("verification failed")
        || inner.contains("Source truncated")
        || inner.contains("Source changed")
        || inner.contains("Extracted size differs")
    {
        (
            "A file changed or was damaged while it was copied.".to_owned(),
            format!(
                "Try again. If it keeps happening, copy the disc again or choose an ISO file. {kept}"
            ),
        )
    } else {
        (
            "Setup could not finish copying or saving the game files.".to_owned(),
            format!("Try again. {kept} More detail is in setup.log."),
        )
    };
    Problem::new(None, &wrong, &next, error.to_owned())
}

/// A patch file that setup cannot use. The raw reason stays in the log.
pub fn explain_patch(picked: &Path, error: &str) -> Problem {
    let name = short_name(picked);
    let unreadable = error.contains("not a regular file")
        || error.contains("exceeds size limit")
        || error.contains("unknown patch")
        || error.contains("no supported embedded");
    let (wrong, next) = if unreadable {
        (
            "That file is not a Monopoly Tycoon patch.".to_owned(),
            "A patch is a file such as mtpatch1_4.exe. Choose another file, or continue without a patch.".to_owned(),
        )
    } else {
        (
            "Setup could not read that patch file.".to_owned(),
            "Choose another file, or continue without a patch. More detail is in setup.log."
                .to_owned(),
        )
    };
    Problem::new(Some(&name), &wrong, &next, error.to_owned())
}

/// Shared by the dialog tests: how many lines a text takes in a narrow dialog.
#[cfg(test)]
pub(crate) mod tests_support {
    pub(crate) fn lines(text: &str, columns: usize) -> usize {
        super::tests::lines(text, columns)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A narrow Linux dialog wraps near 28 columns and has room for about 14
    /// lines; the footer the retry dialog adds takes 3 of them.
    pub(crate) fn lines(text: &str, columns: usize) -> usize {
        text.split('\n')
            .map(|paragraph| {
                let (mut lines, mut used) = (1, 0);
                for word in paragraph.split_whitespace() {
                    let mut length = word.chars().count();
                    if used > 0 && used + 1 + length <= columns {
                        used += 1 + length;
                        continue;
                    }
                    if used > 0 {
                        lines += 1;
                    }
                    while length > columns {
                        lines += 1;
                        length -= columns;
                    }
                    used = length;
                }
                lines
            })
            .sum()
    }

    #[test]
    fn every_cause_gives_what_was_chosen_what_is_wrong_and_what_to_do() {
        let folder = tempfile::tempdir().unwrap();
        let picked = folder
            .path()
            .join("Downloads of the very long name that goes on");
        std::fs::create_dir(&picked).unwrap();
        for cause in [
            Cause::NoGame,
            Cause::InstallerPieces,
            Cause::NotAnImage,
            Cause::CutShort,
            Cause::ImageFormat,
            Cause::Link("a-shortcut-with-a-name-that-is-far-too-long-to-show".into()),
            Cause::Missing {
                files: vec!["scripts/DEFAULT/ai.lua".into()],
                disc: true,
            },
            Cause::Missing {
                files: (0..30)
                    .map(|n| format!("Standard/fonts/file{n}.tab"))
                    .collect(),
                disc: false,
            },
            Cause::MinimumInstall,
            Cause::Unreadable,
            Cause::Gone,
            Cause::Unusual,
            Cause::Other,
        ] {
            let problem = explain(&picked, &cause, "technical detail".into());
            let message = &problem.message;
            assert!(message.starts_with("You chose '"), "{cause:?}");
            assert_eq!(message.matches("\n\n").count(), 2, "{cause:?}: {message}");
            assert!(!message.contains("technical"), "{cause:?}");
            for developer in [
                "data1",
                "hdr",
                "ISO volume",
                "buffer",
                "symlink",
                "Rust",
                "os error",
            ] {
                assert!(!message.contains(developer), "{cause:?}: {message}");
            }
            assert!(
                lines(message, 28) <= 11,
                "{cause:?}: {} lines\n{message}",
                lines(message, 28)
            );
            assert_eq!(problem.technical, "technical detail");
        }
    }

    #[test]
    fn a_minimum_install_is_named_for_what_it_is_and_points_to_the_disc() {
        let picked = Path::new("/invented/Games/Tycoon");
        let chosen = explain(picked, &Cause::MinimumInstall, "detail".into()).message;
        assert!(chosen.starts_with("You chose 'Tycoon'."), "{chosen}");
        for part in [
            "This looks like a Minimum install: the original installer left part of the game on the disc.",
            "Choose your game disc or its ISO file instead (it has everything).",
        ] {
            assert!(chosen.contains(part), "{chosen}");
        }
        // Without a pick (the check after one) the words are the same.
        let scene = [
            "max/archive.DIR".to_owned(),
            "max/archive.bin".to_owned(),
            "max/BuildEditorModels/BuildFile.dat".to_owned(),
        ];
        for files in [&scene[..], &scene[..1]] {
            let plain = explain_files(files, "detail".into());
            assert!(chosen.ends_with(&plain.message), "{}", plain.message);
            assert_eq!(plain.technical, "detail");
            for developer in ["archive", "BuildFile", "missing"] {
                assert!(!plain.message.contains(developer), "{}", plain.message);
            }
        }
        // Anything else missing keeps the plain list of files.
        let other = explain_files(
            &["scripts/MAPS/intromap.lua".to_owned(), scene[0].clone()],
            String::new(),
        );
        assert!(
            other.message.contains("missing 2 game files"),
            "{}",
            other.message
        );
        assert!(!other.message.contains("Minimum"));
    }

    #[test]
    fn the_chosen_name_is_short_and_safe_to_show() {
        assert_eq!(short_name(Path::new("/a/b/Game")), "Game");
        let long = short_name(Path::new(&format!("/a/{}.iso", "x".repeat(200))));
        assert!(long.chars().count() <= 30, "{long}");
        assert!(long.ends_with(".iso") && long.contains('…'));
        assert_eq!(clip("tab\there\nnewline", 30), "tab here newline");
    }

    #[test]
    fn each_known_disc_error_has_a_person_level_cause() {
        let invalid = |text: &str| io::Error::new(io::ErrorKind::InvalidData, text.to_owned());
        let cases = [
            (
                invalid("Unknown or incomplete source: data1.hdr was not found"),
                Cause::NoGame,
            ),
            (
                io::Error::from(io::ErrorKind::UnexpectedEof),
                Cause::NotAnImage,
            ),
            (invalid("invalid ISO volume descriptor"), Cause::NotAnImage),
            (invalid("ISO has no primary volume"), Cause::NotAnImage),
            (invalid("invalid ISO root record"), Cause::NotAnImage),
            (invalid("ISO volume exceeds image bounds"), Cause::CutShort),
            (invalid("ISO extent exceeds volume bounds"), Cause::CutShort),
            (
                invalid(
                    "raw 2352-byte-sector images are unsupported; supply a 2048-byte-sector ISO",
                ),
                Cause::ImageFormat,
            ),
            (
                invalid("only 2048-byte ISO logical blocks are supported"),
                Cause::ImageFormat,
            ),
            (
                invalid("multi-volume ISO sets are unsupported"),
                Cause::ImageFormat,
            ),
            (invalid("Disc entry count limit exceeded"), Cause::Unusual),
            (invalid("Duplicate planned path"), Cause::Unusual),
            (invalid("Ambiguous disc filenames"), Cause::Unusual),
            (invalid("Non-Unicode disc filename"), Cause::Unusual),
            (invalid("Disc file/directory collision"), Cause::Unusual),
            (
                io::Error::from(io::ErrorKind::PermissionDenied),
                Cause::Unreadable,
            ),
            (io::Error::from_raw_os_error(2), Cause::Gone),
            (invalid("something nobody wrote down"), Cause::Other),
        ];
        for (error, cause) in cases {
            assert_eq!(classify(&error), cause, "{error}");
        }
        assert_eq!(
            classify(&io::Error::new(
                io::ErrorKind::NotFound,
                "Missing disc file: max/archive.bin"
            )),
            Cause::Missing {
                files: Vec::new(),
                disc: true
            }
        );
        assert_eq!(
            classify(&io::Error::new(
                io::ErrorKind::InvalidData,
                Link("shortcut".into())
            )),
            Cause::Link("shortcut".into())
        );
        assert_eq!(
            classify(&io::Error::new(
                io::ErrorKind::NotFound,
                MissingFiles(vec!["scripts/DEFAULT/ai.lua".into()])
            )),
            Cause::Missing {
                files: vec!["scripts/DEFAULT/ai.lua".into()],
                disc: true
            }
        );
    }

    #[test]
    fn missing_files_are_named_few_and_counted_many() {
        let names = |n: usize| -> Vec<String> {
            (0..n)
                .map(|i| format!("Standard/roadtextures/road_{i}.tga"))
                .collect()
        };
        let one = explain_files(&names(1), String::new()).message;
        assert!(one.contains("a game file: road_0.tga."), "{one}");
        let three = explain_files(&names(3), String::new()).message;
        assert!(
            three.contains("3 game files: road_0.tga, road_1.tga and road_2.tga"),
            "{three}"
        );
        let many = explain_files(&names(18), String::new()).message;
        assert!(
            many.contains("18 game files, in the gamedata folder, such as road_0.tga"),
            "{many}"
        );
        assert!(!many.contains("road_5"), "{many}");
        let mut mixed = names(3);
        mixed.extend(["scripts/DEFAULT/ai.lua".into(), "max/archive.bin".into()]);
        let mixed = explain_files(&mixed, String::new()).message;
        assert!(
            mixed.contains("5 game files, in several folders"),
            "{mixed}"
        );
        let two_areas = explain_files(
            &[
                "scripts/a.lua".into(),
                "scripts/b.lua".into(),
                "max/c".into(),
                "max/d".into(),
            ],
            String::new(),
        )
        .message;
        assert!(
            two_areas.contains("the scripts folder and the max folder"),
            "{two_areas}"
        );
    }

    #[test]
    fn the_startup_check_is_explained_without_paths_or_internal_words() {
        let missing = explain_validation(
            "Missing folder: '/home/me/Games/Monopoly/parameters'. Select the complete extracted or installed game folder.\nGame version: could not be read. Recognized original versions: 1.0, 1.2, 1.3, 1.4.",
        );
        assert!(
            missing
                .message
                .contains("Part of the game is missing: the parameters folder."),
            "{}",
            missing.message
        );
        assert!(!missing.message.contains("/home"), "{}", missing.message);
        assert!(
            !missing.message.contains("Recognized"),
            "{}",
            missing.message
        );
        assert!(missing.technical.contains("/home/me/Games"));
        let damaged = explain_validation(
            "OpenMT2001 cannot use '/home/me/Games/Monopoly/mc.exe': bad header. Re-copy this file from your complete original game, or choose another installed game folder or disc in setup. Your original files have not been changed.",
        );
        assert!(
            damaged.message.contains("'mc.exe' is damaged"),
            "{}",
            damaged.message
        );
        assert!(!damaged.message.contains("bad header"));
        let other = explain_validation("Intro map must be in scripts/MAPS");
        assert!(
            other.message.contains("could not use these game files"),
            "{}",
            other.message
        );
        assert!(!other.message.contains("Intro map"));
    }

    #[test]
    fn failures_that_travel_as_strings_keep_their_words_and_their_detail() {
        let problem = Problem::new(Some("x"), "Wrong.", "Next.", "raw detail".into());
        let again = Problem::from_error(&problem.clone().into_error());
        assert_eq!(again, problem);
        assert!(!problem.message.contains("raw"));
    }

    #[test]
    fn each_copy_and_check_failure_is_explained_without_developer_text() {
        let cases = [
            (
                "Disc extraction did not finish: Not enough free disk space: need exactly 100 bytes; 5 bytes available",
                "not enough free disk space",
            ),
            (
                "Disc extraction did not finish: Extracted file verification failed",
                "changed or was damaged",
            ),
            (
                "Disc extraction did not finish: Source truncated during extraction",
                "changed or was damaged",
            ),
            (
                "Disc extraction did not finish: Missing file: '/p/mc.exe'. Select the complete extracted or installed game folder.",
                "Part of the game is missing: the game program (mc.exe).",
            ),
            (
                "Patch overlay did not finish: Overlay size limit exceeded",
                "could not finish copying or saving",
            ),
            (
                "Invalid acknowledged_inputs in configuration (expected an array)",
                "could not finish copying or saving",
            ),
        ];
        for (error, expected) in cases {
            let problem = Problem::from_error(error);
            assert!(
                problem.message.contains(expected),
                "{error}\n{}",
                problem.message
            );
            for developer in ["bytes", "acknowledged", "Overlay", "Extracted", "/p/"] {
                assert!(
                    !problem.message.contains(developer),
                    "{error}\n{}",
                    problem.message
                );
            }
            assert!(
                problem
                    .technical
                    .contains(error.split(": ").last().unwrap_or("")),
                "{error}"
            );
            assert!(lines(&problem.message, 28) <= 11, "{}", problem.message);
        }
    }

    #[test]
    fn a_wrong_patch_is_explained_for_every_known_patch_error() {
        for error in [
            "Cannot plan patch overlay: patch source exceeds size limit or is not a regular file",
            "Cannot plan patch overlay: unknown patch: no supported embedded Microsoft CAB",
        ] {
            let problem = explain_patch(Path::new("/x/notes.txt"), error);
            assert!(problem.message.starts_with("You chose 'notes.txt'."));
            assert!(
                problem.message.contains("not a Monopoly Tycoon patch"),
                "{}",
                problem.message
            );
            assert!(problem.message.contains("mtpatch1_4.exe"));
            assert!(problem.message.contains("without a patch"));
            for developer in ["CAB", "overlay", "regular file"] {
                assert!(!problem.message.contains(developer), "{}", problem.message);
            }
            assert_eq!(problem.technical, error);
            assert!(lines(&problem.message, 28) <= 11, "{}", problem.message);
        }
        let other = explain_patch(
            Path::new("/x/p.exe"),
            "Cannot plan patch overlay: disk on fire",
        );
        assert!(other.message.contains("could not read that patch"));
        assert!(!other.message.contains("fire"));
    }
}

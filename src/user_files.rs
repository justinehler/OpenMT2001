//! Plain-words reports about the player's own files.
//!
//! The engine reads files the player owns at start and in the front end: the
//! player list, each player's options and board choice, saved games. When one
//! cannot be read the engine must keep it, carry on with a usable screen and
//! say so in words a player understands. This module holds the two shared
//! pieces: keeping a file that cannot be used (never deleting or overwriting
//! it) and the wording of the on-screen notices. Notices are plain ASCII so
//! that every language alphabet can draw them.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// What became of a file the engine could not use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Moved to this path, so a new file can take its place.
    MovedTo(PathBuf),
    /// Still where it was: it was not moved, and nothing was written over it.
    InPlace,
}

/// The end of `path`, which is the part that tells files apart, in at most
/// `LIMIT` characters, with anything a font cannot draw replaced.
pub fn shown(path: &Path) -> String {
    const LIMIT: usize = 40;
    let text: String = path
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect();
    let count = text.chars().count();
    if count <= LIMIT {
        return text;
    }
    let tail: String = text.chars().skip(count - (LIMIT - 3)).collect();
    format!("...{tail}")
}

/// The name a damaged `path` is kept under: `<name>.damaged`, then
/// `<name>.damaged-2` and so on. Never a name that is already taken.
pub fn damaged_name(path: &Path) -> io::Result<PathBuf> {
    let file = path
        .file_name()
        .ok_or_else(|| io::Error::other("the path has no file name"))?
        .to_string_lossy()
        .into_owned();
    for n in 1..1000 {
        let suffix = if n == 1 {
            ".damaged".to_owned()
        } else {
            format!(".damaged-{n}")
        };
        let candidate = path.with_file_name(format!("{file}{suffix}"));
        if fs::symlink_metadata(&candidate).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            return Ok(candidate);
        }
    }
    Err(io::Error::other("every kept-copy name is already taken"))
}

/// Moves a file (or folder) the engine cannot use aside, under a name made
/// by [`damaged_name`], so that nothing is deleted and a new one can be made.
pub fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let target = damaged_name(path)?;
    fs::rename(path, &target)?;
    Ok(target)
}

/// [`set_aside`] as a [`Kept`] outcome, with the reason it could not be done.
pub fn keep(path: &Path) -> Kept {
    match set_aside(path) {
        Ok(target) => Kept::MovedTo(target),
        Err(error) => {
            eprintln!("Could not move {} aside: {error}", path.display());
            Kept::InPlace
        }
    }
}

static BLOCKED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Remembers that a file could be neither used nor moved aside, so that no
/// later save writes over it.
pub fn block_writes(path: &Path) {
    let mut blocked = BLOCKED.lock().unwrap_or_else(|e| e.into_inner());
    if !blocked.iter().any(|known| known == path) {
        blocked.push(path.to_path_buf());
    }
}

/// Ok unless [`block_writes`] was called for `path`. Call it before writing a
/// file of the player's.
pub fn check_writable(path: &Path) -> Result<(), String> {
    let blocked = BLOCKED.lock().unwrap_or_else(|e| e.into_inner());
    if blocked.iter().any(|known| known == path) {
        return Err(format!(
            "{} was damaged and could not be moved aside, so it is not overwritten",
            shown(path)
        ));
    }
    Ok(())
}

/// Keeps `path` after it could not be used and says what happened: the
/// outcome for the notice. A file that cannot be moved is blocked for writes.
pub fn keep_or_block(path: &Path) -> Kept {
    let kept = if fs::symlink_metadata(path).is_ok() {
        keep(path)
    } else {
        Kept::InPlace
    };
    if kept == Kept::InPlace && fs::symlink_metadata(path).is_ok() {
        block_writes(path);
    }
    kept
}

fn kept_name(kept: &Kept) -> String {
    match kept {
        Kept::MovedTo(path) => path
            .file_name()
            .map(|name| shown(Path::new(name)))
            .unwrap_or_default(),
        Kept::InPlace => String::new(),
    }
}

/// The folders under the profile folder in which the engine keeps the
/// player's files, with what each holds in the player's words.
pub const MANAGED_FOLDERS: [(&str, &str); 6] = [
    ("campaign", "your campaign progress"),
    ("options", "your options"),
    ("tokens", "your player settings"),
    ("saves", "your saved games"),
    ("profiles", "the saved games of your players"),
    ("texture-overrides", "your texture overrides"),
];

/// Looks over the player's folders at start and says what is wrong with them.
/// A plain file where a folder belongs is moved aside (the engine makes the
/// folder again when it needs it); a folder that cannot be opened is only
/// reported. Nothing is deleted or written over. At most `LIMIT` problems are
/// reported by name; more are counted.
pub fn survey_folders(root: &Path) -> Vec<String> {
    const LIMIT: usize = 3;
    let mut notices = Vec::new();
    let mut extra = 0usize;
    let mut say = |text: String| {
        if notices.len() < LIMIT {
            notices.push(text);
        } else {
            extra += 1;
        }
    };
    for (name, what) in MANAGED_FOLDERS {
        let folder = root.join(name);
        if fs::symlink_metadata(&folder).is_err() {
            continue;
        }
        if fs::metadata(&folder).is_ok_and(|found| !found.is_dir()) {
            let kept = keep(&folder);
            say(folder_is_a_file(&folder, &kept));
            continue;
        }
        if fs::read_dir(&folder).is_err() {
            say(folder_cannot_be_opened(&folder, what));
            continue;
        }
        if name == "profiles" {
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            let mut children: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect();
            children.sort();
            for child in children {
                if fs::read_dir(&child).is_err() {
                    say(folder_cannot_be_opened(
                        &child,
                        "the saved games of that player",
                    ));
                }
            }
        }
    }
    if extra > 0 {
        notices.push(format!(
            "{extra} more of your folders cannot be used either. They were not changed. {CONTINUE}"
        ));
    }
    notices
}

/// Why a write or read failed, in a few plain words, from the system's own
/// error text (its number is the same on every platform's text).
pub fn why(error: &str) -> &'static str {
    let has = |number: u32| error.contains(&format!("(os error {number})"));
    if has(13) || has(1) || error.to_ascii_lowercase().contains("permission denied") {
        "you do not have permission to use it"
    } else if has(30) || error.to_ascii_lowercase().contains("read-only") {
        "it is read-only"
    } else if has(28) || has(112) || error.to_ascii_lowercase().contains("no space") {
        "the disk is full"
    } else if has(21) {
        "a folder is in its place"
    } else if has(20) {
        "a file is in its place"
    } else {
        "the disk reported a problem"
    }
}

/// The game could not be saved into `folder`.
pub fn save_failed(folder: &Path, error: &str) -> String {
    format!(
        "The game could not be saved. The folder {} cannot be written to because {}. Nothing was overwritten and the game is still running. Fix the folder and use Save Game again. {CONTINUE}",
        shown(folder),
        why(error)
    )
}

/// A saved game could not be deleted from `folder`.
pub fn delete_failed(folder: &Path, error: &str) -> String {
    format!(
        "The saved game could not be deleted from {} because {}. Nothing was changed. {CONTINUE}",
        shown(folder),
        why(error)
    )
}

/// The list of saves in `folder` could not be read, so the Load list is
/// empty or incomplete.
pub fn saves_cannot_be_listed(folder: &Path, error: &str) -> String {
    format!(
        "Your saved games in {} could not be listed because {}. Nothing was changed. Your saves are still there; fix the folder and open Load Game again. {CONTINUE}",
        shown(folder),
        why(error)
    )
}

/// One line (at most `limit` characters) for a screen with room for little:
/// the player list or another file could not be written.
pub fn write_failed_line(what: &str, error: &str, limit: usize) -> String {
    let line = format!("{what} not saved: {}.", why(error));
    line.chars().take(limit).collect()
}

/// Single Player could not start or open a scenario, tutorial or custom
/// scenario. `detail` is the engine's own text; it is cleaned for the font
/// and shortened.
pub fn scenario_failed(detail: &str) -> String {
    let detail: String = detail
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .take(130)
        .collect();
    format!(
        "Single Player could not open this scenario: {detail}. Nothing was changed. Pick another scenario or go back. {CONTINUE}"
    )
}

const CONTINUE: &str = "Click or press Enter to go on.";

/// The player list (`profiles.txt`) cannot be read.
pub fn player_list_damaged(file: &Path, kept: &Kept) -> String {
    match kept {
        Kept::MovedTo(_) => format!(
            "Your player list {} is damaged and could not be read. It was kept as {} and a new list was started. Register your name again: your saved games under that name are still there. {CONTINUE}",
            shown(file),
            kept_name(kept)
        ),
        Kept::InPlace => format!(
            "Your player list {} is damaged and could not be read, and it could not be moved aside. It was not changed. New players cannot be saved until you move or delete that file yourself and restart. {CONTINUE}",
            shown(file)
        ),
    }
}

/// A folder the engine keeps player files in is a plain file instead.
pub fn folder_is_a_file(folder: &Path, kept: &Kept) -> String {
    match kept {
        Kept::MovedTo(_) => format!(
            "The file {} is where the {} folder belongs. It was kept as {} and the folder will be made again when it is needed. {CONTINUE}",
            shown(folder),
            folder
                .file_name()
                .map(|name| shown(Path::new(name)))
                .unwrap_or_default(),
            kept_name(kept)
        ),
        Kept::InPlace => format!(
            "The file {} is where a folder belongs, and it could not be moved aside. It was not changed. Saved games and settings that live there cannot be used until you move or delete that file yourself and restart. {CONTINUE}",
            shown(folder)
        ),
    }
}

/// A folder of the player's cannot be opened (no permission, or the disk
/// reports a fault). Nothing was changed.
pub fn folder_cannot_be_opened(folder: &Path, what: &str) -> String {
    format!(
        "The folder {} cannot be opened, so {what} are not available. Nothing was changed. Check that you are allowed to open that folder, then restart. {CONTINUE}",
        shown(folder)
    )
}

/// A per-player file (options, board choice, ...) cannot be used; `instead`
/// says what happens in its place, such as "the standard options are used".
pub fn player_file_damaged(file: &Path, what: &str, instead: &str, kept: &Kept) -> String {
    match kept {
        Kept::MovedTo(_) => format!(
            "The {what} file {} is damaged and could not be read. It was kept as {} and {instead}. Your other files were not changed. {CONTINUE}",
            shown(file),
            kept_name(kept)
        ),
        Kept::InPlace => format!(
            "The {what} file {} is damaged and could not be read. It was not changed, and {instead} for now. Changes you make will not be saved until you move or delete that file yourself. {CONTINUE}",
            shown(file)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn failures_are_explained_in_plain_words() {
        assert!(why("x: Permission denied (os error 13)").contains("permission"));
        assert!(why("Read-only file system (os error 30)").contains("read-only"));
        assert!(why("No space left on device (os error 28)").contains("full"));
        assert!(why("Not a directory (os error 20)").contains("a file is in its place"));
        assert!(scenario_failed("x\u{e9}: y").is_ascii());
        assert!(why("whatever").contains("disk reported"));
        let folder = Path::new("a/saves");
        for text in [
            save_failed(folder, "Permission denied (os error 13)"),
            delete_failed(folder, "Permission denied (os error 13)"),
            saves_cannot_be_listed(folder, "Permission denied (os error 13)"),
        ] {
            assert!(text.contains("a/saves"), "{text}");
            assert!(text.is_ascii() && text.len() < 400, "{text}");
            assert!(!text.contains("os error"), "{text}");
        }
        assert!(
            write_failed_line("Player list", "Permission denied (os error 13)", 60).len() <= 60
        );
    }

    #[test]
    fn a_damaged_file_is_moved_aside_never_overwritten() {
        let root = dir();
        let file = root.path().join("profiles.txt");
        fs::write(&file, b"first").unwrap();
        let first = set_aside(&file).unwrap();
        assert_eq!(first, root.path().join("profiles.txt.damaged"));
        assert!(!file.exists());
        fs::write(&file, b"second").unwrap();
        let second = set_aside(&file).unwrap();
        assert_eq!(second, root.path().join("profiles.txt.damaged-2"));
        assert_eq!(fs::read(first).unwrap(), b"first");
        assert_eq!(fs::read(second).unwrap(), b"second");
    }

    #[test]
    fn a_folder_can_be_moved_aside_too() {
        let root = dir();
        let folder = root.path().join("saves");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.sav"), b"keep").unwrap();
        assert_eq!(
            keep(&folder),
            Kept::MovedTo(root.path().join("saves.damaged"))
        );
        assert_eq!(
            fs::read(root.path().join("saves.damaged/a.sav")).unwrap(),
            b"keep"
        );
    }

    #[test]
    fn a_file_that_cannot_be_moved_is_left_in_place() {
        let root = dir();
        assert_eq!(keep(&root.path().join("missing")), Kept::InPlace);
    }

    #[test]
    fn shown_paths_are_short_plain_and_end_with_the_file() {
        let long =
            Path::new("/home/someone/.local/share/openmt2001/with-a-long-folder-name/profiles.txt");
        let text = shown(long);
        assert!(text.starts_with("..."), "{text}");
        assert!(text.ends_with("/profiles.txt"), "{text}");
        assert!(text.chars().count() <= 40, "{text}");
        assert_eq!(shown(Path::new("a/b\u{e9}.txt")), "a/b?.txt");
    }

    #[test]
    fn notices_name_the_file_say_what_was_done_and_what_to_do() {
        let file = Path::new("data/profiles.txt");
        let moved = player_list_damaged(
            file,
            &Kept::MovedTo(PathBuf::from("data/profiles.txt.damaged")),
        );
        assert!(moved.contains("data/profiles.txt"), "{moved}");
        assert!(moved.contains("kept as profiles.txt.damaged"), "{moved}");
        assert!(moved.contains("Register your name again"), "{moved}");
        let stuck = player_list_damaged(file, &Kept::InPlace);
        assert!(stuck.contains("could not be moved aside"), "{stuck}");
        assert!(stuck.contains("restart"), "{stuck}");
        for text in [&moved, &stuck] {
            assert!(text.is_ascii());
            assert!(text.len() < 400, "{} bytes", text.len());
        }
    }
}

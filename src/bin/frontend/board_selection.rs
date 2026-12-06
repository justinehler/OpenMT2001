//! Original board catalog (4926b0), language overlay (4922e0) and profile choice.
use openmt2001::content_path::ContentPath as _;
use openmt2001::packed_language::PackedLanguage;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The board that matches the language of the game copy in use, set once the
/// copy is known; `None` keeps the standard board.
static LANGUAGE_DEFAULT: std::sync::Mutex<Option<Name>> = std::sync::Mutex::new(None);

/// Make the board of the copy's language the starting board for every profile
/// that has not chosen one. A copy whose language has no board folder keeps
/// the standard board. A board the player chose is read from the profile and
/// never replaced by this.
pub fn use_language_default(installer: &Path, language: &Path) {
    if let Ok(mut slot) = LANGUAGE_DEFAULT.lock() {
        *slot = language_board(installer, language);
    }
}

/// The board of the copy's language folder, when that board is installed.
fn language_board(installer: &Path, language: &Path) -> Option<Name> {
    openmt2001::board_style::board_for_language_folder(installer, language)
        .and_then(|folder| Name::parse(folder.as_bytes()).ok())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name([u8; 128]);
impl Default for Name {
    fn default() -> Self {
        let board = openmt2001::board_style::DEFAULT_BOARD.as_bytes();
        let mut name = [0; 128];
        name[..board.len()].copy_from_slice(board);
        Self(name)
    }
}
impl Name {
    ///4c2880 uses the installed DefaultBoard, or USA when absent/empty. The
    /// original installer wrote that value per language; where there is none
    /// (every non-Windows system) the board that matches the game copy's
    /// language is used, if there is one (see `use_language_default`).
    pub fn initial() -> Self {
        if let Some(name) = openmt2001::board_style::registered_default_board()
            .and_then(|value| Self::parse(&value).ok())
        {
            return name;
        }
        LANGUAGE_DEFAULT
            .lock()
            .ok()
            .and_then(|board| *board)
            .unwrap_or_default()
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty()
            || bytes.len() >= 128
            || matches!(bytes, b"." | b"..")
            || !bytes.iter().all(|b| {
                (b.is_ascii_graphic() || *b == b' ')
                    && !matches!(
                        *b,
                        b'/' | b'\\' | b':' | b'"' | b'<' | b'>' | b'?' | b'*' | b'|'
                    )
            })
        {
            return Err("invalid board folder name".into());
        }
        let mut name = [0; 128];
        name[..bytes.len()].copy_from_slice(bytes);
        Ok(Self(name))
    }
    pub fn as_str(&self) -> &str {
        // Only ASCII folder identifiers enter this value.
        std::str::from_utf8(self.bytes()).unwrap_or("")
    }
    fn bytes(&self) -> &[u8] {
        &self.0[..self.0.iter().position(|b| *b == 0).unwrap_or(128)]
    }
    pub fn directory(&self, installer: &Path) -> PathBuf {
        openmt2001::board_style::board_directory(installer, self.as_str())
    }
    pub fn language(&self, installer: &Path) -> Result<PackedLanguage, String> {
        PackedLanguage::load_board(&self.directory(installer).content_join("tycoon"))
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::load_or(path, Self::initial())
    }
    /// The saved choice; with none saved yet, `unchosen`.
    fn load_or(path: &Path, unchosen: Self) -> Result<Self, String> {
        match fs::read(path.with_extension("board")) {
            Ok(bytes) => Self::parse(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(unchosen),
            Err(e) => Err(e.to_string()),
        }
    }
    /// The board choice as the front end opens it. A file that cannot be read
    /// never ends the start: it is kept under another name, the starting
    /// board is used, and the second value is the notice that says so.
    pub fn load_or_keep(path: &Path) -> (Self, Option<String>) {
        Self::load_or_keep_from(path, Self::initial())
    }
    fn load_or_keep_from(path: &Path, unchosen: Self) -> (Self, Option<String>) {
        match Self::load_or(path, unchosen) {
            Ok(name) => (name, None),
            Err(reason) => {
                let file = path.with_extension("board");
                eprintln!("Board choice {} cannot be used: {reason}", file.display());
                let kept = openmt2001::user_files::keep_or_block(&file);
                let notice = openmt2001::user_files::player_file_damaged(
                    &file,
                    "board choice",
                    if unchosen == Self::default() {
                        "the standard board is used"
                    } else {
                        "the board for your game's language is used"
                    },
                    &kept,
                );
                (unchosen, Some(notice))
            }
        }
    }
    pub fn save(&self, options: &Path) -> Result<(), String> {
        let path = options.with_extension("board");
        openmt2001::user_files::check_writable(&path)?;
        openmt2001::durable_write::create_directories(
            path.parent().ok_or("board profile directory missing")?,
        )
        .map_err(|e| e.to_string())?;
        openmt2001::durable_write::write(&path, self.bytes()).map_err(|e| e.to_string())
    }
}

pub struct Entry {
    pub name: Name,
    pub label: Vec<u8>,
}

///4926b0 scans board subdirectories, ignoring dot/underscore directories, and
/// obtains each label from its tycoon row1 (installed at2242). Windows enumerates
/// these folders by name; retain that order on filesystems with unsorted readdir.
pub fn catalog(installer: &Path) -> Result<Vec<Entry>, String> {
    let root = installer.content_join("Standard/fonts/board");
    let mut directories = fs::read_dir(root)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    directories.sort_by_key(|entry| entry.file_name().to_ascii_lowercase());
    let mut entries = Vec::new();
    for directory in directories {
        if !directory.file_type().map_err(|e| e.to_string())?.is_dir() {
            continue;
        }
        let folder = directory.file_name();
        let Some(folder) = folder.to_str() else {
            continue;
        };
        if folder.starts_with(['.', '_']) || !directory.path().content_join("tycoon.bin").is_file()
        {
            continue;
        }
        let name = Name::parse(folder.as_bytes())?;
        let packed = name.language(installer)?;
        entries.push(Entry {
            name,
            label: packed.row(1)?.to_vec(),
        });
        if entries.len() == 100 {
            break;
        }
    }
    Ok(entries)
}

pub fn overlay(strings: &mut Vec<Vec<u8>>, board: &PackedLanguage) -> Result<(), String> {
    openmt2001::packed_language::overlay_rows(strings, 2242, board)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::fixtures::ScratchDirectory;

    #[test]
    fn a_damaged_board_choice_is_kept_and_the_standard_board_used() {
        let scratch = ScratchDirectory::new("BOARD_DAMAGED");
        let options = scratch.0.join("options/ab");
        fs::create_dir_all(options.parent().unwrap()).unwrap();
        let file = options.with_extension("board");
        for damaged in [
            vec![0u8, 255, 3, 200],
            Vec::new(),
            vec![b'/'; 5],
            vec![b'x'; 300],
        ] {
            fs::write(&file, &damaged).unwrap();
            let (board, notice) = Name::load_or_keep(&options);
            assert_eq!(board, Name::initial());
            let notice = notice.unwrap();
            assert!(notice.contains("ab.board"), "{notice}");
            assert!(notice.contains("board choice"), "{notice}");
            assert!(notice.contains("kept as ab.board.damaged"), "{notice}");
            assert!(!file.exists());
            // Kept, and the next start is quiet.
            assert!(Name::load_or_keep(&options).1.is_none());
            fs::remove_file(options.with_extension("board.damaged")).unwrap();
        }
        // A good choice is read as it is, with no notice.
        Name::parse(b"USA").unwrap().save(&options).unwrap();
        let (board, notice) = Name::load_or_keep(&options);
        assert_eq!(board.as_str(), "USA");
        assert!(notice.is_none());
    }

    /// A copy with the given language folder and the given board folders.
    fn copy_with(
        scratch: &ScratchDirectory,
        language: &str,
        boards: &[&str],
    ) -> (PathBuf, PathBuf) {
        let installer = scratch.0.join(format!("copy-{language}-{}", boards.len()));
        for board in boards {
            let directory = installer.join("Standard/fonts/board").join(board);
            fs::create_dir_all(&directory).unwrap();
            fs::write(directory.join("tycoon.bin"), b"x").unwrap();
        }
        let language = installer.join("language").join(language);
        fs::create_dir_all(&language).unwrap();
        (installer, language)
    }
    const EVERY_BOARD: &[&str] = &[
        "dan", "f", "fin", "gb", "ger", "hol", "nor", "spa_bar", "spa_mad", "swe", "usa",
    ];

    #[test]
    fn each_language_starts_with_its_own_board() {
        let scratch = ScratchDirectory::new("BOARD_BY_LANGUAGE");
        for (language, board) in [
            ("dan", "dan"),
            ("f", "f"),
            ("fin", "fin"),
            ("gb", "gb"),
            ("ger", "ger"),
            ("hol", "hol"),
            ("nor", "nor"),
            ("spa", "spa_mad"),
            ("swe", "swe"),
            ("usa", "usa"),
            ("GER", "ger"),
        ] {
            let (installer, folder) = copy_with(&scratch, language, EVERY_BOARD);
            let chosen = language_board(&installer, &folder).unwrap();
            assert_eq!(chosen.as_str(), board, "{language}");
            // The board folder is a real one of the copy.
            assert!(chosen.directory(&installer).is_dir(), "{language}");
        }
    }

    #[test]
    fn a_language_without_a_board_keeps_the_standard_board() {
        let scratch = ScratchDirectory::new("BOARD_NO_LANGUAGE_BOARD");
        // Italian has no board folder of its own; an unknown code has none either.
        for language in ["ita", "invented-region"] {
            let (installer, folder) = copy_with(&scratch, language, EVERY_BOARD);
            assert_eq!(language_board(&installer, &folder), None, "{language}");
        }
        // The language has a board but this copy lacks the folder, or its files.
        let (installer, folder) = copy_with(&scratch, "ger", &["usa"]);
        assert_eq!(language_board(&installer, &folder), None);
        let (installer, folder) = copy_with(&scratch, "ger", EVERY_BOARD);
        fs::remove_file(installer.join("Standard/fonts/board/ger/tycoon.bin")).unwrap();
        assert_eq!(language_board(&installer, &folder), None);
        // A folder without a language name at all.
        assert_eq!(language_board(&installer, Path::new("/")), None);
    }

    #[test]
    fn a_first_run_takes_the_language_board_and_a_saved_choice_is_never_replaced() {
        let scratch = ScratchDirectory::new("BOARD_FIRST_RUN");
        let (installer, folder) = copy_with(&scratch, "ger", EVERY_BOARD);
        let german = language_board(&installer, &folder).unwrap();
        let options = scratch.0.join("profile/options/ab");
        fs::create_dir_all(options.parent().unwrap()).unwrap();

        // Nothing chosen yet: the language board, with no notice.
        assert_eq!(Name::load_or(&options, german).unwrap(), german);
        assert_eq!(Name::load_or_keep_from(&options, german), (german, None));
        assert!(!options.with_extension("board").exists());

        // The player picked another board, even the standard one: kept as it is.
        for picked in ["usa", "f", "swi_ger"] {
            let picked = Name::parse(picked.as_bytes()).unwrap();
            picked.save(&options).unwrap();
            assert_eq!(Name::load_or_keep_from(&options, german), (picked, None));
        }

        // A damaged choice is kept aside and the notice names the board used.
        fs::write(options.with_extension("board"), [0u8, 255]).unwrap();
        let (board, notice) = Name::load_or_keep_from(&options, german);
        assert_eq!(board, german);
        assert!(notice.unwrap().contains("board for your game's language"));
    }

    #[test]
    fn catalog_accepts_native_board_folder_punctuation_and_keeps_other_packs() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("BOARD_FOLDER_SPELLING");
        let root = scratch.0.join("Standard/fonts/board");
        for folder in ["Alpha", "Beta-Board", "Gamma Board", ".hidden", "_private"] {
            let directory = root.join(folder);
            fs::create_dir_all(&directory).unwrap();
            let rows: [&[u8]; 2] = [b"abcdefghijklmnopqrstuvwxyz", b"Imaginary Board"];
            let off = rows
                .iter()
                .flat_map(|r| (r.len() as u16).to_le_bytes())
                .collect::<Vec<_>>();
            fs::write(directory.join("tycoon.off"), off).unwrap();
            fs::write(directory.join("tycoon.bin"), rows.concat()).unwrap();
        }
        let entries = catalog(&scratch.0).unwrap();
        assert_eq!(
            entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Alpha", "Beta-Board", "Gamma Board"]
        );
        for entry in entries {
            assert_eq!(
                entry.name.directory(&scratch.0),
                root.join(entry.name.as_str())
            );
            let profile = scratch.0.join("profile/options");
            entry.name.save(&profile).unwrap();
            assert_eq!(Name::load(&profile).unwrap(), entry.name);
        }
    }

    #[test]
    fn board_name_is_one_safe_folder_component() {
        for name in [
            "",
            ".",
            "..",
            "../other",
            "a/b",
            "a\\b",
            "C:other",
            "line\nfeed",
            "nul\0byte",
        ] {
            assert!(Name::parse(name.as_bytes()).is_err(), "{name:?}");
        }
        assert!(Name::parse(&[b'x'; 128]).is_err());
    }
}

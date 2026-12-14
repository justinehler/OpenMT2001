//! Which language a copy starts in when it holds several, and where a copy
//! keeps them.
//!
//! No list of folder names is needed to find a language: any
//! `language/<name>` folder, or `<group>/language/<name>` for a copy that
//! keeps the disc's own groups, that holds the text bank pair (`tycoon.off`
//! and `tycoon.bin`) is one. The folder names the discs use (`usa`, `gb`,
//! `f`, `hol`, ...) are only labels and ranking hints.
use crate::content_path::{self, ContentPath as _};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// English, best first: the American text, the British text, then the names
/// other copies give the folder.
const ENGLISH: [&str; 5] = ["usa", "gb", "uk", "eng", "english"];
/// Folders looked into for a `language` folder, and entries read from each.
const MAX_GROUPS: usize = 256;
/// Folders that hold game data and never a language folder.
const DATA_FOLDERS: [&str; 5] = ["gamedata", "standard", "max", "scripts", "parameters"];

/// What the person's computer says they speak, as folder names the game and
/// its copies use for that language, best first.
fn folder_names(tag: &str) -> Vec<String> {
    let tag = tag.split(['.', '@']).next().unwrap_or(tag);
    let mut parts = tag.split(['_', '-']);
    let language = parts.next().unwrap_or("").to_ascii_lowercase();
    let region = parts.next_back().unwrap_or("").to_ascii_uppercase();
    let names: &[&str] = match language.as_str() {
        "en" if ["GB", "AU", "NZ", "IE", "ZA", "IN", "SG", "HK"].contains(&region.as_str()) => {
            &["gb", "uk", "usa", "eng", "english"]
        }
        "en" => &ENGLISH,
        "da" => &["dan", "da", "danish", "dansk"],
        "fi" => &["fin", "fi", "finnish", "suomi"],
        "fr" => &["f", "fr", "fra", "fre", "french", "francais"],
        "de" => &["ger", "de", "deu", "german", "deutsch"],
        "nl" => &["hol", "nl", "nld", "dut", "dutch", "nederlands"],
        "it" => &["ita", "it", "italian", "italiano"],
        "nb" | "nn" | "no" => &["nor", "no", "nb", "norwegian", "norsk"],
        "es" => &["spa", "es", "esp", "spanish", "espanol"],
        "pt" => &["por", "pt", "ptb", "portuguese", "portugues"],
        "sv" => &["swe", "sv", "swedish", "svenska"],
        "el" => &["gre", "gr", "el", "greek"],
        "" | "c" | "posix" => &[],
        other => return vec![other.to_owned()],
    };
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[cfg(test)]
thread_local! {
    /// What a test says the computer's language is: `Some(None)` is a
    /// computer that says nothing. Tests never read the real machine.
    static TEST_TAG: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
/// Holds the computer's language fixed for this thread until dropped.
#[cfg(test)]
pub(crate) struct Pretend(Option<String>);
#[cfg(test)]
impl Pretend {
    pub(crate) fn computer_speaks(tag: &str) -> Self {
        Self(TEST_TAG.with(|cell| cell.replace(Some(tag.to_owned()))))
    }
}
#[cfg(test)]
impl Drop for Pretend {
    fn drop(&mut self) {
        TEST_TAG.with(|cell| *cell.borrow_mut() = self.0.take());
    }
}

/// The language tag of the person's computer ("fr_CA", "en-GB"), if it names one.
fn system_tag() -> Option<String> {
    #[cfg(test)]
    return TEST_TAG.with(|cell| cell.borrow().clone());
    #[cfg(not(test))]
    return real_tag();
}
#[cfg(all(not(test), windows))]
fn real_tag() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buffer = [0u16; 85];
    // SAFETY: the buffer holds the number of UTF-16 units passed with it.
    let written = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    (written > 1).then(|| String::from_utf16_lossy(&buffer[..written as usize - 1]))
}
#[cfg(all(not(test), not(windows)))]
fn real_tag() -> Option<String> {
    // A program started from the Dock has no LANG; the system's own setting
    // is the person's first language.
    #[cfg(target_os = "macos")]
    if let Some(tag) = macos_language() {
        return Some(tag);
    }
    from_environment(|name| std::env::var(name).ok())
}
#[cfg(all(not(test), target_os = "macos"))]
fn macos_language() -> Option<String> {
    let output = std::process::Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleLanguages"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| first_quoted(&String::from_utf8_lossy(&output.stdout)))
        .flatten()
}
/// The first value of a property list array as `defaults` writes it:
/// `(\n    "en-CA",\n    "fr-CA"\n)` (an unquoted single value has no quotes).
#[cfg(any(all(not(test), target_os = "macos"), test))]
fn first_quoted(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(|line| line.trim().trim_end_matches(','))
        .find(|line| !line.is_empty() && *line != "(" && *line != ")")?;
    Some(line.trim_matches('\u{22}').to_owned()).filter(|tag| !tag.is_empty())
}
#[cfg(any(not(windows), test))]
fn from_environment(lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(&lookup)
        .find(|value| !value.is_empty() && !matches!(value.as_str(), "C" | "POSIX"))
        .or_else(|| {
            lookup("LANGUAGE")?
                .split(':')
                .find(|tag| !tag.is_empty())
                .map(str::to_owned)
        })
}

/// Orders language folder names: the one asked for, the language the
/// computer speaks, English, then the rest by name.
pub(super) struct Ranking {
    first: Option<String>,
    computer: Vec<String>,
}
impl Ranking {
    pub(super) fn new(first: Option<&str>) -> Self {
        Self::with_tag(first, system_tag().as_deref())
    }
    fn with_tag(first: Option<&str>, tag: Option<&str>) -> Self {
        Self {
            first: first.map(str::to_ascii_lowercase),
            computer: tag.map(folder_names).unwrap_or_default(),
        }
    }
    pub(super) fn key(&self, name: &str) -> (bool, usize, usize, String) {
        let name = name.to_ascii_lowercase();
        let position = |names: &[String]| {
            names
                .iter()
                .position(|known| *known == name)
                .unwrap_or(usize::MAX)
        };
        (
            self.first.as_ref() != Some(&name),
            position(&self.computer),
            ENGLISH
                .iter()
                .position(|known| *known == name)
                .unwrap_or(usize::MAX),
            name,
        )
    }
    pub(super) fn sort<T>(&self, items: &mut [T], name: impl Fn(&T) -> String) {
        items.sort_by_cached_key(|item| self.key(&name(item)));
    }
}

/// Whether `folder` holds the text bank pair of a language.
pub(super) fn is_complete(folder: &Path) -> bool {
    ["tycoon.off", "tycoon.bin"]
        .into_iter()
        .all(|file| folder.content_join(file).is_file())
}

/// The `language` folders of a game folder: its own, and one inside each
/// folder of the disc's groups (`US/language`, `EURO1/language`, ...).
pub(super) fn language_parents(assets: &Path) -> Vec<PathBuf> {
    let mut parents = Vec::new();
    if let Ok(Some(own)) = content_path::entry(assets, "language")
        && own.is_dir()
    {
        parents.push(own);
    }
    for group in language_groups(assets) {
        if let Ok(Some(inside)) = content_path::entry(&group, "language")
            && inside.is_dir()
        {
            parents.push(inside);
        }
    }
    parents
}

/// The top-level folders of a game folder that carry their own `language`
/// folder (the US disc's `US`, `EURO1`, `EURO2`; another disc's `English`,
/// `Dutch`, ...), in a stable order and whatever they are called.
pub(super) fn language_groups(assets: &Path) -> Vec<PathBuf> {
    let Ok(listing) = fs::read_dir(assets) else {
        return Vec::new();
    };
    let mut groups: Vec<(String, PathBuf)> = listing
        .take(MAX_GROUPS)
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let lower = name.to_ascii_lowercase();
            (lower != "language" && !DATA_FOLDERS.contains(&lower.as_str()))
                .then(|| (lower, entry.path()))
        })
        .filter(|(_, group)| {
            content_path::entry(group, "language")
                .is_ok_and(|found| found.is_some_and(|f| f.is_dir()))
        })
        .collect();
    groups.sort();
    groups.into_iter().map(|(_, group)| group).collect()
}

/// Every language a game folder holds, one folder for each name, the default
/// first: a folder with both text banks, or (so a patch can still repair
/// it) any folder named like a language the game shipped in. The same
/// language in several places is listed once, from the place nearest the
/// game folder's own `language` folder.
pub(super) fn folders(assets: &Path, first: Option<&str>) -> Vec<PathBuf> {
    let mut found: BTreeMap<String, (bool, usize, PathBuf)> = BTreeMap::new();
    for (index, parent) in language_parents(assets).into_iter().enumerate() {
        let Ok(listing) = fs::read_dir(&parent) else {
            continue;
        };
        for entry in listing.take(MAX_GROUPS).flatten() {
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let complete = is_complete(&path);
            let known = super::discovery::languages().any(|code| code.eq_ignore_ascii_case(&name));
            if !complete && !known {
                continue;
            }
            let better = |held: &(bool, usize, PathBuf)| {
                (complete, usize::MAX - index) > (held.0, usize::MAX - held.1)
            };
            let slot = found.entry(name.to_ascii_lowercase());
            match slot {
                std::collections::btree_map::Entry::Vacant(vacant) => {
                    vacant.insert((complete, index, path));
                }
                std::collections::btree_map::Entry::Occupied(mut held) => {
                    if better(held.get()) {
                        held.insert((complete, index, path));
                    }
                }
            }
        }
    }
    let mut folders: Vec<PathBuf> = found.into_values().map(|(_, _, path)| path).collect();
    Ranking::new(first).sort(&mut folders, |path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    folders
}

/// The language folder named `code` (whatever its letter case) among the
/// ones a game folder holds.
#[cfg(any(feature = "native", test))]
pub(super) fn folder_named(assets: &Path, code: &str) -> Option<PathBuf> {
    folders(assets, Some(code)).into_iter().find(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(code))
    })
}

/// The language folders among planned files (relative paths): any
/// `language/<name>` or `<group>/language/<name>` that holds a text bank,
/// with whether it holds both. Complete ones come first, in the order a
/// language would be chosen.
pub(super) fn planned_folders<'a>(
    paths: impl IntoIterator<Item = &'a Path>,
    first: Option<&str>,
) -> Vec<(PathBuf, bool)> {
    let mut banks: BTreeMap<String, (PathBuf, bool, bool)> = BTreeMap::new();
    for path in paths {
        let (Some(folder), Some(file)) = (path.parent(), path.file_name()) else {
            continue;
        };
        let key = folder.to_string_lossy().replace('\\', "/").to_lowercase();
        let file = file.to_string_lossy().to_lowercase();
        if !matches!(file.as_str(), "tycoon.off" | "tycoon.bin") || !is_language_folder(&key) {
            continue;
        }
        let entry = banks
            .entry(key)
            .or_insert_with(|| (folder.to_owned(), false, false));
        if file == "tycoon.off" {
            entry.1 = true;
        } else {
            entry.2 = true;
        }
    }
    let ranking = Ranking::new(first);
    let mut folders: Vec<(String, PathBuf, bool)> = banks
        .into_iter()
        .map(|(key, (folder, off, bin))| (key, folder, off && bin))
        .collect();
    folders.sort_by_cached_key(|(key, _, complete)| {
        let name = key.rsplit('/').next().unwrap_or("");
        (
            !complete,
            ranking.key(name),
            key.matches('/').count(),
            key.clone(),
        )
    });
    folders
        .into_iter()
        .map(|(_, folder, complete)| (folder, complete))
        .collect()
}

/// `language/<name>` or `<group>/language/<name>` (lower case, `/` separated).
fn is_language_folder(folder: &str) -> bool {
    let parts: Vec<&str> = folder.split('/').collect();
    match parts.as_slice() {
        ["language", name] | [_, "language", name] => !name.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(names: &[&str], tag: Option<&str>, first: Option<&str>) -> Vec<String> {
        let ranking = Ranking::with_tag(first, tag);
        let mut names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        ranking.sort(&mut names, Clone::clone);
        names
    }

    #[test]
    fn without_a_preference_english_leads_then_the_rest_by_name() {
        let all = ["dan", "f", "gb", "ger", "hol", "usa", "spa"];
        assert_eq!(
            rank(&all, None, None),
            ["usa", "gb", "dan", "f", "ger", "hol", "spa"]
        );
        // The European discs have no US text: British English still wins over Danish.
        assert_eq!(
            rank(&["dan", "gb", "swe"], None, None),
            ["gb", "dan", "swe"]
        );
        // Other copies name English their own way; any unknown name sorts last.
        assert_eq!(
            rank(&["zz", "English", "ger", "ENG"], None, None),
            ["ENG", "English", "ger", "zz"]
        );
        let two = ["tango", "alpha"];
        assert_eq!(rank(&two, Some("C"), None), ["alpha", "tango"]);
    }

    #[test]
    fn the_language_the_computer_speaks_comes_before_english() {
        let disc = ["gb", "f", "ger", "hol", "spa"];
        assert_eq!(rank(&disc, Some("fr_CA.UTF-8"), None)[0], "f");
        assert_eq!(rank(&disc, Some("de_DE@euro"), None)[0], "ger");
        assert_eq!(rank(&disc, Some("nl-NL"), None)[0], "hol");
        assert_eq!(rank(&disc, Some("es"), None)[0], "spa");
        // A language the disc lacks leaves English first.
        assert_eq!(rank(&disc, Some("ja_JP"), None)[0], "gb");
        let english = ["usa", "gb", "f"];
        assert_eq!(rank(&english, Some("en_GB"), None)[0], "gb");
        assert_eq!(rank(&english, Some("en_US"), None)[0], "usa");
        assert_eq!(rank(&english, Some("en-AU"), None)[0], "gb");
        // Copies that use other names for the language are understood.
        assert_eq!(
            rank(&["usa", "Deutsch", "klingon"], Some("de"), None)[0],
            "Deutsch"
        );
        // Whatever was asked for outranks everything.
        assert_eq!(rank(&disc, Some("fr"), Some("SPA"))[0], "spa");
    }

    #[test]
    fn system_settings_are_read_in_the_order_programs_use() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            }
        };
        assert_eq!(
            from_environment(env(&[("LANG", "de_DE.UTF-8"), ("LC_ALL", "fr_FR")])).as_deref(),
            Some("fr_FR")
        );
        assert_eq!(
            from_environment(env(&[("LANG", "C"), ("LANGUAGE", "nl:en")])).as_deref(),
            Some("nl")
        );
        assert_eq!(from_environment(env(&[("LANG", "POSIX")])), None);
        assert_eq!(from_environment(env(&[])), None);
        assert_eq!(
            first_quoted("(\n    \"en-CA\",\n    \"fr-CA\"\n)").as_deref(),
            Some("en-CA")
        );
        assert_eq!(first_quoted("de\n").as_deref(), Some("de"));
        assert_eq!(first_quoted("(\n)"), None);
    }

    #[test]
    fn language_folders_are_found_by_their_files_not_by_a_list_of_names() {
        let temp = tempfile::tempdir().unwrap();
        let write = |relative: &str, files: &[&str]| {
            let folder = temp.path().join(relative);
            fs::create_dir_all(&folder).unwrap();
            for file in files {
                fs::write(folder.join(file), b"invented").unwrap();
            }
        };
        write("language/usa", &["tycoon.off", "tycoon.bin"]);
        write(
            "Euro Pack/Language/Nederlands",
            &["TYCOON.OFF", "Tycoon.Bin"],
        );
        write("US/language/usa", &["tycoon.off", "tycoon.bin"]);
        write("language/f", &[]);
        write("language/invented", &["tycoon.bin"]);
        write("gamedata/language/hidden", &["tycoon.off", "tycoon.bin"]);
        let _english = Pretend::computer_speaks("en_US");
        let found: Vec<String> = folders(temp.path(), None)
            .iter()
            .map(|folder| {
                folder
                    .strip_prefix(temp.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        // An empty folder named for a shipped language is kept (a patch can
        // fill it); an unknown name needs both banks; a folder holding game
        // data is never searched; one language is listed once.
        assert_eq!(
            found,
            [
                "language/usa",
                "language/f",
                "Euro Pack/Language/Nederlands"
            ]
        );
        assert_eq!(
            folder_named(temp.path(), "NEDERLANDS").unwrap(),
            temp.path().join("Euro Pack/Language/Nederlands")
        );
        assert!(folder_named(temp.path(), "invented").is_none());
        // A Dutch computer starts in the Dutch folder, whatever its name.
        let _dutch = Pretend::computer_speaks("nl_NL");
        assert_eq!(
            folders(temp.path(), None)[0],
            temp.path().join("Euro Pack/Language/Nederlands")
        );
        assert_eq!(
            folders(temp.path(), None).len(),
            3,
            "the same languages, a different first"
        );
        // Unless a language is asked for.
        assert_eq!(
            folders(temp.path(), Some("f"))[0],
            temp.path().join("language/f")
        );
    }

    #[test]
    fn planned_files_name_the_languages_a_disc_holds() {
        let _english = Pretend::computer_speaks("en_US");
        let paths = [
            "language/hol/tycoon.off",
            "language/hol/tycoon.bin",
            "English/language/gb/tycoon.off",
            "English/Language/GB/TYCOON.BIN",
            "us/language/usa/tycoon.bin",
            "standard/language/notes/tycoon.off",
            "a/b/language/deep/tycoon.off",
            "a/b/language/deep/tycoon.bin",
            "language/f/loading.tga",
        ];
        let found = planned_folders(paths.iter().map(Path::new), None);
        assert_eq!(
            found,
            [
                (PathBuf::from("English/language/gb"), true),
                (PathBuf::from("language/hol"), true),
                (PathBuf::from("us/language/usa"), false),
                (PathBuf::from("standard/language/notes"), false),
            ]
        );
        assert_eq!(planned_folders([Path::new("tycoon.bin")], None), []);
        let _french = Pretend::computer_speaks("fr");
        let all = [
            "language/hol/tycoon.off",
            "language/hol/tycoon.bin",
            "language/f/tycoon.off",
            "language/f/tycoon.bin",
        ];
        assert_eq!(
            planned_folders(all.iter().map(Path::new), None)[0].0,
            PathBuf::from("language/f")
        );
    }
}

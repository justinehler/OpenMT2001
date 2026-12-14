//! The slow, read-only questions the window asks, answered on a worker thread
//! so the window never waits for a disc image, a cabinet or a disk: what a
//! chosen source is, whether a patch lies beside it, and how much room a disk
//! has. Nothing here writes to the player's files or runs any of them.
use super::model::{Kind, PatchInfo, Rejection, SourceInfo};
use crate::player_config::{GamePaths, disc, language, setup_report::SourceSpec};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Folders larger than this are not searched for a patch (a Downloads folder
/// of thousands of files is not a place a patch is sitting by chance).
const MAX_ENTRIES: usize = 300;
/// Real patches are megabytes; anything larger than the limit is some other
/// program, and anything smaller than a few hundred bytes cannot hold a cabinet.
const MIN_PATCH_BYTES: u64 = 512;
const MAX_PATCH_BYTES: u64 = 64 << 20;
/// Files read in full to see whether they are a patch: named like a patch
/// first, then a few more, and never more than this.
const MAX_NAMED: usize = 8;
const MAX_UNNAMED: usize = 3;
/// The whole look beside the game ends after this, whatever the disk does.
const PATCH_BUDGET: Duration = Duration::from_secs(10);

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// What the person chose, in plain words, or why it cannot be used.
pub(super) fn inspect_source(path: &Path) -> Result<SourceInfo, (Rejection, String)> {
    match disc::detect_with_hint(path) {
        Ok(disc::Detected::Installed(paths)) => {
            let spec = SourceSpec::inspect(path, &paths, true).map_err(|error| {
                (
                    Rejection {
                        message: "Setup could not read that folder. Check that you can open it, then choose it again.".into(),
                        alternative: None,
                    },
                    error,
                )
            })?;
            Ok(SourceInfo {
                path: path.to_owned(),
                kind: Kind::Installed,
                name: name_of(path),
                version: spec.version,
                locales: installed_locales(&paths, &spec.locale),
                locale: spec.locale,
                bytes: 0,
                copy_bytes: 0,
            })
        }
        Ok(disc::Detected::Disc(plan)) => {
            let is_image = path.is_file();
            Ok(SourceInfo {
                path: path.to_owned(),
                kind: if is_image {
                    Kind::Iso
                } else {
                    Kind::DiscFolder
                },
                name: name_of(path),
                version: plan.release().to_owned(),
                locale: plan.locale().unwrap_or_default(),
                locales: plan.locales(),
                bytes: if is_image {
                    fs::metadata(path).map_or(plan.total_bytes, |meta| meta.len())
                } else {
                    plan.total_bytes
                },
                copy_bytes: plan.total_bytes,
            })
        }
        Err(rejected) => Err((
            Rejection {
                message: inline_words(&rejected.problem.message),
                alternative: rejected.offer,
            },
            rejected.problem.technical,
        )),
    }
}

/// The languages an installed game can run in as it stands (both text files
/// are there), the one setup found first, then the language the computer
/// speaks, English and the others.
fn installed_locales(paths: &GamePaths, current: &str) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    for folder in language::folders(&paths.assets, Some(current)) {
        let Some(code) = folder.file_name().map(|name| name.to_string_lossy()) else {
            continue;
        };
        let usable = language::is_complete(&folder) || code.eq_ignore_ascii_case(current);
        if usable && !codes.iter().any(|known| known.eq_ignore_ascii_case(&code)) {
            codes.push(code.into_owned());
        }
    }
    codes
}

/// A rejection reads "You chose 'x'. <what is wrong> <what to do>" in a
/// dialog. Inside the card the name is already on the line above, so the
/// first paragraph goes and the rest runs together.
pub(super) fn inline_words(message: &str) -> String {
    let mut paragraphs: Vec<&str> = message
        .split("\n\n")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if paragraphs.len() > 1 && paragraphs[0].starts_with("You chose") {
        paragraphs.remove(0);
    }
    paragraphs.join(" ").replace('\n', " ")
}

fn version_rank(version: &str) -> Option<u8> {
    match version {
        "1.0" => Some(0),
        "1.2" => Some(1),
        "1.3" => Some(2),
        "1.4" => Some(3),
        _ => None,
    }
}
/// A patch brings something only to a copy of an earlier release. A patch
/// whose own release is unknown goes with a copy whose release is unknown.
fn applies(patch: &str, source: &str) -> bool {
    match (version_rank(patch), version_rank(source)) {
        (Some(patch), Some(source)) => patch > source,
        (Some(_) | None, None) => true,
        (None, Some(_)) => false,
    }
}
/// "mtpatch1_4.exe", "MT Patch 1.3.exe", "patch-1-2.exe": the release the
/// file name gives, for a patch whose own executable is not an original.
pub(super) fn version_from_name(name: &str) -> Option<&'static str> {
    let chars: Vec<char> = name.chars().collect();
    chars.windows(3).find_map(|window| match window {
        ['1', '.' | '_' | '-', '2'] => Some("1.2"),
        ['1', '.' | '_' | '-', '3'] => Some("1.3"),
        ['1', '.' | '_' | '-', '4'] => Some("1.4"),
        _ => None,
    })
}
fn looks_like_a_patch(name: &str) -> bool {
    disc::named_like_a_patch(name)
}

/// Reads a file as a patch, without running it. `Err` is a plain reason.
pub(super) fn check_patch(path: &Path) -> Result<PatchInfo, String> {
    let name = name_of(path);
    let patch = crate::patch::Patch::open(path).map_err(|error| {
        let text = error.to_string();
        if text.contains("unknown patch")
            || text.contains("no supported embedded")
            || text.contains("size limit")
            || text.contains("not a regular file")
        {
            "A patch is a file such as mtpatch1_4.exe.".to_owned()
        } else {
            "Setup could not read it.".to_owned()
        }
    })?;
    let version = release_inside(&patch)
        .map(str::to_owned)
        .or_else(|| version_from_name(&name).map(str::to_owned))
        .unwrap_or_default();
    Ok(PatchInfo {
        path: path.to_owned(),
        name,
        version,
    })
}
/// The release of the game executable a patch carries, when it is one of the
/// originals: read from the patch's own bytes, whatever the file is named.
fn release_inside(patch: &crate::patch::Patch) -> Option<&'static str> {
    let entry = patch.list().iter().find(|entry| {
        entry.language.is_none()
            && entry
                .relative_path
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("mc.exe"))
    })?;
    let scratch = tempfile::tempdir().ok()?;
    patch
        .extract_to(
            scratch.path(),
            crate::patch::Selection {
                components: crate::installshield::Selection::Files(&[entry.index]),
                languages: &[],
            },
            |_| true,
        )
        .ok()?;
    let bytes = fs::read(scratch.path().join(&entry.relative_path)).ok()?;
    match crate::executable::release::Release::identify(&bytes).label() {
        "unrecognized" => None,
        label => Some(label),
    }
}

/// Where a patch could be lying beside a source: the folder the image is in,
/// or the folder itself and the one around it.
fn search_folders(source: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if source.is_dir() {
        folders.push(source.to_owned());
    }
    if let Some(parent) = source.parent().filter(|p| !p.as_os_str().is_empty()) {
        folders.push(parent.to_owned());
    }
    folders
}

/// The best patch lying beside `source` that adds something to a copy of
/// `version`: newest first. The look is bounded in folders, entries, file
/// sizes, files read and time, so a crowded folder costs a moment, no more.
pub(super) fn find_patch(source: &Path, version: &str) -> Option<PatchInfo> {
    find_patch_in(
        &search_folders(source),
        version,
        Instant::now() + PATCH_BUDGET,
    )
}
fn find_patch_in(folders: &[PathBuf], version: &str, deadline: Instant) -> Option<PatchInfo> {
    let mut named = Vec::new();
    let mut unnamed = Vec::new();
    for folder in folders {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.take(MAX_ENTRIES).flatten() {
            let path = entry.path();
            let is_exe = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
            // `file_type` does not follow links: a shortcut is not a patch.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if !is_exe || !kind.is_file() {
                continue;
            }
            let size = entry.metadata().map_or(0, |meta| meta.len());
            if !(MIN_PATCH_BYTES..=MAX_PATCH_BYTES).contains(&size) {
                continue;
            }
            if looks_like_a_patch(&name_of(&path)) {
                named.push(path);
            } else {
                unnamed.push(path);
            }
        }
    }
    named.sort();
    unnamed.sort();
    named.truncate(MAX_NAMED);
    unnamed.truncate(MAX_UNNAMED);
    let mut best: Option<PatchInfo> = None;
    for path in named.into_iter().chain(unnamed) {
        if Instant::now() > deadline {
            break;
        }
        let Ok(info) = check_patch(&path) else {
            continue;
        };
        if !applies(&info.version, version) {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|have| version_rank(&info.version) > version_rank(&have.version))
        {
            best = Some(info);
        }
    }
    best
}

/// Free bytes on the disk a folder would go on (the nearest folder that
/// exists), or `None` when the disk cannot be asked.
pub(super) fn free_space(folder: &Path) -> Option<u64> {
    let existing = disc::existing_ancestor(folder).ok()?;
    disc::available_space(&existing).ok()
}

/// The folder the game files go in unless the person says otherwise.
pub(super) fn default_destination() -> PathBuf {
    disc::data_directory().unwrap_or_else(|_| PathBuf::from("OpenMT2001/game-data"))
}

/// A game the search for installed copies found, when it found one setup can
/// use. Slow on a busy machine: only ever called on the worker thread.
pub(super) fn find_installed() -> Option<PathBuf> {
    use crate::player_config::locate::{self, Source};
    locate::find(None)
        .into_iter()
        .find(|candidate| {
            !matches!(
                candidate.source,
                Source::MinimumInstall | Source::IncompleteInstall
            )
        })
        .map(|candidate| candidate.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rejection_loses_its_you_chose_paragraph_and_runs_together() {
        let message =
            "You chose 'x.exe'.\n\nThat is a patch, not the game.\n\nChoose your game first.";
        assert_eq!(
            inline_words(message),
            "That is a patch, not the game. Choose your game first."
        );
        assert_eq!(inline_words("One sentence."), "One sentence.");
        assert_eq!(inline_words("You chose 'y'."), "You chose 'y'.");
    }

    #[test]
    fn a_disc_in_several_languages_is_read_with_all_of_them_and_english_first() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("disc");
        crate::player_config::disc::tests::synthetic_by_language(&folder);
        let image = temp.path().join("disc.iso");
        crate::player_config::disc::tests::synthetic_iso(&folder, &image);
        for (source, kind) in [(&folder, Kind::DiscFolder), (&image, Kind::Iso)] {
            let info = inspect_source(source).unwrap();
            assert_eq!(info.kind, kind);
            assert_eq!(info.locale, "gb");
            assert_eq!(info.locales, ["gb", "f", "hol"]);
            assert!(info.offers_languages());
        }
        let one = temp.path().join("one");
        crate::player_config::disc::tests::synthetic(&one);
        let info = inspect_source(&one).unwrap();
        assert_eq!((info.locale.as_str(), info.locales.len()), ("usa", 1));
        assert!(!info.offers_languages());
    }

    #[test]
    fn an_installed_game_offers_the_languages_it_can_run_in_as_it_stands() {
        let temp = tempfile::tempdir().unwrap();
        let paths = crate::player_config::discovery::tests::tree(temp.path());
        // A complete second language, and one a patch would still have to fill.
        for (code, files) in [("ger", &["tycoon.off", "tycoon.bin"][..]), ("f", &[][..])] {
            let folder = paths.assets.join("language").join(code);
            fs::create_dir_all(&folder).unwrap();
            for file in files {
                fs::write(folder.join(file), b"invented").unwrap();
            }
        }
        assert_eq!(installed_locales(&paths, "usa"), ["usa", "ger"]);
        let info = inspect_source(temp.path()).unwrap();
        assert_eq!(info.kind, Kind::Installed);
        assert_eq!(info.locale, "usa");
        assert_eq!(info.locales, ["usa", "ger"]);
    }

    #[test]
    fn file_names_give_a_release_when_the_patch_does_not() {
        assert_eq!(version_from_name("mtpatch1_4.exe"), Some("1.4"));
        assert_eq!(version_from_name("MT Patch 1.3.EXE"), Some("1.3"));
        assert_eq!(version_from_name("patch-1-2.exe"), Some("1.2"));
        assert_eq!(version_from_name("setup.exe"), None);
    }

    #[test]
    fn a_patch_applies_only_to_an_earlier_release() {
        assert!(applies("1.4", "1.0") && applies("1.4", "1.3") && applies("1.2", "1.0"));
        assert!(!applies("1.4", "1.4") && !applies("1.2", "1.3") && !applies("1.3", "1.3"));
        assert!(applies("", "unrecognized"));
        assert!(!applies("", "1.0"));
    }

    fn write_patch(folder: &Path, name: &str) -> PathBuf {
        let path = folder.join(name);
        crate::patch::tests::synthetic_patch(&path);
        path
    }

    #[test]
    fn a_patch_beside_the_image_is_found_and_the_newest_wins() {
        let temp = tempfile::tempdir().unwrap();
        let image = temp.path().join("MonopolyTycoon.iso");
        fs::write(&image, b"invented").unwrap();
        write_patch(temp.path(), "mtpatch1_2.exe");
        let newest = write_patch(temp.path(), "MTPatch1_4.exe");
        write_patch(temp.path(), "mtpatch1_3.exe");
        let found = find_patch(&image, "1.0").expect("a patch lies beside the image");
        assert_eq!(found.path, newest);
        assert_eq!(found.version, "1.4");
        let beyond_it = find_patch(&image, "1.3").unwrap();
        assert_eq!(beyond_it.version, "1.4");
        assert!(find_patch(&image, "1.4").is_none(), "1.4 needs no patch");
    }

    #[test]
    fn a_patch_in_the_folder_around_an_installed_game_is_found() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("installed-game");
        fs::create_dir(&game).unwrap();
        write_patch(temp.path(), "mtpatch1_3.exe");
        assert_eq!(find_patch(&game, "1.0").unwrap().version, "1.3");
    }

    #[test]
    fn unrelated_programs_and_tiny_or_huge_files_are_not_patches() {
        let temp = tempfile::tempdir().unwrap();
        let image = temp.path().join("game.iso");
        fs::write(&image, b"x").unwrap();
        fs::write(temp.path().join("notes patch.exe"), b"tiny").unwrap();
        fs::write(temp.path().join("setup.exe"), vec![0u8; 400_000]).unwrap();
        fs::write(temp.path().join("mtpatch1_4.txt"), b"not an exe").unwrap();
        assert!(find_patch(&image, "1.0").is_none());
        assert!(check_patch(&temp.path().join("setup.exe")).is_err());
    }

    #[test]
    fn a_file_named_like_nothing_is_still_recognised_by_its_contents() {
        let temp = tempfile::tempdir().unwrap();
        let image = temp.path().join("game.iso");
        fs::write(&image, b"x").unwrap();
        write_patch(temp.path(), "download (1).exe");
        // Nothing in its name or its game executable says which release it is,
        // so it goes only with a copy whose release is just as unknown.
        assert!(find_patch(&image, "1.0").is_none());
        let found = find_patch(&image, "unrecognized").expect("read by content");
        assert_eq!(found.name, "download (1).exe");
        assert_eq!(found.version, "");
    }

    #[test]
    fn an_empty_or_missing_folder_has_no_patch_and_never_panics() {
        let temp = tempfile::tempdir().unwrap();
        assert!(find_patch(&temp.path().join("missing/game.iso"), "1.0").is_none());
        assert!(find_patch(Path::new("game.iso"), "1.0").is_none());
        assert!(find_patch_in(&[], "1.0", Instant::now()).is_none());
    }

    #[test]
    fn a_spent_budget_stops_the_look() {
        let temp = tempfile::tempdir().unwrap();
        write_patch(temp.path(), "mtpatch1_4.exe");
        let spent = Instant::now() - Duration::from_secs(1);
        assert!(find_patch_in(&[temp.path().to_owned()], "1.0", spent).is_none());
    }

    #[test]
    fn free_space_asks_the_nearest_folder_that_exists() {
        let temp = tempfile::tempdir().unwrap();
        assert!(free_space(&temp.path().join("not/yet/here")).is_some());
    }

    #[test]
    fn a_patch_chosen_as_the_game_is_turned_down_in_plain_words() {
        let temp = tempfile::tempdir().unwrap();
        let patch = write_patch(temp.path(), "mtpatch1_4.exe");
        let (rejection, technical) = inspect_source(&patch).unwrap_err();
        assert!(!rejection.message.is_empty());
        assert!(!rejection.message.starts_with("You chose"));
        assert!(!technical.is_empty());
    }
}

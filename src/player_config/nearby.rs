//! What sits right next to a rejected pick: the disc image beside a chosen
//! folder, the game one folder down, or a patch where the game should be.
//! The look is cheap and bounded: one folder level, a few hundred entries,
//! nothing opened except a directory listing.
use super::problem::{Problem, short_name};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// More entries than this in one folder and the look stops; a Downloads
/// folder of thousands of files is not searched.
const MAX_ENTRIES: usize = 300;

/// What was found next to a rejected pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nearby {
    /// Exactly one game disc image or disc folder lies directly inside, or the
    /// chosen file sits in a game folder. Safe to offer: the caller checks it
    /// with the same test the person's own pick goes through.
    Use { path: PathBuf, what: Found },
    /// The chosen folder holds a patch, not the game.
    PatchInside(String),
    /// The chosen file is itself a patch.
    PatchChosen,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    DiscImage,
    Folder,
    /// The folder that holds the chosen file.
    ParentFolder,
}

fn is_patch(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".exe") && lower.contains("patch")
}
fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

/// Looks beside `picked`. `usable` is the check a pick must pass; only
/// candidates that pass it are offered, so "Use this one" never leads to a
/// second rejection.
pub fn look(picked: &Path, usable: impl Fn(&Path) -> bool) -> Option<Nearby> {
    if picked.is_dir() {
        look_inside(picked, usable)
    } else {
        look_at_file(picked, usable)
    }
}

fn look_at_file(picked: &Path, usable: impl Fn(&Path) -> bool) -> Option<Nearby> {
    let name = picked.file_name()?.to_string_lossy();
    if is_patch(&name) {
        return Some(Nearby::PatchChosen);
    }
    // A program file picked from inside the game: its folder is the game.
    if has_extension(picked, "exe") {
        let parent = picked.parent()?;
        if usable(parent) {
            return Some(Nearby::Use {
                path: parent.to_owned(),
                what: Found::ParentFolder,
            });
        }
    }
    None
}

fn look_inside(folder: &Path, usable: impl Fn(&Path) -> bool) -> Option<Nearby> {
    let mut images = Vec::new();
    let mut folders = Vec::new();
    let mut patch = None;
    for entry in fs::read_dir(folder).ok()?.take(MAX_ENTRIES).flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // `file_type` does not follow links, so a shortcut is neither.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            folders.push(path);
        } else if kind.is_file() && super::disc::is_disc_image_name(&path) {
            images.push(path);
        } else if kind.is_file() && is_patch(&name) && patch.is_none() {
            patch = Some(name);
        }
    }
    let mut candidates: Vec<(PathBuf, Found)> = Vec::new();
    candidates.extend(
        one_per_image(images)
            .into_iter()
            .map(|p| (p, Found::DiscImage)),
    );
    candidates.extend(folders.into_iter().map(|p| (p, Found::Folder)));
    let mut usable_ones = candidates.into_iter().filter(|(path, _)| usable(path));
    match (usable_ones.next(), usable_ones.next()) {
        (Some((path, what)), None) => Some(Nearby::Use { path, what }),
        // Several usable copies: the person has to say which.
        (Some(_), Some(_)) => None,
        (None, _) => patch.map(Nearby::PatchInside),
    }
}

/// A disc image can come as several files (`.cue` beside its `.bin`, `.ccd`
/// beside `.img`, `.mds` beside `.mdf`); the descriptor stands for the pair, so
/// the data file next to one is the same disc and is not offered again.
fn one_per_image(images: Vec<PathBuf>) -> Vec<PathBuf> {
    let described = |image: &Path, data: &[&str], descriptors: &[&str]| {
        data.iter().any(|d| has_extension(image, d))
            && descriptors.iter().any(|descriptor| {
                images.iter().any(|other| {
                    has_extension(other, descriptor)
                        && other.file_stem().is_some_and(|stem| {
                            image
                                .file_stem()
                                .is_some_and(|mine| stem.eq_ignore_ascii_case(mine))
                        })
                })
            })
    };
    images
        .iter()
        .filter(|image| {
            !described(image, &["bin"], &["cue"])
                && !described(image, &["img"], &["ccd"])
                && !described(image, &["mdf"], &["mds"])
        })
        .cloned()
        .collect()
}

const NEXT_FOR_PATCH: &str = "A patch needs the full game first. Choose your installed game, its disc folder or an ISO file; setup asks for the patch later.";

/// The message for a pick that was rejected, with what was found beside it.
/// `None` for the offer means the person is only told, with no shortcut.
pub fn explain(picked: &Path, nearby: &Nearby, technical: String) -> Problem {
    let name = short_name(picked);
    match nearby {
        Nearby::Use { path, what } => {
            let found = short_name(path);
            let wrong = match what {
                Found::DiscImage => {
                    format!("That folder holds a game disc image: '{found}'.")
                }
                Found::Folder => {
                    format!("The game looks to be in the folder inside it: '{found}'.")
                }
                Found::ParentFolder => {
                    format!("This file is part of the game folder '{found}'.")
                }
            };
            Problem::new(Some(&name), &wrong, "Use that one?", technical)
        }
        Nearby::PatchInside(patch) => Problem::new(
            Some(&name),
            &format!(
                "This folder holds a patch ('{}'), not the full game.",
                short_name(Path::new(patch))
            ),
            NEXT_FOR_PATCH,
            technical,
        ),
        Nearby::PatchChosen => Problem::new(
            Some(&name),
            "This is a patch, not the full game.",
            NEXT_FOR_PATCH,
            technical,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"invented").unwrap();
    }
    /// A test double for "this one is a usable game".
    fn game_if_named(folder_name: &'static str) -> impl Fn(&Path) -> bool {
        move |path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().contains(folder_name))
        }
    }

    #[test]
    fn a_folder_holding_one_disc_image_offers_it() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("notes.txt"));
        touch(&temp.path().join("Game Disc.ISO"));
        assert_eq!(
            look(temp.path(), game_if_named("Disc")),
            Some(Nearby::Use {
                path: temp.path().join("Game Disc.ISO"),
                what: Found::DiscImage
            })
        );
        // A disc image that does not pass the check is not offered.
        assert_eq!(look(temp.path(), |_| false), None);
    }

    #[test]
    fn a_sheet_or_descriptor_stands_for_the_image_files_beside_it() {
        for (data, descriptor) in [("bin", "cue"), ("img", "ccd"), ("mdf", "mds")] {
            let temp = tempfile::tempdir().unwrap();
            touch(&temp.path().join(format!("Disc.{data}")));
            touch(
                &temp
                    .path()
                    .join(format!("Disc.{}", descriptor.to_uppercase())),
            );
            // One disc, however many files it comes in.
            assert_eq!(
                look(temp.path(), |_| true),
                Some(Nearby::Use {
                    path: temp
                        .path()
                        .join(format!("Disc.{}", descriptor.to_uppercase())),
                    what: Found::DiscImage
                }),
                "{data}"
            );
        }
        // A data file with no descriptor is a disc on its own; two unrelated
        // discs are two choices, so nothing is offered.
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("One.bin"));
        assert!(look(temp.path(), |_| true).is_some());
        touch(&temp.path().join("Two.mdf"));
        assert_eq!(look(temp.path(), |_| true), None);
    }

    #[test]
    fn a_folder_holding_the_game_one_level_down_offers_that_folder_only_when_unambiguous() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("Game Folder disc")).unwrap();
        fs::create_dir_all(temp.path().join("Photos")).unwrap();
        assert_eq!(
            look(temp.path(), game_if_named("disc")),
            Some(Nearby::Use {
                path: temp.path().join("Game Folder disc"),
                what: Found::Folder
            })
        );
        fs::create_dir_all(temp.path().join("second disc")).unwrap();
        assert_eq!(
            look(temp.path(), game_if_named("disc")),
            None,
            "two copies: no shortcut"
        );
    }

    #[test]
    fn the_look_never_descends_below_one_level() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("a/b/Game Disc.iso"));
        assert_eq!(
            look(temp.path(), |_| true).map(|n| matches!(
                n,
                Nearby::Use {
                    what: Found::Folder,
                    ..
                }
            )),
            Some(true)
        );
        assert_eq!(look(&temp.path().join("a/b"), |_| false), None);
        assert_eq!(look(temp.path(), |path| path.extension().is_some()), None);
    }

    #[test]
    fn a_folder_holding_only_a_patch_says_so_without_offering_it() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("MTPatch1_2.EXE"));
        touch(&temp.path().join("setup.exe"));
        assert_eq!(
            look(temp.path(), |_| false),
            Some(Nearby::PatchInside("MTPatch1_2.EXE".into()))
        );
        let text = explain(
            temp.path(),
            &Nearby::PatchInside("MTPatch1_2.EXE".into()),
            "t".into(),
        )
        .message;
        assert!(
            text.contains("holds a patch ('MTPatch1_2.EXE'), not the full game"),
            "{text}"
        );
        assert!(text.contains("setup asks for the patch later"));
        assert!(text.contains("Choose your installed game"));
    }

    #[test]
    fn a_patch_chosen_as_the_game_is_named_as_a_patch() {
        let temp = tempfile::tempdir().unwrap();
        let patch = temp.path().join("mtpatch1_4.exe");
        touch(&patch);
        assert_eq!(look(&patch, |_| true), Some(Nearby::PatchChosen));
        let text = explain(&patch, &Nearby::PatchChosen, "t".into()).message;
        assert!(text.starts_with("You chose 'mtpatch1_4.exe'."));
        assert!(text.contains("This is a patch, not the full game."));
    }

    #[test]
    fn a_program_file_of_the_game_offers_its_folder() {
        let temp = tempfile::tempdir().unwrap();
        let program = temp.path().join("Game Folder/mc.exe");
        touch(&program);
        assert_eq!(
            look(&program, game_if_named("Game")),
            Some(Nearby::Use {
                path: temp.path().join("Game Folder"),
                what: Found::ParentFolder
            })
        );
        // Another program file elsewhere is not the game.
        let other = temp.path().join("Elsewhere/tool.exe");
        touch(&other);
        assert_eq!(look(&other, game_if_named("Game")), None);
        // A text file is not a program file at all.
        let note = temp.path().join("Game Folder/readme.txt");
        touch(&note);
        assert_eq!(look(&note, game_if_named("Game")), None);
    }

    #[test]
    fn a_huge_folder_is_not_searched_past_the_bound() {
        let temp = tempfile::tempdir().unwrap();
        for n in 0..MAX_ENTRIES + 20 {
            touch(&temp.path().join(format!("file{n:04}.txt")));
        }
        touch(&temp.path().join("zzz.iso"));
        let found = look(temp.path(), |_| true);
        // The image may or may not be among the first entries the filesystem
        // lists, but the look must finish and never report more than one.
        assert!(
            found.is_none()
                || matches!(
                    found,
                    Some(Nearby::Use {
                        what: Found::DiscImage,
                        ..
                    })
                )
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_shortcut_is_not_followed_or_offered() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("real/inside.txt"));
        std::os::unix::fs::symlink(temp.path().join("real"), temp.path().join("shortcut")).unwrap();
        std::os::unix::fs::symlink(temp.path().join("x.iso"), temp.path().join("link.iso"))
            .unwrap();
        let found = look(temp.path(), |_| true);
        assert_eq!(
            found,
            Some(Nearby::Use {
                path: temp.path().join("real"),
                what: Found::Folder
            })
        );
    }
}

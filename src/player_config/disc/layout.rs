//! Where the game is on a disc, whatever edition it is: the folder that holds
//! the InstallShield header (a few levels down is fine), the groups of the
//! cabinet that hold game data, the files the disc keeps loose beside the
//! cabinet, and a disc that holds the game already unpacked.
//!
//! Nothing here knows the names of a disc's groups or languages: a group is
//! game data unless the installer reserved it for its own support files (a
//! name that starts with `<`), and a language is any folder that holds both
//! text banks (see `language`).
use super::{
    Input, Item,
    media::{Entry, Media},
};
use crate::installshield::{Cabinet, File, FileGroup};
use std::{
    collections::{HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
};

pub(super) const HEADER: &str = "data1.hdr";
/// Folder levels read below the top of a source, and folders read in all.
const DEPTH: usize = 3;
const LISTINGS: usize = 256;
const MAX_ENTRIES: usize = 100_000;
const MAX_PATH_BYTES: usize = 16 * 1024 * 1024;
const MAX_NESTING: usize = 64;

/// Files the engine reads from the top of the game folder. A disc keeps
/// them loose beside the cabinet; an edition that packs them into the cabinet
/// is copied to the same places.
const SCENE_FILES: [&str; 4] = [
    "mc.exe",
    "max/archive.DIR",
    "max/archive.bin",
    "max/BuildEditorModels/BuildFile.dat",
];
/// Folders of a game that is already unpacked, besides the folders of the
/// disc's own groups (any folder that holds a `language` folder).
const DATA_FOLDERS: [&str; 6] = [
    "gamedata",
    "standard",
    "max",
    "scripts",
    "parameters",
    "language",
];

pub(super) enum Found {
    /// The folder holding `data1.hdr`.
    Cabinet(String),
    /// A folder holding `mc.exe` and the game's asset folder, unpacked.
    Tree(String),
}

fn find<'a>(entries: &'a [Entry], name: &str, directory: bool) -> Option<&'a Entry> {
    entries
        .iter()
        .find(|entry| entry.directory == directory && entry.name.eq_ignore_ascii_case(name))
}

/// Looks through the source, shallowest folders first, for the folder that
/// holds the installer's header, or failing that a game folder that is
/// already unpacked. A folder named for the game wins over its neighbours.
pub(super) fn locate(media: &Media) -> io::Result<Found> {
    let mut queue = VecDeque::from([(String::new(), 0usize)]);
    // (depth, tree rather than cabinet, not named for the game, name)
    let mut found: Vec<(usize, bool, bool, String)> = Vec::new();
    let mut listings = 0;
    while let Some((folder, depth)) = queue.pop_front() {
        if listings >= LISTINGS || found.iter().any(|(at, ..)| *at < depth) {
            break;
        }
        listings += 1;
        let entries = match media.list(&folder) {
            Ok(entries) => entries,
            // The top of the source has to be readable; a folder below it
            // that is not cannot be the game.
            Err(error) if folder.is_empty() => return Err(error),
            Err(_) => continue,
        };
        let untitled = {
            let name = folder.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
            !["monopoly", "monopo~", "tycoon"]
                .iter()
                .any(|part| name.contains(part))
        };
        if find(&entries, HEADER, false).is_some() {
            found.push((depth, false, untitled, folder.clone()));
        } else if find(&entries, "mc.exe", false).is_some()
            // A copy setup is still writing is not a game to copy again.
            && find(&entries, ".incomplete", false).is_none()
            && ["gamedata", "standard"]
                .iter()
                .any(|name| find(&entries, name, true).is_some())
        {
            found.push((depth, true, untitled, folder.clone()));
        }
        if depth < DEPTH {
            queue.extend(
                entries
                    .iter()
                    .filter(|entry| entry.directory)
                    .map(|entry| (super::join(&folder, &entry.name), depth + 1)),
            );
        }
    }
    found.sort_by_key(|(depth, tree, untitled, folder)| {
        (*depth, *tree, *untitled, folder.to_ascii_lowercase())
    });
    let best = found
        .first()
        .map(|(depth, tree, untitled, _)| (*depth, *tree, *untitled));
    let ties = found
        .iter()
        .filter(|(depth, tree, untitled, _)| Some((*depth, *tree, *untitled)) == best)
        .count();
    match found.into_iter().next() {
        // Several copies side by side, none of them named for the game: the
        // person has to say which, not setup.
        Some(_) if ties > 1 => Err(super::invalid(
            "Unknown or incomplete source: data1.hdr was not found at the top, and more than one folder inside has one",
        )),
        Some((_, false, _, folder)) => Ok(Found::Cabinet(folder)),
        Some((_, true, _, folder)) => Ok(Found::Tree(folder)),
        None => Err(super::invalid(
            "Unknown or incomplete source: data1.hdr was not found",
        )),
    }
}

fn files_of<'a>(cabinet: &'a Cabinet<super::CabinetSource>, group: &FileGroup) -> Vec<&'a File> {
    group
        .files
        .clone()
        .filter_map(|index| cabinet.files().get(index))
        .collect()
}

/// The groups of the cabinet that hold game data: every group that is not an
/// installer support group (`<Support>`, `<Engine>`, `<Disk1>`, ...) and has
/// files in the cabinet. Groups of loose files (the program, the scene
/// archive, readmes) hold nothing there and are read from the disc itself.
pub(super) fn data_groups(cabinet: &Cabinet<super::CabinetSource>) -> Vec<String> {
    cabinet
        .file_groups()
        .iter()
        .filter(|group| !group.name.trim_start().starts_with('<'))
        .filter(|group| {
            files_of(cabinet, group)
                .iter()
                .any(|file| file.valid && !file.external)
        })
        .map(|group| group.name.clone())
        .collect()
}

/// How much of a source setup will read, whatever it holds.
pub(super) struct Budget {
    entries: usize,
    path_bytes: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            entries: MAX_ENTRIES,
            path_bytes: MAX_PATH_BYTES,
        }
    }
}

/// Every file below `source` goes to `target`.
fn copy_tree(
    media: &Media,
    source: &str,
    target: &Path,
    items: &mut Vec<Item>,
    budget: &mut Budget,
) -> io::Result<()> {
    let mut pending = vec![(source.to_owned(), target.to_owned(), media.list(source)?, 0)];
    while let Some((source, target, entries, depth)) = pending.pop() {
        if depth > MAX_NESTING {
            return Err(super::invalid("Disc directory nesting limit exceeded"));
        }
        for entry in entries {
            budget.entries = budget
                .entries
                .checked_sub(1)
                .ok_or_else(|| super::invalid("Disc entry count limit exceeded"))?;
            budget.path_bytes = budget
                .path_bytes
                .checked_sub(source.len() + target.as_os_str().len() + 2 * entry.name.len())
                .ok_or_else(|| super::invalid("Disc path storage limit exceeded"))?;
            let input = super::join(&source, &entry.name);
            let output = target.join(super::canonical_scene_name(&entry.name));
            if entry.directory {
                let inside = media.list(&input)?;
                pending.push((input, output, inside, depth + 1));
            } else {
                items.push(Item {
                    path: output,
                    bytes: entry.bytes,
                    input: Input::Loose(input),
                });
            }
            if items.len() > MAX_ENTRIES {
                return Err(super::invalid("Disc file count limit exceeded"));
            }
        }
    }
    Ok(())
}

/// The folders from `folder` up to the top of the source, nearest first.
fn with_ancestors(folder: &str) -> Vec<String> {
    let mut folders = vec![folder.to_owned()];
    let mut at = folder;
    while let Some((parent, _)) = at.rsplit_once('/') {
        folders.push(parent.to_owned());
        at = parent;
    }
    if !folder.is_empty() {
        folders.push(String::new());
    }
    folders
}

/// The files a disc keeps loose beside its cabinet (the program and the
/// scene archive), from the cabinet's folder or the first folder above it
/// that has them: an installer in a `Setup` folder keeps them at the top.
pub(super) fn add_loose(
    media: &Media,
    cabinet_folder: &str,
    items: &mut Vec<Item>,
    budget: &mut Budget,
) -> io::Result<()> {
    let (mut program, mut scene) = (false, false);
    for (index, folder) in with_ancestors(cabinet_folder).into_iter().enumerate() {
        let entries = match media.list(&folder) {
            Ok(entries) => entries,
            Err(error) if index == 0 => return Err(error),
            Err(_) => continue,
        };
        if !program && let Some(file) = find(&entries, "mc.exe", false) {
            items.push(Item {
                path: "mc.exe".into(),
                bytes: file.bytes,
                input: Input::Loose(super::join(&folder, &file.name)),
            });
            program = true;
        }
        if !scene && let Some(max) = find(&entries, "max", true) {
            copy_tree(
                media,
                &super::join(&folder, &max.name),
                Path::new("max"),
                items,
                budget,
            )?;
            scene = true;
        }
    }
    Ok(())
}

/// The program and the scene archive an edition packs into its cabinet are
/// copied to the places the engine reads them, when the disc has no loose
/// copy: `<group>/mc.exe` and `<group>/max/archive.bin` become `mc.exe` and
/// `max/archive.bin`.
pub(super) fn relocate_scene_files(items: &mut [Item]) {
    let mut present: HashSet<String> = items
        .iter()
        .map(|item| super::path_key(&item.path))
        .collect();
    for item in items.iter_mut() {
        if !matches!(item.input, Input::Cabinet(_)) {
            continue;
        }
        let inside: PathBuf = item.path.components().skip(1).collect();
        let key = super::path_key(&inside);
        let Some(place) = SCENE_FILES
            .iter()
            .find(|place| super::path_key(Path::new(place)) == key)
        else {
            continue;
        };
        if present.insert(key) {
            item.path = (*place).into();
        }
    }
}

/// A disc that holds the game already unpacked: the program, the asset
/// folder, the parameters, the scripts, the scene archive and the language
/// folders of any disc groups it keeps. Saves, profiles and uninstall files
/// beside them are left on the disc.
pub(super) fn add_tree(
    media: &Media,
    folder: &str,
    items: &mut Vec<Item>,
    budget: &mut Budget,
) -> io::Result<()> {
    for entry in media.list(folder)? {
        let inside = super::join(folder, &entry.name);
        let lower = entry.name.to_ascii_lowercase();
        if !entry.directory {
            if lower == "mc.exe" {
                items.push(Item {
                    path: "mc.exe".into(),
                    bytes: entry.bytes,
                    input: Input::Loose(inside),
                });
            }
            continue;
        }
        let keeps = DATA_FOLDERS.contains(&lower.as_str())
            || media
                .list(&inside)
                .is_ok_and(|entries| find(&entries, "language", true).is_some());
        if keeps {
            let name = if lower == "max" { "max" } else { &entry.name };
            copy_tree(media, &inside, Path::new(name), items, budget)?;
        }
    }
    Ok(())
}

//! Directory aliases for the installed layout, without copying original data.
use super::GamePaths;
use crate::content_path::ContentPath as _;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// All existing consumers keep their extracted-installer namespace, so the
/// installed `gamedata` folder appears as `Standard`, laid over any `Standard`
/// folder the source also holds. Unix uses
/// directory symlinks; Windows uses junctions (no developer mode/admin needed).
/// Only the per-user config directory is changed. Saved paths automatically
/// fail validation and reopen setup if the original install is moved/deleted.
pub(super) fn prepare(paths: &mut GamePaths, config_directory: &Path) -> Result<(), String> {
    if !paths.assets.content_join("gamedata").is_dir() {
        return Ok(());
    }
    let source = fs::canonicalize(&paths.assets).map_err(|e| e.to_string())?;
    let key = format!(
        "{:x}",
        Sha256::digest(source.as_os_str().as_encoded_bytes())
    );
    let parent = config_directory.join("installations");
    crate::durable_write::create_directories(&parent).map_err(|e| prepare_failed(&parent, e))?;
    let preferred = parent.join(&key);
    let attempt = || -> Result<(), String> {
        crate::durable_write::source_paths::check(&preferred).map_err(|e| e.to_string())?;
        match fs::create_dir(&preferred) {
            Ok(()) => write_owner(&preferred, &key)?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if !owned(&preferred, &key) {
                    return Err("An existing private wrapper needs rebuilding".into());
                }
            }
            Err(error) => return Err(error.to_string()),
        }
        build_view(&source, &preferred)
    };
    let view = if attempt().is_ok() {
        preferred
    } else {
        // Preserve legacy/unknown contents and every old link. A new owned
        // wrapper also recovers from a junction operation that left a plain
        // directory behind. The shorter name helps with deep config paths.
        let prefix = format!("{}-repair-", &key[..16]);
        let fresh = tempfile::Builder::new()
            .prefix(&prefix)
            .tempdir_in(&parent)
            .map_err(|e| prepare_failed(&parent, e))?;
        write_owner(fresh.path(), &key).map_err(|e| prepare_failed(&parent, e))?;
        // Retain before adding links, so cleanup never traverses user inputs.
        let view = fresh.keep();
        build_view(&source, &view).map_err(|e| prepare_failed(&view, e))?;
        view
    };
    paths.assets = view;
    Ok(())
}
const OWNER: &str = ".openmt2001-view-owner";
fn owned(view: &Path, key: &str) -> bool {
    let Ok(metadata) = fs::symlink_metadata(view) else {
        return false;
    };
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    // junction::exists errors on ordinary directories. Inspect no-follow
    // metadata instead, rejecting every reparse point without opening it.
    if std::os::windows::fs::MetadataExt::file_attributes(&metadata) & 0x400 != 0 {
        return false;
    }
    let owner = view.join(OWNER);
    let Ok(metadata) = fs::symlink_metadata(&owner) else {
        return false;
    };
    metadata.is_file()
        && !metadata.file_type().is_symlink()
        && metadata.len() == key.len() as u64
        && fs::read_to_string(owner).is_ok_and(|found| found == key)
}
fn write_owner(view: &Path, key: &str) -> Result<(), String> {
    crate::durable_write::write(&view.join(OWNER), key.as_bytes()).map_err(|e| e.to_string())
}
fn prepare_failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!(
        "OpenMT2001 could not prepare its private game-file folder at '{}': {error}. Check free disk space and folder permissions, then try setup again. Your original game files are unchanged.",
        path.display()
    )
}
fn build_view(source: &Path, view: &Path) -> Result<(), String> {
    for name in ["parameters", "scripts", "profiles"] {
        let target = source.content_join(name);
        if target.is_dir() {
            link_directory(&target, &view.join(name))?;
        }
    }
    // Every group that carries its own language folder (`US` on the US disc,
    // `English`, `Dutch`, ... on a multi-language one) keeps its own name.
    for target in super::language::language_groups(source) {
        if let Some(name) = target.file_name() {
            link_directory(&target, &view.join(name))?;
        }
    }
    let installed = source.content_join("gamedata");
    let cabinet = source.content_join("Standard");
    if cabinet.is_dir() {
        merge(&cabinet, &installed, &view.join("Standard"))?;
    } else {
        link_directory(&installed, &view.join("Standard"))?;
    }
    Ok(())
}

/// Presents two source folders as one: `over` wins where both have a file, and
/// folders found in both are merged. Only the view's own folders are real; all
/// their contents are links into the source.
fn merge(under: &Path, over: &Path, view: &Path) -> Result<(), String> {
    let parent = view.parent().ok_or("Missing engine folder parent")?;
    crate::durable_write::source_paths::check(parent).map_err(|e| e.to_string())?;
    match fs::symlink_metadata(view) {
        Ok(found) if directory_alias(view, &found) => {
            remove_wrapper(view, &found).map_err(|e| link_failed(view, over, e))?;
            fs::create_dir(view).map_err(|e| link_failed(view, over, e))?;
        }
        Ok(found) if found.is_dir() => {}
        Ok(_) => return Err(stale(view, over)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(view).map_err(|e| link_failed(view, over, e))?;
        }
        Err(error) => return Err(link_failed(view, over, error)),
    }
    // Names are matched without case, as the original's file system does.
    let mut entries = BTreeMap::<String, [Option<PathBuf>; 2]>::new();
    for (side, folder) in [under, over].into_iter().enumerate() {
        let read = |e: std::io::Error| format!("Cannot read '{}': {e}", folder.display());
        for entry in fs::read_dir(folder).map_err(read)? {
            let entry = entry.map_err(read)?;
            let key = entry.file_name().to_string_lossy().to_lowercase();
            entries.entry(key).or_default()[side] = Some(entry.path());
        }
    }
    for sources in entries.into_values() {
        let (target, shadowed) = match sources {
            [under, Some(over)] => (over, under),
            [Some(under), None] => (under, None),
            [None, None] => continue,
        };
        let link = view.join(target.file_name().unwrap_or_default());
        match shadowed {
            Some(under) if under.is_dir() && target.is_dir() => merge(&under, &target, &link)?,
            _ if target.is_dir() => link_directory(&target, &link)?,
            _ => link_file(&target, &link)?,
        }
    }
    Ok(())
}

fn stale(link: &Path, _target: &Path) -> String {
    format!(
        "Setup found unexpected files in its private folder '{}'. It left them unchanged. Choose another game folder, or ask for help with this engine folder.",
        link.display()
    )
}
fn link_failed(link: &Path, _target: &Path, error: std::io::Error) -> String {
    format!(
        "Setup could not prepare its private folder '{}': {error}. Your original files were not changed. Check that the engine settings folder can be written to, then try setup again.",
        link.display()
    )
}
fn directory_alias(path: &Path, metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        metadata.file_type().is_symlink() || junction::exists(path).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        metadata.file_type().is_symlink()
    }
}
/// Never recurse: an unexpected non-empty real folder must survive intact.
fn remove_wrapper(path: &Path, metadata: &fs::Metadata) -> std::io::Result<()> {
    #[cfg(unix)]
    if metadata.file_type().is_symlink() {
        return fs::remove_file(path);
    }
    #[cfg(windows)]
    if directory_alias(path, metadata) {
        // junction::delete removes the reparse point, leaving an empty folder.
        // remove_dir also handles an ordinary Windows directory symlink.
        let _ = junction::delete(path);
        return fs::remove_dir(path);
    }
    fs::remove_dir(path)
}
fn link_directory(target: &Path, link: &Path) -> Result<(), String> {
    let parent = link.parent().ok_or("Missing engine folder parent")?;
    crate::durable_write::source_paths::check(parent).map_err(|e| e.to_string())?;
    let existing = match fs::symlink_metadata(link) {
        Ok(found) => {
            if fs::canonicalize(link)
                .ok()
                .zip(fs::canonicalize(target).ok())
                .is_some_and(|(a, b)| a == b)
            {
                return Ok(());
            }
            if !directory_alias(link, &found)
                && (!found.is_dir()
                    || fs::read_dir(link)
                        .map_err(|e| link_failed(link, target, e))?
                        .next()
                        .is_some())
            {
                return Err(stale(link, target));
            }
            Some(found)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(link_failed(link, target, error)),
    };
    // Build the link away from its final name: a failed junction operation
    // cannot leave a plain directory that blocks the next setup attempt.
    let staging = tempfile::Builder::new()
        .prefix(".openmt-link-")
        .tempdir_in(parent)
        .map_err(|e| link_failed(link, target, e))?;
    let prepared = staging.path().join("prepared");
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(target, &prepared);
    #[cfg(windows)]
    let result = junction::create(target, &prepared);
    #[cfg(not(any(unix, windows)))]
    let result = Err(std::io::Error::other(
        "Directory links are unsupported on this platform",
    ));
    result.map_err(|e| link_failed(link, target, e))?;
    if let Some(metadata) = existing {
        remove_wrapper(link, &metadata).map_err(|e| link_failed(link, target, e))?;
    }
    fs::rename(&prepared, link).map_err(|e| link_failed(link, target, e))
}

/// Replaces any earlier entry of the view; removing a link leaves its source.
/// Windows file links need extra rights, so a hard link or private copy is used.
fn link_file(target: &Path, link: &Path) -> Result<(), String> {
    crate::durable_write::source_paths::check(link.parent().ok_or("Missing engine folder parent")?)
        .map_err(|e| e.to_string())?;
    if fs::symlink_metadata(link).is_ok() {
        fs::remove_file(link).map_err(|e| link_failed(link, target, e))?;
    }
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(target, link);
    #[cfg(not(unix))]
    let result = fs::hard_link(target, link).or_else(|_| fs::copy(target, link).map(drop));
    result.map_err(|e| link_failed(link, target, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_assets_are_aliased_without_copying_or_changing_originals() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        fs::create_dir_all(source.join("gamedata/fonts")).unwrap();
        fs::create_dir_all(source.join("parameters")).unwrap();
        fs::write(source.join("gamedata/fonts/test.tab"), b"synthetic").unwrap();
        let mut paths = GamePaths {
            assets: source.clone(),
            ..GamePaths::default()
        };
        prepare(&mut paths, &temp.path().join("config")).unwrap();
        assert_eq!(
            fs::canonicalize(paths.assets.join("Standard/fonts/test.tab")).unwrap(),
            fs::canonicalize(source.join("gamedata/fonts/test.tab")).unwrap()
        );
        let view = paths.assets.clone();
        paths.assets = source.clone();
        prepare(&mut paths, &temp.path().join("config")).unwrap();
        assert_eq!(paths.assets, view);
        assert!(!source.join("Standard").exists());
    }

    #[test]
    fn every_group_with_its_own_language_folder_is_linked_by_its_own_name() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        let write = |name: &str, bytes: &[u8]| {
            let path = source.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        };
        write("gamedata/screens/a.tga", b"synthetic one");
        write("English/language/gb/tycoon.off", b"english");
        write("Dutch/language/hol/tycoon.off", b"dutch");
        write("Extras/readme.txt", b"synthetic two");
        let mut paths = GamePaths {
            assets: source,
            ..GamePaths::default()
        };
        prepare(&mut paths, &temp.path().join("config")).unwrap();
        let view = paths.assets;
        for (name, expected) in [
            ("English/language/gb/tycoon.off", "english"),
            ("Dutch/language/hol/tycoon.off", "dutch"),
        ] {
            assert_eq!(
                fs::read(view.content_join(name)).unwrap(),
                expected.as_bytes()
            );
        }
        assert!(!view.join("Extras").exists());
    }

    #[test]
    fn an_installed_folder_is_laid_over_a_cabinet_folder_beside_it() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        let write = |name: &str, bytes: &[u8]| {
            let path = source.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        };
        write("Standard/Screens/base.tga", b"cabinet");
        write("Standard/Screens/replaced.tga", b"cabinet");
        write("Standard/fonts/test.tab", b"cabinet");
        write("Standard/movie.mpg", b"cabinet");
        write("gamedata/screens/Replaced.tga", b"installed");
        write("gamedata/BuildTextures/added.tga", b"installed");
        write("US/language/usa/loading.tga", b"cabinet");
        let mut paths = GamePaths {
            assets: source.clone(),
            ..GamePaths::default()
        };
        let config = temp.path().join("config");
        prepare(&mut paths, &config).unwrap();
        let view = paths.assets.clone();
        for _ in 0..2 {
            for (name, expected) in [
                ("Standard/Screens/base.tga", "cabinet"),
                ("Standard/Screens/replaced.tga", "installed"),
                ("Standard/fonts/test.tab", "cabinet"),
                ("Standard/movie.mpg", "cabinet"),
                ("Standard/BuildTextures/added.tga", "installed"),
                ("US/language/usa/loading.tga", "cabinet"),
            ] {
                let found = fs::read(view.content_join(name)).unwrap();
                assert_eq!(found, expected.as_bytes(), "{name}");
            }
            // Running setup again reuses the view.
            paths.assets = source.clone();
            prepare(&mut paths, &config).unwrap();
            assert_eq!(paths.assets, view);
        }
        assert_eq!(
            fs::read(source.join("Standard/Screens/replaced.tga")).unwrap(),
            b"cabinet"
        );
        assert_eq!(fs::read_dir(source.join("Standard")).unwrap().count(), 3);
        assert_eq!(fs::read_dir(source.join("gamedata")).unwrap().count(), 2);
    }
    #[test]
    fn stale_links_and_empty_failed_wrappers_can_be_repaired_without_changing_sources() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("old game");
        let target = temp.path().join("new game");
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(old.join("keep.txt"), b"old-qv7-tn3").unwrap();
        fs::write(target.join("keep.txt"), b"new-zm9-rk5").unwrap();
        let wrapper = temp.path().join("engine folder");
        link_directory(&old, &wrapper).unwrap();
        link_directory(&target, &wrapper).unwrap();
        assert_eq!(
            fs::canonicalize(&wrapper).unwrap(),
            fs::canonicalize(&target).unwrap()
        );
        assert_eq!(fs::read(old.join("keep.txt")).unwrap(), b"old-qv7-tn3");
        assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"new-zm9-rk5");
        let dangling = temp.path().join("dangling wrapper");
        link_directory(&old, &dangling).unwrap();
        let moved = temp.path().join("moved original");
        fs::rename(&old, &moved).unwrap();
        link_directory(&target, &dangling).unwrap();
        assert_eq!(
            fs::canonicalize(&dangling).unwrap(),
            fs::canonicalize(&target).unwrap()
        );
        assert_eq!(fs::read(moved.join("keep.txt")).unwrap(), b"old-qv7-tn3");
        let empty = temp.path().join("failed wrapper");
        fs::create_dir(&empty).unwrap();
        link_directory(&target, &empty).unwrap();
        assert_eq!(
            fs::canonicalize(empty).unwrap(),
            fs::canonicalize(target).unwrap()
        );
    }
    #[test]
    fn unexpected_private_files_are_preserved_instead_of_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("game");
        fs::create_dir(&target).unwrap();
        let wrapper = temp.path().join("engine folder");
        fs::create_dir(&wrapper).unwrap();
        fs::write(wrapper.join("keep.txt"), b"user-z7q-bm6").unwrap();
        assert!(
            link_directory(&target, &wrapper)
                .unwrap_err()
                .contains("left them unchanged")
        );
        assert_eq!(fs::read(wrapper.join("keep.txt")).unwrap(), b"user-z7q-bm6");
    }
    #[test]
    fn adding_a_cabinet_folder_replaces_the_private_link_before_merging() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        fs::create_dir_all(source.join("gamedata/fonts")).unwrap();
        fs::write(source.join("gamedata/fonts/keep.tab"), b"inst-q8v-nm7").unwrap();
        let mut paths = GamePaths {
            assets: source.clone(),
            ..GamePaths::default()
        };
        let config = temp.path().join("config");
        prepare(&mut paths, &config).unwrap();
        fs::create_dir(source.join("Standard")).unwrap();
        fs::write(source.join("Standard/new.tab"), b"cab-r6z-px3").unwrap();
        paths.assets = source.clone();
        prepare(&mut paths, &config).unwrap();
        assert_eq!(
            fs::read(paths.assets.join("Standard/new.tab")).unwrap(),
            b"cab-r6z-px3"
        );
        assert!(!source.join("gamedata/new.tab").exists());
        assert_eq!(
            fs::read(source.join("gamedata/fonts/keep.tab")).unwrap(),
            b"inst-q8v-nm7"
        );
    }
}

#[cfg(test)]
mod repair_tests {
    use super::*;
    #[test]
    fn stale_private_directory_is_rebuilt_without_deleting_inputs_or_unknown_contents() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        fs::create_dir_all(source.join("gamedata")).unwrap();
        fs::create_dir_all(source.join("parameters")).unwrap();
        fs::write(source.join("parameters/input.dat"), b"qz8-elm72").unwrap();
        let config = root.path().join("config");
        let mut paths = GamePaths {
            assets: source.clone(),
            ..Default::default()
        };
        prepare(&mut paths, &config).unwrap();
        let previous = paths.assets.clone();
        let broken = previous.join("parameters");
        #[cfg(unix)]
        fs::remove_file(&broken).unwrap();
        #[cfg(windows)]
        fs::remove_dir(&broken).unwrap();
        fs::create_dir(&broken).unwrap();
        fs::write(broken.join("keep.dat"), b"qz8!elm72").unwrap();
        paths.assets = source.clone();
        prepare(&mut paths, &config).unwrap();
        assert_ne!(paths.assets, previous);
        assert_eq!(
            fs::canonicalize(paths.assets.join("parameters")).unwrap(),
            fs::canonicalize(source.join("parameters")).unwrap()
        );
        assert_eq!(fs::read(broken.join("keep.dat")).unwrap(), b"qz8!elm72");
        assert_eq!(
            fs::read(source.join("parameters/input.dat")).unwrap(),
            b"qz8-elm72"
        );
        assert!(!source.join("Standard").exists());
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;
    #[test]
    fn legacy_unmarked_views_are_preserved_and_replaced_without_edits() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        fs::create_dir_all(source.join("gamedata")).unwrap();
        let config = root.path().join("config");
        let mut paths = GamePaths {
            assets: source.clone(),
            ..Default::default()
        };
        prepare(&mut paths, &config).unwrap();
        let legacy = paths.assets.clone();
        fs::remove_file(legacy.join(OWNER)).unwrap();
        fs::write(legacy.join("keep.dat"), b"qz8-elm72").unwrap();
        paths.assets = source.clone();
        prepare(&mut paths, &config).unwrap();
        assert_ne!(paths.assets, legacy);
        assert!(!legacy.join(OWNER).exists());
        assert_eq!(fs::read(legacy.join("keep.dat")).unwrap(), b"qz8-elm72");
        assert!(!source.join(OWNER).exists());
        assert!(!source.join("Standard").exists());
    }
    #[test]
    fn blocked_private_storage_has_a_plain_recovery_message_and_can_retry() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        fs::create_dir_all(source.join("gamedata")).unwrap();
        let config = root.path().join("blocked");
        fs::write(&config, b"qz8!elm72").unwrap();
        let mut paths = GamePaths {
            assets: source.clone(),
            ..Default::default()
        };
        let error = prepare(&mut paths, &config).unwrap_err();
        assert!(error.contains("free disk space and folder permissions"));
        assert!(error.contains("original game files are unchanged"));
        assert_eq!(fs::read(&config).unwrap(), b"qz8!elm72");
        fs::remove_file(&config).unwrap();
        prepare(&mut paths, &config).unwrap();
        assert!(paths.assets.join("Standard").is_dir());
        assert!(!source.join("Standard").exists());
    }
}

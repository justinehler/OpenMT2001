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
    let view = config_directory.join("installations").join(key);
    crate::durable_write::create_directories(&view)
        .map_err(|e| format!("Cannot create '{}': {e}", view.display()))?;
    for name in ["parameters", "scripts", "profiles", "US"] {
        let target = source.content_join(name);
        if target.is_dir() {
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
    paths.assets = view;
    Ok(())
}

/// Presents two source folders as one: `over` wins where both have a file, and
/// folders found in both are merged. Only the view's own folders are real; all
/// their contents are links into the source.
fn merge(under: &Path, over: &Path, view: &Path) -> Result<(), String> {
    match fs::symlink_metadata(view) {
        Ok(found) if found.is_dir() => {}
        Ok(_) => return Err(stale(view, over)),
        Err(_) => {
            fs::create_dir(view).map_err(|e| format!("Cannot create '{}': {e}", view.display()))?
        }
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

fn stale(link: &Path, target: &Path) -> String {
    format!(
        "Asset alias '{}' does not point to '{}'. Remove that alias and run --setup again.",
        link.display(),
        target.display()
    )
}

fn link_failed(link: &Path, target: &Path, error: std::io::Error) -> String {
    format!(
        "Cannot create asset alias '{}' to '{}': {error}",
        link.display(),
        target.display()
    )
}

fn link_directory(target: &Path, link: &Path) -> Result<(), String> {
    if fs::symlink_metadata(link).is_ok() {
        return if fs::canonicalize(link).ok() == fs::canonicalize(target).ok() {
            Ok(())
        } else {
            Err(stale(link, target))
        };
    }
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let result = junction::create(target, link);
    #[cfg(not(any(unix, windows)))]
    let result = Err(std::io::Error::other(
        "Directory aliases are unsupported on this platform",
    ));
    result.map_err(|e| link_failed(link, target, e))
}

/// Replaces any earlier entry of the view; removing a link leaves its source.
/// Windows file links need extra rights, so a hard link or private copy is used.
fn link_file(target: &Path, link: &Path) -> Result<(), String> {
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
}

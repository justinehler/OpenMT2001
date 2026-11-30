//! Directory aliases for the installed layout, without copying original data.
use super::GamePaths;
use crate::content_path::ContentPath as _;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

/// All existing consumers keep their extracted-installer namespace. Unix uses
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
    fs::create_dir_all(&view).map_err(|e| format!("Cannot create '{}': {e}", view.display()))?;
    for (alias, name) in [
        ("Standard", "gamedata"),
        ("parameters", "parameters"),
        ("scripts", "scripts"),
        ("profiles", "profiles"),
    ] {
        let target = source.content_join(name);
        if !target.is_dir() {
            continue;
        }
        let link = view.join(alias);
        if fs::symlink_metadata(&link).is_ok() {
            if fs::canonicalize(&link).ok().as_deref() != Some(target.as_path()) {
                return Err(format!(
                    "Asset alias '{}' does not point to '{}'. Remove that alias and run --setup again.",
                    link.display(),
                    target.display()
                ));
            }
            continue;
        }
        #[cfg(unix)]
        let result = std::os::unix::fs::symlink(&target, &link);
        #[cfg(windows)]
        let result = junction::create(&target, &link);
        #[cfg(not(any(unix, windows)))]
        let result = Err(std::io::Error::other(
            "Directory aliases are unsupported on this platform",
        ));
        result.map_err(|e| {
            format!(
                "Cannot create asset alias '{}' to '{}': {e}",
                link.display(),
                target.display()
            )
        })?;
    }
    paths.assets = view;
    Ok(())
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
}

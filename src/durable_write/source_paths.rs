//! Process-wide exclusion of selected read-only input trees from engine writes.
//! Resolve existing ancestors so a missing output path or a directory alias
//! cannot bypass containment checks. Callers register inputs before UI writes.
use crate::content_path::ContentPath as _;
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{OnceLock, RwLock},
};

static SOURCES: OnceLock<RwLock<Vec<PathBuf>>> = OnceLock::new();
fn sources() -> &'static RwLock<Vec<PathBuf>> {
    SOURCES.get_or_init(Default::default)
}

fn resolved(path: &Path) -> io::Result<PathBuf> {
    let mut result = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            // A bare drive prefix names the volume device, not a directory:
            // canonicalizing it fails on Windows ("Incorrect function").
            Component::Prefix(_) => result.push(component.as_os_str()),
            _ => {
                result.push(component.as_os_str());
                match crate::path_resolve::canonicalize(&result) {
                    Ok(actual) => result = actual,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        // A dangling alias is not an absent output directory.
                        if fs::symlink_metadata(&result).is_ok() {
                            return Err(error);
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    }
    Ok(result)
}
fn game_roots(game: &crate::player_config::GamePaths) -> Vec<PathBuf> {
    let mut roots = vec![
        game.assets.clone(),
        game.scene_root.clone(),
        game.language.clone(),
        game.executable.clone(),
        game.intro_map.clone(),
    ];
    // A standalone overridden file does not make its containing download or
    // config directory a game installation. Recognizable installed layouts do.
    if let Some(parent) = game.executable.parent()
        && ["gamedata", "Standard", "max"]
            .iter()
            .any(|name| parent.content_join(name).is_dir())
    {
        roots.push(parent.to_owned());
    }
    roots
}
fn check_against(destination: &Path, roots: &[PathBuf]) -> io::Result<()> {
    let destination = resolved(destination)?;
    for root in roots {
        if destination.starts_with(root) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Engine storage overlaps read-only game inputs; choose a separate profile/config directory",
            ));
        }
    }
    Ok(())
}
pub fn protect(roots: &[PathBuf]) -> io::Result<()> {
    let resolved_roots = roots
        .iter()
        .map(|p| resolved(p))
        .collect::<io::Result<Vec<_>>>()?;
    let mut sources = sources()
        .write()
        .map_err(|_| io::Error::other("Source directory protection is unavailable"))?;
    for root in resolved_roots {
        if !sources.contains(&root) {
            sources.push(root);
        }
    }
    Ok(())
}
pub fn protect_game(game: &crate::player_config::GamePaths) -> io::Result<()> {
    protect_game_at(game, None, &[])
}
/// A saved asset view is engine-owned directory structure containing aliases
/// into protected inputs. Recognize it only at the exact path derived by the
/// setup publisher, under this config directory, with no redirected parents.
pub fn protect_game_at(
    game: &crate::player_config::GamePaths,
    config_file: Option<&Path>,
    backing: &[PathBuf],
) -> io::Result<()> {
    use sha2::{Digest, Sha256};
    let mut roots = game_roots(game);
    if let Some(config_directory) = config_file.and_then(Path::parent) {
        let config_directory = resolved(config_directory)?;
        let mut candidates = backing.to_vec();
        candidates.extend(game.scene_root.parent().map(Path::to_owned));
        candidates.extend(game.executable.parent().map(Path::to_owned));
        for source in candidates.iter().filter(|path| path.is_dir()) {
            let source = crate::path_resolve::canonicalize(source)?;
            let key = format!(
                "{:x}",
                Sha256::digest(source.as_os_str().as_encoded_bytes())
            );
            let expected = config_directory.join("installations").join(key);
            if crate::path_resolve::canonicalize(&game.assets)
                .ok()
                .as_ref()
                == Some(&expected)
                && fs::symlink_metadata(&expected).is_ok_and(|m| m.file_type().is_dir())
            {
                roots.remove(0); // The wrapper is owned; its backing is input.
                roots.push(source);
                break;
            }
        }
    }
    let roots = roots
        .into_iter()
        .filter(|path| path.exists())
        .collect::<Vec<_>>();
    protect(&roots)
}
pub fn check(destination: &Path) -> io::Result<()> {
    let sources = sources()
        .read()
        .map_err(|_| io::Error::other("Source directory protection is unavailable"))?;
    check_against(destination, &sources)
}
/// Validate managed children before profile registration/recovery can remove
/// stale engine records. Source data imported beside these folders is allowed.
pub fn check_profile(root: &Path) -> io::Result<()> {
    check(root)?;
    for (folder, _) in crate::user_files::MANAGED_FOLDERS {
        check_readable(&root.join(folder))?;
    }
    // A folder the operating system will not let the engine look into (no
    // permission, or a plain file where the folder belongs) cannot be a way
    // to write into a protected source, so it is skipped here. The front end
    // reports such a folder to the player by name (`user_files`).
    match fs::read_dir(root.join("profiles")) {
        Ok(entries) => {
            for entry in entries {
                let Ok(entry) = entry else { continue };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() || kind.is_symlink() {
                    check_readable(&entry.path())?;
                    check_readable(&entry.path().join("saves"))?;
                }
            }
        }
        Err(error) if error.raw_os_error().is_some() => {}
        Err(error) => return Err(error),
    }
    Ok(())
}
/// [`check`], except that a path the operating system refuses to resolve is
/// skipped instead of failing.
fn check_readable(destination: &Path) -> io::Result<()> {
    match resolved(destination) {
        Ok(_) => check(destination),
        Err(error) if error.raw_os_error().is_some() => Ok(()),
        Err(error) => Err(error),
    }
}
/// Config writes also enforce the boundary when used outside the frontend.
pub fn check_game(destination: &Path, game: &crate::player_config::GamePaths) -> io::Result<()> {
    let roots = game_roots(game)
        .iter()
        .map(|p| resolved(p))
        .collect::<io::Result<Vec<_>>>()?;
    check_against(destination, &roots)
}
pub fn check_source(destination: &Path, source: &Path) -> io::Result<()> {
    check_against(destination, &[resolved(source)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_overlap_is_refused_before_creating_any_engine_files() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("keep.dat"), b"Bq7!input#k6").unwrap();
        protect(std::slice::from_ref(&source)).unwrap();
        assert_eq!(
            super::super::write(&source.join("nested/settings.bin"), b"new")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
        assert_eq!(fs::read(source.join("keep.dat")).unwrap(), b"Bq7!input#k6");
        super::super::write(&root.path().join("engine/settings.bin"), b"new").unwrap();
    }
    #[test]
    fn lexical_parents_and_missing_descendants_cannot_bypass_source_exclusion() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        fs::create_dir(&source).unwrap();
        let roots = vec![fs::canonicalize(&source).unwrap()];
        assert!(check_against(&source.join("not-created/../settings.bin"), &roots).is_err());
        assert!(
            check_against(
                &root.path().join("engine/../invented-install/settings.bin"),
                &roots
            )
            .is_err()
        );
        assert!(check_against(&root.path().join("engine/settings.bin"), &roots).is_ok());
        // A source imported under the engine's application root is valid;
        // engine settings are its sibling, rather than inside the input tree.
        assert!(check_against(&root.path().join("config.json"), &roots).is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn parent_and_destination_aliases_cannot_redirect_engine_writes_to_source() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        let engine = root.path().join("engine");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&engine).unwrap();
        let original = source.join("keep.dat");
        fs::write(&original, b"Bq7!input#k6").unwrap();
        protect(std::slice::from_ref(&source)).unwrap();
        std::os::unix::fs::symlink(&source, engine.join("campaign")).unwrap();
        std::os::unix::fs::symlink(&original, engine.join("settings.bin")).unwrap();
        for target in [engine.join("campaign/new.bin"), engine.join("settings.bin")] {
            assert_eq!(
                super::super::write(&target, b"new").unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
        }
        assert_eq!(fs::read(original).unwrap(), b"Bq7!input#k6");
        assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
    }
    #[cfg(unix)]
    #[test]
    fn broken_parent_aliases_are_refused_without_creating_their_targets() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("absent-input");
        let alias = root.path().join("engine-alias");
        std::os::unix::fs::symlink(&missing, &alias).unwrap();
        assert!(check(&alias.join("settings.bin")).is_err());
        assert!(!missing.exists());
    }
    #[test]
    fn launcher_config_refuses_source_overlap_without_registering_global_state() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        fs::create_dir(&source).unwrap();
        let game = crate::player_config::GamePaths {
            assets: source.clone(),
            scene_root: source.join("scenes"),
            executable: source.join("binary.dat"),
            intro_map: source.join("scripts/intro.dat"),
            language: source.join("language"),
        };
        let config = crate::player_config::Config {
            game: Some(game),
            ..Default::default()
        };
        let target = source.join("config.json");
        fs::write(&target, b"Bq7!prior#f2").unwrap();
        assert!(config.save(&target).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"Bq7!prior#f2");
        assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
        config
            .save(&root.path().join("engine/config.json"))
            .unwrap();
    }
    #[test]
    fn launcher_config_protects_pre_overlay_source_as_well_as_effective_paths() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        fs::create_dir(&source).unwrap();
        let target = source.join("config.json");
        fs::write(&target, b"Bq7!prior#f2").unwrap();
        let mut config = crate::player_config::Config::default();
        config
            .extensions
            .insert("setup_source".into(), serde_json::json!({"path": source}));
        assert!(config.save(&target).is_err());
        assert_eq!(fs::read(target).unwrap(), b"Bq7!prior#f2");
        config
            .save(&root.path().join("engine/config.json"))
            .unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn managed_profile_aliases_are_refused_before_recovery_cleanup() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        let engine = root.path().join("engine");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&engine).unwrap();
        protect(std::slice::from_ref(&source)).unwrap();
        for folder in [
            "campaign",
            "options",
            "tokens",
            "saves",
            "profiles",
            "texture-overrides",
        ] {
            std::os::unix::fs::symlink(&source, engine.join(folder)).unwrap();
            assert!(check_profile(&engine).is_err());
            fs::remove_file(engine.join(folder)).unwrap();
        }
        fs::create_dir_all(engine.join("profiles/synthetic")).unwrap();
        std::os::unix::fs::symlink(&source, engine.join("profiles/synthetic/saves")).unwrap();
        assert!(check_profile(&engine).is_err());
        assert!(fs::read_dir(&source).unwrap().next().is_none());
    }
    #[cfg(unix)]
    #[test]
    fn publication_rechecks_destination_aliases_after_staging() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        fs::create_dir(&source).unwrap();
        let original = source.join("keep.dat");
        fs::write(&original, b"Bq7!input#k6").unwrap();
        protect(std::slice::from_ref(&source)).unwrap();
        let destination = root.path().join("engine/settings.bin");
        let mut stage = super::super::PreparedWrite::new(&destination).unwrap();
        stage.write_and_sync(b"new").unwrap();
        std::os::unix::fs::symlink(&original, &destination).unwrap();
        assert_eq!(
            stage.publish(true).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read(original).unwrap(), b"Bq7!input#k6");
        assert!(
            !destination
                .parent()
                .unwrap()
                .join(".openmt-write.tmp")
                .exists()
        );
    }

    #[cfg(unix)]
    #[test]
    fn retargeting_a_directory_alias_cannot_redirect_publication_or_cleanup() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("invented-install");
        let engine = root.path().join("owned-engine");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&engine).unwrap();
        let original = source.join("settings.bin");
        fs::write(&original, b"Bq7!input#k6").unwrap();
        protect(std::slice::from_ref(&source)).unwrap();
        let alias = root.path().join("output");
        std::os::unix::fs::symlink(&engine, &alias).unwrap();
        let mut stage = super::super::PreparedWrite::new(&alias.join("settings.bin")).unwrap();
        stage.write_and_sync(b"new").unwrap();
        fs::remove_file(&alias).unwrap();
        std::os::unix::fs::symlink(&source, &alias).unwrap();
        stage.publish(true).unwrap();
        assert_eq!(fs::read(original).unwrap(), b"Bq7!input#k6");
        assert_eq!(fs::read(engine.join("settings.bin")).unwrap(), b"new");
        assert!(!engine.join(".openmt-write.tmp").exists());
        assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
    }
    fn invented_view(root: &Path) -> (crate::player_config::GamePaths, PathBuf, PathBuf) {
        use sha2::{Digest, Sha256};
        let source = root.join("invented-install");
        fs::create_dir(&source).unwrap();
        let source = fs::canonicalize(source).unwrap();
        let config = root.join("engine/config.json");
        let key = format!(
            "{:x}",
            Sha256::digest(source.as_os_str().as_encoded_bytes())
        );
        let view = config.parent().unwrap().join("installations").join(key);
        let game = crate::player_config::GamePaths {
            assets: view,
            scene_root: source.join("scenes"),
            executable: source.join("binary.dat"),
            intro_map: source.join("scripts/intro.dat"),
            language: source.join("language"),
        };
        (game, config, source)
    }
    #[test]
    fn managed_asset_view_stays_writable_while_backing_inputs_are_protected() {
        let root = tempfile::tempdir().unwrap();
        let (game, config, source) = invented_view(root.path());
        fs::create_dir_all(&game.assets).unwrap();
        // The source is inferred from the supplied scene location, as well as
        // setup metadata, so choosing an install's parent folder also works.
        protect_game_at(&game, Some(&config), &[]).unwrap();
        super::super::write(&game.assets.join("engine-marker"), b"new").unwrap();
        assert!(super::super::write(&source.join("engine-marker"), b"new").is_err());
        assert!(fs::read_dir(source).unwrap().next().is_none());
    }
    #[cfg(unix)]
    #[test]
    fn redirected_asset_view_cannot_exempt_an_original_source_tree() {
        let root = tempfile::tempdir().unwrap();
        let (game, config, source) = invented_view(root.path());
        fs::create_dir_all(game.assets.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&source, &game.assets).unwrap();
        protect_game_at(&game, Some(&config), std::slice::from_ref(&source)).unwrap();
        assert!(super::super::write(&game.assets.join("engine-marker"), b"new").is_err());
        assert!(fs::read_dir(source).unwrap().next().is_none());
    }
    #[test]
    fn installed_parent_detection_is_case_insensitive_but_file_overrides_stay_narrow() {
        let root = tempfile::tempdir().unwrap();
        let install = root.path().join("invented-install");
        fs::create_dir_all(install.join("GameData")).unwrap();
        let assets = root.path().join("separate-assets");
        fs::create_dir(&assets).unwrap();
        let mut game = crate::player_config::GamePaths {
            assets: assets.clone(),
            scene_root: assets.join("scenes"),
            language: assets.join("language"),
            executable: install.join("binary.dat"),
            intro_map: assets.join("intro.dat"),
        };
        protect_game(&game).unwrap();
        assert!(super::super::write(&install.join("profile/settings.bin"), b"new").is_err());
        game.executable = root.path().join("standalone.dat");
        fs::write(&game.executable, b"Bq7!input#k6").unwrap();
        protect_game(&game).unwrap();
        super::super::write(&root.path().join("engine/settings.bin"), b"new").unwrap();
        assert!(super::super::write(&game.executable, b"new").is_err());
        assert_eq!(fs::read(game.executable).unwrap(), b"Bq7!input#k6");
    }
}

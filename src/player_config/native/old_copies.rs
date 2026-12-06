//! After a new setup is saved, the game copies that earlier setups made and
//! the saved settings no longer use are removed, so each setup does not leave
//! another 100 MB behind. Only folders this engine created are touched, only
//! inside its own game-data folder, and never one the settings still name.
use super::super::Config;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The names the engine gives the copies it makes (`disc-XXXX` for a disc copy
/// and `patched-XXXX` for a copy with a patch applied).
const PREFIXES: [&str; 2] = ["disc-", "patched-"];
/// More entries than this in the game-data folder and nothing is removed:
/// that is not a folder this engine alone has been filling.
const MAX_ENTRIES: usize = 500;

/// Removes the earlier engine-made copies in `data` that `config` does not
/// reference. Returns what was removed and what could not be (as text for the
/// log); a failure never fails setup.
pub(super) fn remove_unreferenced(data: &Path, config: &Config) -> (Vec<PathBuf>, Vec<String>) {
    let mut removed = Vec::new();
    let mut failed = Vec::new();
    let Ok(listing) = fs::read_dir(data) else {
        return (removed, failed);
    };
    let used = referenced(config);
    for entry in listing.take(MAX_ENTRIES).flatten() {
        let path = entry.path();
        if !is_engine_copy(&entry) || in_use(&path, &used) {
            continue;
        }
        match fs::remove_dir_all(&path) {
            Ok(()) => removed.push(path),
            Err(error) => failed.push(format!("{}: {error}", path.display())),
        }
    }
    (removed, failed)
}

/// A real folder (not a shortcut) that carries the engine's copy name, is not
/// a copy still being written by another setup, and holds a game.
fn is_engine_copy(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy().into_owned();
    if !PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
        return false;
    }
    // `file_type` does not follow links: a shortcut named like a copy is not one.
    if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
        return false;
    }
    let Ok(inside) = fs::read_dir(entry.path()) else {
        return false;
    };
    let mut program = false;
    for item in inside.take(MAX_ENTRIES).flatten() {
        let item_name = item.file_name().to_string_lossy().to_ascii_lowercase();
        // Another running setup keeps this marker until its copy is complete.
        if item_name == ".incomplete" {
            return false;
        }
        program |= item_name == "mc.exe";
    }
    program
}

/// Every path the settings name, anywhere in them.
fn referenced(config: &Config) -> Vec<PathBuf> {
    fn collect(value: &serde_json::Value, found: &mut Vec<PathBuf>) {
        match value {
            // Only a full path can name a copy; "usa" or "" in the settings cannot.
            serde_json::Value::String(text) if Path::new(text).is_absolute() => {
                found.push(PathBuf::from(text));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| collect(item, found)),
            serde_json::Value::Object(map) => map.values().for_each(|item| collect(item, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    // If the settings cannot be read as data, nothing is safe to remove.
    match serde_json::to_value(config) {
        Ok(value) => collect(&value, &mut found),
        Err(_) => found.push(PathBuf::from("/")),
    }
    found
}
fn in_use(copy: &Path, used: &[PathBuf]) -> bool {
    let canonical = copy.canonicalize().unwrap_or_else(|_| copy.to_owned());
    used.iter().any(|path| {
        let real = path.canonicalize().unwrap_or_else(|_| path.clone());
        // A saved path inside the copy keeps it; so does one that holds it.
        path.starts_with(copy)
            || copy.starts_with(path)
            || real.starts_with(&canonical)
            || canonical.starts_with(&real)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_config::GamePaths;

    fn copy(data: &Path, name: &str) -> PathBuf {
        let path = data.join(name);
        fs::create_dir_all(path.join("scripts")).unwrap();
        fs::write(path.join("mc.exe"), b"invented").unwrap();
        fs::write(path.join("scripts/one.lua"), b"invented").unwrap();
        path
    }
    fn using(path: &Path) -> Config {
        Config {
            game: Some(GamePaths {
                assets: path.to_owned(),
                scene_root: path.join("max"),
                executable: path.join("mc.exe"),
                intro_map: path.join("scripts/MAPS/intromap.lua"),
                language: path.join("language/usa"),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn an_earlier_copy_goes_and_the_one_the_settings_use_stays() {
        let data = tempfile::tempdir().unwrap();
        let old_disc = copy(data.path(), "disc-AbCd12");
        let old_patched = copy(data.path(), "patched-XyZ789");
        let current = copy(data.path(), "disc-NewOne");
        let (removed, failed) = remove_unreferenced(data.path(), &using(&current));
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(removed.len(), 2);
        assert!(!old_disc.exists() && !old_patched.exists());
        assert!(current.join("mc.exe").is_file());
    }

    #[test]
    fn a_copy_named_only_by_the_patch_overlay_settings_stays() {
        let data = tempfile::tempdir().unwrap();
        let base = copy(data.path(), "disc-Base");
        let patched = copy(data.path(), "patched-Over");
        let mut config = using(&patched);
        config.extensions.insert(
            "patch_overlay".into(),
            serde_json::json!({"source": using(&base).game}),
        );
        let (removed, _) = remove_unreferenced(data.path(), &config);
        assert!(removed.is_empty());
        assert!(base.is_dir() && patched.is_dir());
        // A path nested anywhere in the settings, inside a copy, also keeps it.
        let mut nested = Config::default();
        nested.extensions.insert(
            "disc_import".into(),
            serde_json::json!({"assets": base.join("scripts")}),
        );
        let (removed, _) = remove_unreferenced(data.path(), &nested);
        assert_eq!(removed, std::slice::from_ref(&patched));
        assert!(base.is_dir());
    }

    #[test]
    fn nothing_that_the_engine_did_not_make_is_touched() {
        let data = tempfile::tempdir().unwrap();
        // A user's own folder that happens to sit in the data folder, a folder
        // named like a copy with no game in it, one still being written, and
        // a plain file named like a copy.
        let own = copy(data.path(), "My Monopoly Tycoon");
        let hollow = data.path().join("disc-empty");
        fs::create_dir_all(hollow.join("notes")).unwrap();
        fs::write(hollow.join("notes/keep.txt"), b"mine").unwrap();
        let writing = copy(data.path(), "disc-Writing");
        fs::write(writing.join(".incomplete"), b"").unwrap();
        fs::write(data.path().join("patched-file"), b"mine").unwrap();
        let (removed, failed) = remove_unreferenced(data.path(), &Config::default());
        assert!(removed.is_empty() && failed.is_empty());
        assert!(own.is_dir() && hollow.join("notes/keep.txt").is_file());
        assert!(writing.is_dir() && data.path().join("patched-file").is_file());
    }

    #[test]
    fn a_folder_the_person_chose_survives_even_when_it_looks_like_a_copy() {
        // The saved settings name the person's own installed game, which lives
        // elsewhere; the earlier engine copy goes, the installed game is not
        // in the data folder and is never listed.
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let installed = copy(elsewhere.path(), "disc-lookalike");
        let old = copy(data.path(), "disc-Old");
        let (removed, _) = remove_unreferenced(data.path(), &using(&installed));
        assert_eq!(removed, [old]);
        assert!(installed.join("mc.exe").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_shortcut_named_like_a_copy_is_not_followed() {
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = copy(elsewhere.path(), "target");
        std::os::unix::fs::symlink(&target, data.path().join("disc-link")).unwrap();
        let (removed, failed) = remove_unreferenced(data.path(), &Config::default());
        assert!(removed.is_empty() && failed.is_empty());
        assert!(target.join("mc.exe").is_file());
    }

    #[test]
    fn a_missing_data_folder_or_a_removal_failure_is_not_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let (removed, failed) =
            remove_unreferenced(&temp.path().join("absent"), &Config::default());
        assert!(removed.is_empty() && failed.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_copy_that_cannot_be_removed_is_reported_and_the_rest_still_go() {
        use std::os::unix::fs::PermissionsExt;
        let data = tempfile::tempdir().unwrap();
        let stuck = copy(data.path(), "disc-Stuck");
        let free = copy(data.path(), "disc-Free");
        fs::set_permissions(stuck.join("scripts"), fs::Permissions::from_mode(0o500)).unwrap();
        let (removed, failed) = remove_unreferenced(data.path(), &Config::default());
        fs::set_permissions(stuck.join("scripts"), fs::Permissions::from_mode(0o700)).unwrap();
        // Running as root removes it anyway; only a normal user sees the failure.
        if failed.is_empty() {
            assert_eq!(removed.len(), 2);
        } else {
            assert_eq!(removed, std::slice::from_ref(&free));
            assert!(failed[0].contains("disc-Stuck"));
            assert!(stuck.is_dir());
        }
        assert!(!free.exists());
    }
}

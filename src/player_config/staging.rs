//! Keep any engine import referenced by a published configuration, including
//! when publication succeeded but its final durability check returned an error.
use super::Config;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Written into every game copy the engine makes (`disc-XXXXXX`,
/// `patched-XXXXXX`). Cleaning up earlier copies removes only a folder that
/// carries it, never one that merely looks like a copy by its name: a player
/// can name their own game folder `disc-rip` or `patched-1.4`.
pub(super) const MANAGED_MARKER: &str = ".openmt2001-managed-copy";

pub(super) struct Directory {
    temporary: Option<tempfile::TempDir>,
    publication: Option<PathBuf>,
}
impl From<tempfile::TempDir> for Directory {
    fn from(temporary: tempfile::TempDir) -> Self {
        Self {
            temporary: Some(temporary),
            publication: None,
        }
    }
}
impl Directory {
    pub fn path(&self) -> &Path {
        self.temporary
            .as_ref()
            .expect("active engine import")
            .path()
    }
    pub fn watch_config(&mut self, file: &Path) {
        self.publication = Some(file.to_path_buf());
    }
    pub fn keep(mut self) -> PathBuf {
        self.temporary.take().expect("active engine import").keep()
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let (Some(directory), Some(file)) = (&self.temporary, &self.publication) else {
            return;
        };
        let published = match Config::load(file) {
            Ok(config) => config.game.is_some_and(|game| {
                [
                    &game.assets,
                    &game.scene_root,
                    &game.executable,
                    &game.intro_map,
                    &game.language,
                ]
                .into_iter()
                .any(|path| path.starts_with(directory.path()))
            }),
            // An unreadable, existing configuration may already reference this
            // import. Preserving private data is safer than deleting it.
            Err(_) => file.is_file(),
        };
        if published && let Some(directory) = self.temporary.take() {
            let _ = fs::remove_file(directory.path().join(".incomplete"));
            let _ = directory.keep();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_config::GamePaths;
    #[test]
    fn unpublished_cancelled_import_is_removed() {
        let root = tempfile::tempdir().unwrap();
        let mut stage = Directory::from(tempfile::tempdir_in(root.path()).unwrap());
        let path = stage.path().to_path_buf();
        let file = root.path().join("config.json");
        Config::default().save(&file).unwrap();
        stage.watch_config(&file);
        drop(stage);
        assert!(!path.exists());
        assert!(Config::load(&file).unwrap().game.is_none());
    }
    #[test]
    fn published_import_survives_returning_before_explicit_retain() {
        let root = tempfile::tempdir().unwrap();
        let mut stage = Directory::from(tempfile::tempdir_in(root.path()).unwrap());
        let path = stage.path().to_path_buf();
        fs::write(path.join("invented.dat"), b"qz8-elm72").unwrap();
        let file = root.path().join("config.json");
        stage.watch_config(&file);
        Config {
            game: Some(GamePaths {
                assets: path.clone(),
                ..Default::default()
            }),
            ..Default::default()
        }
        .save(&file)
        .unwrap();
        drop(stage);
        assert_eq!(fs::read(path.join("invented.dat")).unwrap(), b"qz8-elm72");
    }
    #[test]
    fn unreadable_published_metadata_keeps_private_data_conservatively() {
        let root = tempfile::tempdir().unwrap();
        let mut stage = Directory::from(tempfile::tempdir_in(root.path()).unwrap());
        let path = stage.path().to_path_buf();
        let file = root.path().join("config.json");
        fs::write(&file, b"qz8!elm72").unwrap();
        stage.watch_config(&file);
        drop(stage);
        assert!(path.is_dir());
        assert_eq!(fs::read(file).unwrap(), b"qz8!elm72");
    }
}

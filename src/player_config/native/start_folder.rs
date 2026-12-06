//! Where a file chooser opens. Without a start folder, desktop choosers open
//! on an empty "Recent" list. Setup starts them where a person most likely
//! keeps what they are looking for: the folder of their last pick, else
//! Downloads, else their home folder.
use std::path::{Path, PathBuf};

/// `env` reads an environment variable and `is_dir` asks the filesystem; both
/// are passed in so every case can be tested without touching a real home.
pub(super) fn start_directory(
    last_pick: Option<&Path>,
    env: impl Fn(&str) -> Option<PathBuf>,
    is_dir: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let absolute = |name: &str| env(name).filter(|path| path.is_absolute());
    // The folder that holds the last pick, so the pick itself is in view.
    if let Some(folder) = last_pick.and_then(Path::parent)
        && is_dir(folder)
    {
        return Some(folder.to_owned());
    }
    let home = absolute("HOME").or_else(|| absolute("USERPROFILE"));
    absolute("XDG_DOWNLOAD_DIR")
        .into_iter()
        .chain(home.iter().map(|home| home.join("Downloads")))
        .chain(home.clone())
        .find(|folder| is_dir(folder))
}

/// The start folder on this machine.
pub(super) fn default_start(last_pick: Option<&Path>) -> Option<PathBuf> {
    start_directory(
        last_pick,
        |name| std::env::var_os(name).map(PathBuf::from),
        Path::is_dir,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// An absolute root that exists in the spelling of every platform (a
    /// `/home/me` path is not absolute on Windows).
    fn root() -> PathBuf {
        std::env::temp_dir().join("invented-start-folder-root")
    }
    fn env(pairs: &[(&str, PathBuf)]) -> impl Fn(&str) -> Option<PathBuf> {
        let map: HashMap<String, PathBuf> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        move |name| map.get(name).cloned()
    }
    fn exists<'a>(folders: &'a [PathBuf]) -> impl Fn(&Path) -> bool + 'a {
        move |path| folders.iter().any(|folder| folder == path)
    }

    #[test]
    fn the_folder_of_the_last_pick_comes_first() {
        let home = root().join("me");
        let folders = [home.join("Games"), home.join("Downloads"), home.clone()];
        let found = start_directory(
            Some(&home.join("Games").join("Game Folder")),
            env(&[("HOME", home.clone())]),
            exists(&folders),
        );
        assert_eq!(found, Some(home.join("Games")));
    }

    #[test]
    fn downloads_is_next_then_home() {
        let home = root().join("me");
        let both = [home.join("Downloads"), home.clone()];
        assert_eq!(
            start_directory(None, env(&[("HOME", home.clone())]), exists(&both)),
            Some(home.join("Downloads"))
        );
        // The last pick's folder is gone: fall back instead of opening nowhere.
        assert_eq!(
            start_directory(
                Some(&root().join("gone").join("x")),
                env(&[("HOME", home.clone())]),
                exists(&both)
            ),
            Some(home.join("Downloads"))
        );
        let only_home = [home.clone()];
        assert_eq!(
            start_directory(None, env(&[("HOME", home.clone())]), exists(&only_home)),
            Some(home.clone())
        );
        assert_eq!(
            start_directory(None, env(&[("HOME", home)]), |_| false),
            None
        );
    }

    #[test]
    fn a_configured_downloads_folder_and_a_windows_profile_are_used() {
        let home = root().join("me");
        let configured = root().join("data").join("dl");
        let folders = [configured.clone(), home.join("Downloads"), home.clone()];
        assert_eq!(
            start_directory(
                None,
                env(&[
                    ("HOME", home.clone()),
                    ("XDG_DOWNLOAD_DIR", configured.clone())
                ]),
                exists(&folders)
            ),
            Some(configured)
        );
        // Windows has USERPROFILE and no HOME.
        assert_eq!(
            start_directory(
                None,
                env(&[("USERPROFILE", home.clone())]),
                exists(&folders)
            ),
            Some(home.join("Downloads"))
        );
    }

    #[test]
    fn a_relative_or_missing_home_is_never_used() {
        let anything = |_: &Path| true;
        assert_eq!(
            start_directory(
                None,
                env(&[("HOME", PathBuf::from("relative/home"))]),
                anything
            ),
            None
        );
        assert_eq!(start_directory(None, env(&[]), anything), None);
    }
}

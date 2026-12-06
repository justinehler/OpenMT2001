//! Engine provenance belongs in the host's log (and `--version`), never in game
//! pixels or the window's title bar.
pub const VERSION: &str = env!("OPENMT_BUILD_VERSION");
pub const COMMIT: &str = env!("OPENMT_BUILD_COMMIT");

pub fn startup_line() -> String {
    format!("OpenMT2001 {VERSION} (commit {COMMIT})")
}

/// The title of the game window: the game's name, always. What the game is
/// doing is shown by the game, not by the title bar.
pub fn window_title() -> &'static str {
    "OpenMT2001"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    #[test]
    fn the_window_title_is_the_game_name_only() {
        assert_eq!(window_title(), "OpenMT2001");
    }

    #[test]
    fn log_keeps_full_commit() {
        assert_eq!(
            startup_line(),
            format!("OpenMT2001 {VERSION} (commit {COMMIT})")
        );
    }

    /// The title is set once, when the window is made. Nothing in the game's
    /// interface may change it again with a state string.
    #[test]
    fn no_frontend_code_changes_the_window_title() {
        fn scan(directory: &Path, found: &mut Vec<String>) {
            for entry in fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = fs::read_to_string(&path).unwrap();
                    for (number, line) in text.lines().enumerate() {
                        if line.contains(concat!(".set", "_title(")) {
                            found.push(format!("{}:{}", path.display(), number + 1));
                        }
                    }
                }
            }
        }
        let frontend = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/bin/frontend");
        let mut found = Vec::new();
        scan(&frontend, &mut found);
        assert!(
            found.is_empty(),
            "window title changes in the frontend: {found:?}"
        );
    }
}

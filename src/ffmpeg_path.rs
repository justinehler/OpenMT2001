//! Resolve the separate decoder without depending on the working directory.
use std::path::{Path, PathBuf};

/// Explicit flag, environment override, executable sibling, then PATH.
/// On macOS current_exe is already inside Contents/MacOS.
pub fn resolve(explicit: Option<PathBuf>) -> PathBuf {
    choose(
        explicit,
        std::env::var_os("OPENMT2001_FFMPEG").map(PathBuf::from),
        std::env::current_exe().ok(),
        |path| path.is_file(),
    )
}

fn choose(
    explicit: Option<PathBuf>,
    environment: Option<PathBuf>,
    executable: Option<PathBuf>,
    is_file: impl Fn(&Path) -> bool,
) -> PathBuf {
    explicit
        .or(environment)
        .or_else(|| {
            let executable = executable?;
            let sibling = executable.parent()?.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            });
            is_file(&sibling).then_some(sibling)
        })
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_override_environment_and_bundle_even_if_missing() {
        assert_eq!(
            choose(Some("flag".into()), Some("env".into()), None, |_| true),
            PathBuf::from("flag")
        );
        assert_eq!(
            choose(None, Some("env".into()), Some("game".into()), |_| true),
            PathBuf::from("env")
        );
    }

    #[test]
    fn bundle_is_next_to_executable_including_macos_app() {
        for directory in ["/install", "/install/OpenMT2001.app/Contents/MacOS"] {
            let executable = Path::new(directory).join("openmt2001");
            let sibling = Path::new(directory).join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            });
            assert_eq!(
                choose(None, None, Some(executable), |path| path == sibling),
                sibling
            );
        }
    }

    #[test]
    fn missing_bundle_or_executable_falls_back_to_path() {
        for executable in [None, Some(PathBuf::from("/install/game"))] {
            assert_eq!(
                choose(None, None, executable, |_| false),
                PathBuf::from("ffmpeg")
            );
        }
    }
}

#[cfg(test)]
mod unicode_path_tests {
    use super::*;
    #[test]
    fn explicit_and_environment_decoder_paths_keep_spaces_and_unicode() {
        let path = PathBuf::from("A player's café 東京/decoder folder/ffmpeg");
        assert_eq!(choose(Some(path.clone()), None, None, |_| false), path);
        assert_eq!(choose(None, Some(path.clone()), None, |_| false), path);
    }
}

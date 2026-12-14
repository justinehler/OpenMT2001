//! The real folder or file behind a path the player picked.
//!
//! `fs::canonicalize` is the right tool for refusing links that lead out of a
//! source, but it is not reliable for the roots of drives: on Windows it can
//! fail with "Incorrect function" for the root of an optical or virtual drive,
//! and such a drive is exactly where a game disc is. Every place that resolves
//! a source the player chose goes through this module, so a disc in `D:\`
//! works everywhere or nowhere.
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

/// What resolves a path; `fs::canonicalize` except in tests that stand in for
/// a drive that refuses it.
pub(crate) type Canonicalize = fn(&Path) -> io::Result<PathBuf>;

/// The real folder or file behind `path`, and why the system refused to give
/// it when the answer is the path's own absolute spelling instead.
///
/// The fallback is the absolute path as written, and only for something that
/// exists, is not a link (a link is what canonicalizing protects against) and
/// has no `..`.
pub(crate) fn resolve_with(
    path: &Path,
    canonicalize: Canonicalize,
) -> io::Result<(PathBuf, Option<io::Error>)> {
    let refused = match canonicalize(path) {
        Ok(real) => return Ok((real, None)),
        Err(error) => error,
    };
    match as_written(path) {
        Ok(absolute) => Ok((absolute, Some(refused))),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("{error}; resolving it said: {refused}"),
        )),
    }
}

/// The absolute spelling of a path that exists, is not a link and has no `..`.
fn as_written(path: &Path) -> io::Result<PathBuf> {
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::Error::other("it is a link"));
    }
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(io::Error::other("it contains .."));
    }
    std::path::absolute(path)
}

/// What the system says the real path is.
pub(crate) fn system(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// `fs::canonicalize`, except that a path the system will not resolve but that
/// exists, is not a link and has no `..` (the root of an optical drive) is
/// returned as its absolute spelling.
///
/// When there is no such fallback the system's own error is returned as it
/// was, so callers can still tell "not there" or "not allowed" from the rest.
pub(crate) fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    match system(path) {
        Ok(real) => Ok(real),
        Err(refused) => as_written(path).map_err(|_| refused),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refuses(_: &Path) -> io::Result<PathBuf> {
        Err(io::Error::other("Incorrect function. (os error 1)"))
    }

    #[test]
    fn a_path_the_system_will_not_resolve_is_used_as_written_when_it_exists() {
        let temp = tempfile::tempdir().unwrap();
        let (real, refused) = resolve_with(temp.path(), refuses).unwrap();
        assert_eq!(real, std::path::absolute(temp.path()).unwrap());
        assert!(refused.unwrap().to_string().contains("Incorrect function"));
        // A path the system does resolve is the system's answer, with no note.
        let (real, refused) = resolve_with(temp.path(), system).unwrap();
        assert_eq!(real, fs::canonicalize(temp.path()).unwrap());
        assert!(refused.is_none());
    }

    #[test]
    fn a_missing_link_or_dotted_path_is_not_resolved_by_the_fallback() {
        let temp = tempfile::tempdir().unwrap();
        let missing = resolve_with(&temp.path().join("absent"), refuses).unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        assert!(missing.to_string().contains("Incorrect function"));
        let dotted = temp.path().join("a/../b");
        fs::create_dir_all(temp.path().join("a")).unwrap();
        fs::create_dir_all(temp.path().join("b")).unwrap();
        assert!(
            resolve_with(&dotted, refuses)
                .unwrap_err()
                .to_string()
                .contains("..")
        );
        #[cfg(unix)]
        {
            let link = temp.path().join("link");
            std::os::unix::fs::symlink(temp.path().join("b"), &link).unwrap();
            assert!(
                resolve_with(&link, refuses)
                    .unwrap_err()
                    .to_string()
                    .contains("link")
            );
        }
    }

    #[test]
    fn the_shared_canonicalize_matches_the_system_for_ordinary_paths() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("file"), b"x").unwrap();
        assert_eq!(
            canonicalize(&temp.path().join("file")).unwrap(),
            fs::canonicalize(temp.path().join("file")).unwrap()
        );
        // What cannot be resolved keeps the system's own error, so a caller
        // can still tell "not there" and "not allowed" from the rest.
        let absent = canonicalize(&temp.path().join("absent")).unwrap_err();
        assert_eq!(absent.kind(), io::ErrorKind::NotFound);
        assert!(absent.raw_os_error().is_some(), "{absent}");
        assert!(canonicalize(&temp.path().join("absent")).is_err());
    }
}

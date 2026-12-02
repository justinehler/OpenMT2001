//! Locates the original game files and oracle captures that original-backed
//! tests read.
//!
//! The repository never ships original data. Tests that need it ask for it by
//! name, for example `fixtures::path("EXE")`, and are marked `#[ignore]` so the
//! default suite stays self-contained. A name resolves, in order, from:
//!
//! 1. the environment variable `OPENMT2001_<NAME>`, as a one-off override;
//! 2. the manifest `manifest.toml` inside the directory named by
//!    `OPENMT2001_FIXTURES`. Relative manifest paths are relative to that
//!    directory.
//!
//! Names may be written with or without the `OPENMT2001_` prefix.
//!
//! Fixture paths are read-only inputs. When a test passes a fixture to code
//! that can write it, use [`ScratchDirectory::copy_fixture`] and keep the
//! directory alive until that code has finished.
//!
//! The manifest is a flat TOML table. Each entry is either a path string or an
//! inline table whose `path` key holds the path. Other keys, such as `sha256`,
//! are for the tool that assembles the fixture directory and are ignored here:
//!
//! ```toml
//! EXE = { path = "originals/mc.exe", sha256 = "..." }
//! LANGUAGE = "originals/US/language/usa"
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub mod setup_media;

const PREFIX: &str = "OPENMT2001_";
const ROOT_VARIABLE: &str = "OPENMT2001_FIXTURES";
const MANIFEST: &str = "manifest.toml";

/// The ffmpeg the audio tests decode the original's music with: the `FFMPEG`
/// fixture (`OPENMT2001_FFMPEG` or the manifest) when it is set, else
/// `ffmpeg` on the `PATH`. Never a path relative to the working directory,
/// which differs per package under cargo.
pub fn ffmpeg() -> PathBuf {
    optional("FFMPEG").unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

/// Returns the location of a required fixture.
///
/// # Panics
///
/// Panics with a message that starts with `missing fixture` when the name is
/// neither overridden in the environment nor listed in the manifest.
pub fn path(name: &str) -> PathBuf {
    optional(name).unwrap_or_else(|| {
        let name = bare(name);
        panic!(
            "missing fixture {name}: set {PREFIX}{name}, or list it in the manifest under \
             {ROOT_VARIABLE} ({})",
            describe_root()
        )
    })
}

/// Returns the location of a fixture when one is configured.
pub fn optional(name: &str) -> Option<PathBuf> {
    let name = bare(name);
    if let Some(value) = std::env::var_os(format!("{PREFIX}{name}")).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(value));
    }
    let manifest = manifest().as_ref()?;
    manifest
        .entries
        .get(name)
        .map(|relative| manifest.root.join(relative))
}

/// Returns an existing, absolute directory that a test may create uniquely
/// named children in. This is a shared root, not an owned test directory; use
/// [`ScratchDirectory::new`] for isolated data that is removed on drop.
///
/// `OPENMT2001_<NAME>` overrides the location. Otherwise the directory is
/// `<NAME>` (lowercased) under `OPENMT2001_SCRATCH`, or under the system
/// temporary directory when that is unset.
pub fn scratch(name: &str) -> PathBuf {
    let name = bare(name);
    let directory = std::env::var_os(format!("{PREFIX}{name}"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("OPENMT2001_SCRATCH")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("openmt2001-scratch"))
                .join(name.to_ascii_lowercase())
        });
    std::fs::create_dir_all(&directory)
        .unwrap_or_else(|error| panic!("cannot create scratch {}: {error}", directory.display()));
    std::path::absolute(&directory).unwrap_or(directory)
}

/// Exclusively creates a fresh child of [`scratch`], independent of clock
/// resolution. The caller owns the directory and must arrange its cleanup.
/// Prefer [`ScratchDirectory::new`] when the directory need not outlive its owner.
pub fn unique_scratch(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    create_unique_scratch(&scratch(name), || {
        format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
    })
}

fn create_unique_scratch(root: &Path, mut next: impl FnMut() -> String) -> PathBuf {
    loop {
        let path = root.join(next());
        match std::fs::create_dir(&path) {
            Ok(()) => return path,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("cannot create scratch {}: {error}", path.display()),
        }
    }
}

/// An exclusively owned test directory, removed on drop, including unwinding.
#[must_use = "keep the scratch owner alive until all directory users have finished"]
pub struct ScratchDirectory(pub PathBuf);

impl ScratchDirectory {
    pub fn new(name: &str) -> Self {
        Self(unique_scratch(name))
    }

    /// Copies a required fixture file into this owned directory for writing.
    /// The copy is independent of the source, including its permissions.
    /// Each fixture name may be copied once per directory.
    pub fn copy_fixture(&self, name: &str) -> PathBuf {
        self.copy_file(bare(name), &path(name))
    }

    fn copy_file(&self, name: &str, source: &Path) -> PathBuf {
        use std::io::Write;

        let destination = self.0.join(name.to_ascii_lowercase());
        let bytes = std::fs::read(source)
            .unwrap_or_else(|error| panic!("cannot read fixture {}: {error}", source.display()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .unwrap_or_else(|error| {
                panic!("cannot create scratch {}: {error}", destination.display())
            });
        file.write_all(&bytes).unwrap_or_else(|error| {
            panic!("cannot copy fixture to {}: {error}", destination.display())
        });
        destination
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bare(name: &str) -> &str {
    name.strip_prefix(PREFIX).unwrap_or(name)
}

fn describe_root() -> String {
    match std::env::var_os(ROOT_VARIABLE) {
        Some(root) => format!("currently {}", Path::new(&root).display()),
        None => "currently unset".into(),
    }
}

struct Manifest {
    root: PathBuf,
    entries: HashMap<String, String>,
}

fn manifest() -> &'static Option<Manifest> {
    static MANIFEST_CACHE: OnceLock<Option<Manifest>> = OnceLock::new();
    MANIFEST_CACHE.get_or_init(|| {
        let root = PathBuf::from(std::env::var_os(ROOT_VARIABLE).filter(|v| !v.is_empty())?);
        let file = root.join(MANIFEST);
        let text = std::fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", file.display()));
        let entries =
            parse(&text).unwrap_or_else(|error| panic!("invalid {}: {error}", file.display()));
        Some(Manifest { root, entries })
    })
}

/// Parses the flat TOML subset described in the module documentation.
fn parse(text: &str) -> Result<HashMap<String, String>, String> {
    let mut entries = HashMap::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let mut cursor = Cursor(line.trim());
        if cursor.is_finished() {
            continue;
        }
        let key = cursor
            .key()
            .ok_or(format!("line {number}: expected a name"))?;
        cursor.expect('=', number)?;
        let path = if cursor.eat('{') {
            let mut path = None;
            loop {
                let field = cursor
                    .key()
                    .ok_or(format!("line {number}: expected a field name"))?;
                cursor.expect('=', number)?;
                let value = cursor.string(number)?;
                if field == "path" {
                    path = Some(value);
                }
                if cursor.eat('}') {
                    break;
                }
                cursor.expect(',', number)?;
            }
            path.ok_or(format!("line {number}: {key} has no path"))?
        } else {
            cursor.string(number)?
        };
        if !cursor.is_finished() {
            return Err(format!("line {number}: unexpected trailing text"));
        }
        if entries.insert(key.to_owned(), path).is_some() {
            return Err(format!("line {number}: {key} is listed twice"));
        }
    }
    Ok(entries)
}

struct Cursor<'a>(&'a str);

impl<'a> Cursor<'a> {
    fn skip_space(&mut self) {
        self.0 = self.0.trim_start();
    }

    fn is_finished(&mut self) -> bool {
        self.skip_space();
        self.0.is_empty() || self.0.starts_with('#')
    }

    fn eat(&mut self, token: char) -> bool {
        self.skip_space();
        match self.0.strip_prefix(token) {
            Some(rest) => {
                self.0 = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, token: char, line: usize) -> Result<(), String> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(format!("line {line}: expected `{token}`"))
        }
    }

    fn key(&mut self) -> Option<&'a str> {
        self.skip_space();
        let end = self
            .0
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(self.0.len());
        let (key, rest) = self.0.split_at(end);
        self.0 = rest;
        (!key.is_empty()).then_some(key)
    }

    fn string(&mut self, line: usize) -> Result<String, String> {
        self.skip_space();
        if let Some(rest) = self.0.strip_prefix('\'') {
            let end = rest
                .find('\'')
                .ok_or(format!("line {line}: unterminated string"))?;
            self.0 = &rest[end + 1..];
            return Ok(rest[..end].to_owned());
        }
        let rest = self
            .0
            .strip_prefix('"')
            .ok_or(format!("line {line}: expected a quoted string"))?;
        let mut value = String::new();
        let mut characters = rest.char_indices();
        while let Some((at, character)) = characters.next() {
            match character {
                '"' => {
                    self.0 = &rest[at + 1..];
                    return Ok(value);
                }
                '\\' => match characters.next().map(|(_, escaped)| escaped) {
                    Some('\\') => value.push('\\'),
                    Some('"') => value.push('"'),
                    Some('t') => value.push('\t'),
                    _ => return Err(format!("line {line}: unsupported escape")),
                },
                other => value.push(other),
            }
        }
        Err(format!("line {line}: unterminated string"))
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn writable_fixture_copies_preserve_source_and_isolate_runs() {
        let source_root = super::ScratchDirectory::new("WRITABLE_FIXTURE_TESTS");
        let source = source_root.0.join("source");
        std::fs::write(&source, b"initial progress").unwrap();
        let original_permissions = std::fs::metadata(&source).unwrap().permissions();
        let mut permissions = original_permissions.clone();
        permissions.set_readonly(true);
        std::fs::set_permissions(&source, permissions).unwrap();

        let first = super::ScratchDirectory::new("WRITABLE_FIXTURE_TESTS");
        let second = super::ScratchDirectory::new("WRITABLE_FIXTURE_TESTS");
        let first_path = first.copy_file("PROFILE", &source);
        let second_path = second.copy_file("PROFILE", &source);
        assert_ne!(first_path, second_path);
        assert_eq!(std::fs::read(&first_path).unwrap(), b"initial progress");
        std::fs::write(&first_path, b"completed progress").unwrap();
        assert_eq!(std::fs::read(&second_path).unwrap(), b"initial progress");
        assert_eq!(std::fs::read(&source).unwrap(), b"initial progress");
        drop(first);
        assert!(!first_path.exists());
        assert!(second_path.exists());
        // Windows cannot remove a read-only source during directory cleanup.
        std::fs::set_permissions(&source, original_permissions).unwrap();
    }

    #[test]
    fn scratch_retries_existing_files_and_directories_without_touching_them() {
        let root = super::ScratchDirectory::new("SCRATCH_ALLOCATION_TESTS");
        std::fs::create_dir(root.0.join("directory")).unwrap();
        std::fs::write(root.0.join("file"), b"keep").unwrap();
        let mut names = ["directory", "file", "fresh"].into_iter();
        let path = super::create_unique_scratch(&root.0, || names.next().unwrap().into());
        assert_eq!(path, root.0.join("fresh"));
        assert!(path.is_dir());
        assert_eq!(std::fs::read(root.0.join("file")).unwrap(), b"keep");
        assert!(root.0.join("directory").is_dir());
    }

    #[test]
    fn scratch_isolates_parallel_owners_and_cleans_up_after_unwinding() {
        let mut owners = std::thread::scope(|scope| {
            let workers = (0..32)
                .map(|i| {
                    scope.spawn(move || {
                        let owner = super::ScratchDirectory::new("SCRATCH_ALLOCATION_TESTS");
                        std::fs::write(owner.0.join("owner"), i.to_string()).unwrap();
                        (i, owner)
                    })
                })
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .map(|w| w.join().unwrap())
                .collect::<Vec<_>>()
        });
        let paths = owners
            .iter()
            .map(|(_, owner)| owner.0.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            paths.iter().collect::<std::collections::HashSet<_>>().len(),
            32
        );
        for (i, owner) in &owners {
            assert_eq!(
                std::fs::read_to_string(owner.0.join("owner")).unwrap(),
                i.to_string()
            );
        }
        let (_, first) = owners.pop().unwrap();
        let removed = first.0.clone();
        drop(first);
        assert!(!removed.exists());
        for (i, owner) in &owners {
            assert_eq!(
                std::fs::read_to_string(owner.0.join("owner")).unwrap(),
                i.to_string()
            );
        }
        drop(owners);
        assert!(paths.iter().all(|path| !path.exists()));

        let mut path = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let owner = super::ScratchDirectory::new("SCRATCH_ALLOCATION_TESTS");
            path = Some(owner.0.clone());
            panic!("exercise scratch cleanup");
        }));
        assert!(result.is_err());
        assert!(!path.unwrap().exists());
    }

    #[test]
    fn parses_plain_and_table_entries() {
        let entries = parse(
            "# private fixtures\n\
             \n\
             EXE = { path = \"originals/Essential/mc.exe\", sha256 = \"00ff\" }\n\
             LANGUAGE = 'originals/US/language/usa' # a directory\n\
             QUOTED = \"with \\\"quotes\\\" and \\\\ slash\"\n",
        )
        .unwrap();
        assert_eq!(entries["EXE"], "originals/Essential/mc.exe");
        assert_eq!(entries["LANGUAGE"], "originals/US/language/usa");
        assert_eq!(entries["QUOTED"], "with \"quotes\" and \\ slash");
        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn rejects_malformed_entries() {
        for text in [
            "EXE",
            "EXE = unquoted",
            "EXE = { sha256 = \"00\" }",
            "EXE = \"a\" trailing",
            "EXE = \"a\"\nEXE = \"b\"",
            "EXE = \"unterminated",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn prefixed_and_bare_names_are_the_same_fixture() {
        assert_eq!(super::bare("OPENMT2001_EXE"), "EXE");
        assert_eq!(super::bare("EXE"), "EXE");
    }
}

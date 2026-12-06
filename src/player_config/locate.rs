//! Looks for a copy of the game the player already has, so setup can offer it
//! before asking them to find it themselves.
//!
//! The search is read-only and bounded. It reads only the short per-OS list of
//! places in [`environment::places`] (program folders, Wine prefixes, mounted
//! volumes, the usual download folders), never follows a symlink found while
//! listing a folder (a Wine prefix's drive links are read on purpose), never
//! reads a network mount, and stops at a wall-clock time budget, an entry budget and a
//! candidate limit. A folder or disc image is offered only when it passes the
//! same checks the chooser path applies to a selected source.
mod environment;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

use super::{GamePaths, content, disc::DiscPlan, discovery};
use crate::{content_path::ContentPath as _, iso9660::IsoImage};
pub use environment::{Environment, Place};
use std::{
    collections::{HashSet, VecDeque},
    fs, io,
    ops::RangeInclusive,
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// An installed game folder.
    Installed,
    /// A disc, or a copy of one, as a folder.
    DiscFolder,
    /// An ISO-style disc image file.
    DiscImage,
    /// An installed game from the original installer's Minimum setup type: it
    /// keeps the scene archive on the disc, so setup cannot use it alone. Never
    /// offered as a choice; the first-run question only says it was found.
    MinimumInstall,
    /// An installed game that lacks other files setup needs (see
    /// `Candidate::missing`). Recorded like a Minimum install: never offered.
    IncompleteInstall,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    /// The folder or image setup would use; what the chooser would return.
    pub path: PathBuf,
    pub source: Source,
    /// The executable's recognized version, for installed games.
    pub version: Option<&'static str>,
    /// For an installed game setup would refuse: the files it lacks, named
    /// relative to the game folder.
    pub missing: Vec<String>,
    order: usize,
}
impl Candidate {
    #[cfg(test)]
    pub(crate) fn for_tests(path: PathBuf, source: Source, version: Option<&'static str>) -> Self {
        Self {
            path,
            source,
            version,
            missing: Vec::new(),
            order: 0,
        }
    }
    /// Smaller is better: an installed copy needs no copying, a disc folder
    /// is quicker to read than an image, and 1.4 is what the rules target.
    fn rank(&self) -> (u8, u8, usize) {
        let version = match self.version {
            Some("1.4") => 0,
            Some("1.3") => 1,
            Some("1.2") => 2,
            Some("1.0") => 3,
            _ => 4,
        };
        let source = match self.source {
            Source::Installed => 0,
            Source::DiscFolder => 1,
            Source::DiscImage => 2,
            Source::MinimumInstall => 3,
            Source::IncompleteInstall => 4,
        };
        (source, version, self.order)
    }
}

#[derive(Clone, Debug)]
pub struct Limits {
    /// Wall-clock time for the whole search, validation included.
    pub budget: Duration,
    /// Directory entries read across all places.
    pub max_entries: usize,
    /// Files opened to check for a disc image.
    pub max_images: usize,
    pub max_candidates: usize,
    /// The original disc holds well over 100 MB of cabinets and scene data;
    /// nothing smaller or beyond a dual-layer DVD is opened as an image.
    pub image_bytes: RangeInclusive<u64>,
    /// How long past the budget `find_with` waits for a search stuck in a
    /// system call (a share that stopped answering).
    pub grace: Duration,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            budget: Duration::from_secs(8),
            max_entries: 40_000,
            max_images: 32,
            max_candidates: 12,
            image_bytes: 100 << 20..=9 << 30,
            grace: Duration::from_secs(2),
        }
    }
}

/// The disc's top folder and the InstallShield files the disc check reads
/// first (the same names `disc` looks for).
const TITLE_FOLDER: &str = "Monopoly Tycoon";
const CABINET_HEADER: &str = "data1.hdr";
const CABINET: &str = "data1.cab";
/// Folder levels read below any one place, and prefixes expanded per place.
const MAX_PREFIXES: usize = 24;
const MAX_DIRECTORY_ENTRIES: usize = 4096;
/// Lines the search writes to the log about places it did not use: enough for
/// every place of a normal machine, never more.
const MAX_NOTES: usize = 100;
/// The Wine registry file of a prefix is a few megabytes.
const MAX_REGISTRY_BYTES: u64 = 16 << 20;

struct Child {
    name: String,
    path: PathBuf,
    directory: bool,
    len: u64,
}

struct Walk<'a> {
    env: &'a Environment,
    limits: &'a Limits,
    deadline: Instant,
    cancel: &'a AtomicBool,
    sink: &'a Mutex<Vec<Candidate>>,
    entries: usize,
    images: usize,
    stopped: bool,
    seen_dirs: HashSet<PlaceKey>,
    seen_files: HashSet<PlaceKey>,
    seen_prefixes: HashSet<PathBuf>,
    network: Vec<PathBuf>,
    /// Resolves a place to its real folder; `fs::canonicalize` except in
    /// tests that stand in for a drive that refuses it.
    canonicalize: fn(&Path) -> io::Result<PathBuf>,
    /// Entries left out because they are links or not plain files and folders.
    skipped_links: usize,
    /// Entries left out because the system would not give them up.
    skipped_unreadable: usize,
    /// Places already reported as left out or unreadable, so a place reached
    /// from several roots is mentioned once.
    reported: HashSet<PlaceKey>,
    notes: Vec<String>,
}

/// Runs the whole search on this thread. Candidates are published to `sink` as
/// they pass validation, so a caller that gives up still has them.
pub fn search_into(
    env: &Environment,
    limits: &Limits,
    cancel: &AtomicBool,
    sink: &Mutex<Vec<Candidate>>,
) -> Walked {
    search_with(env, limits, cancel, sink, system_canonicalize)
}

fn search_with(
    env: &Environment,
    limits: &Limits,
    cancel: &AtomicBool,
    sink: &Mutex<Vec<Candidate>>,
    canonicalize: fn(&Path) -> io::Result<PathBuf>,
) -> Walked {
    let mut walk = Walk {
        env,
        limits,
        deadline: Instant::now() + limits.budget,
        cancel,
        sink,
        entries: 0,
        images: 0,
        stopped: false,
        seen_dirs: HashSet::new(),
        seen_files: HashSet::new(),
        seen_prefixes: HashSet::new(),
        network: env
            .mounts
            .iter()
            .filter(|mount| environment::is_network(&mount.fs))
            .map(|mount| mount.point.clone())
            .collect(),
        canonicalize,
        skipped_links: 0,
        skipped_unreadable: 0,
        reported: HashSet::new(),
        notes: Vec::new(),
    };
    let places = environment::places(env);
    let drives: Vec<String> = env
        .drives
        .iter()
        .map(|drive| format!("{} ({:?})", shown(&drive.root), drive.kind))
        .collect();
    walk.note(format!(
        "{} places to look in; drives: {}",
        places.len(),
        if drives.is_empty() {
            "none listed".into()
        } else {
            drives.join(", ")
        }
    ));
    for place in places {
        if walk.out_of_budget() {
            break;
        }
        walk.run(&place);
    }
    let found = sink.lock().map_or(0, |found| {
        found
            .iter()
            .filter(|candidate| {
                !matches!(
                    candidate.source,
                    Source::MinimumInstall | Source::IncompleteInstall
                )
            })
            .count()
    });
    walk.note(format!(
        "finished {}: {found} offered, {} entries read, {} left out as links, {} unreadable, {} disc images opened",
        if !walk.stopped {
            "complete"
        } else if walk.cancel.load(Ordering::Relaxed) {
            "early (cancelled or skipped)"
        } else if Instant::now() >= walk.deadline {
            "early (time budget used up)"
        } else {
            "early (entry or candidate limit reached)"
        },
        walk.entries,
        walk.skipped_links,
        walk.skipped_unreadable,
        walk.images,
    ));
    Walked {
        complete: !walk.stopped,
        entries_read: walk.entries,
        images_opened: walk.images,
        notes: walk.notes,
    }
}

/// What a search read, for tests of its bounds.
#[cfg_attr(not(test), allow(dead_code))]
pub struct Walked {
    /// False when a limit or a cancel stopped the search early.
    pub complete: bool,
    pub entries_read: usize,
    pub images_opened: usize,
    /// The lines the search wrote to the log.
    pub notes: Vec<String>,
}

/// [`search_into`] with its candidates in offer order.
#[cfg(test)]
pub fn search(env: &Environment, limits: &Limits, cancel: &AtomicBool) -> (Vec<Candidate>, Walked) {
    let sink = Mutex::new(Vec::new());
    let outcome = search_into(env, limits, cancel, &sink);
    (ranked(&sink), outcome)
}

fn ranked(sink: &Mutex<Vec<Candidate>>) -> Vec<Candidate> {
    let mut found = sink.lock().map(|found| found.clone()).unwrap_or_default();
    found.sort_by_key(Candidate::rank);
    found
}

impl Walk<'_> {
    fn out_of_budget(&mut self) -> bool {
        if !self.stopped {
            self.stopped = self.cancel.load(Ordering::Relaxed)
                || Instant::now() >= self.deadline
                || self.entries >= self.limits.max_entries
                || self
                    .sink
                    .lock()
                    .is_ok_and(|found| found.len() >= self.limits.max_candidates);
        }
        self.stopped
    }

    /// One line in the log (and in the returned notes) about what the search
    /// did with a place. Never game data, never more than [`MAX_NOTES`].
    fn note(&mut self, text: String) {
        let line = match self.notes.len() {
            n if n < MAX_NOTES => text,
            MAX_NOTES => "further notes left out".to_owned(),
            _ => return,
        };
        eprintln!("setup search: {line}");
        self.notes.push(line);
    }

    /// [`Self::note`] for a problem with `path`, once however many roots reach
    /// the same place.
    fn note_once(&mut self, path: &Path, text: String) {
        if self.reported.insert(place_key(path)) {
            self.note(text);
        }
    }

    /// A place or folder that was left out, and why.
    fn skipped(&mut self, path: &Path, error: &io::Error) {
        let reason = if error.kind() == io::ErrorKind::NotFound {
            "not present".to_owned()
        } else {
            error.to_string()
        };
        self.note_once(path, format!("left out {}: {reason}", shown(path)));
    }

    /// The real folder of `path`: [`resolve_with`], writing a line to the log
    /// when the system would not resolve it and its own spelling is used.
    fn resolve(&mut self, path: &Path) -> io::Result<PathBuf> {
        let (real, refused) = resolve_with(path, self.canonicalize)?;
        if let Some(error) = refused {
            self.note(format!(
                "{} could not be resolved ({error}); using it as written",
                shown(path)
            ));
        }
        Ok(real)
    }

    /// The real folder behind a place, unless it is somewhere the search must
    /// not read: the filesystem root, a folder holding the home folder, or a
    /// network mount. A Windows drive root is a place like any other: it is
    /// where a game disc is.
    fn open_place(&mut self, path: &Path) -> Option<PathBuf> {
        if self.out_of_budget() {
            return None;
        }
        let real = match self.resolve(path) {
            Ok(real) => real,
            Err(error) => {
                self.skipped(path, &error);
                return None;
            }
        };
        let home = self
            .env
            .home
            .as_deref()
            .and_then(|home| resolve_with(home, self.canonicalize).ok())
            .map(|(home, _)| home);
        let reason = if let Some(reason) = too_broad(&real, home.as_deref()) {
            reason
        } else if self.network.iter().any(|point| real.starts_with(point)) {
            "it is on a network share"
        } else if !real.is_dir() {
            "it is not a folder"
        } else {
            return Some(real);
        };
        self.note(format!("left out {}: {reason}", shown(path)));
        None
    }

    fn run(&mut self, place: &Place) {
        match place {
            Place::Programs { path, depth } => {
                if let Some(real) = self.open_place(path) {
                    self.scan(&real, *depth, false, false);
                }
            }
            Place::Exact(path) => {
                if let Some(real) = self.open_place(path)
                    && !self.examine(&real)
                {
                    self.note(format!("nothing to offer in {}", shown(path)));
                }
            }
            Place::Loose { path, depth } => {
                if let Some(real) = self.open_place(path) {
                    self.scan(&real, *depth, true, false);
                }
            }
            Place::Volume(path) => {
                if let Some(real) = self.open_place(path) {
                    if !self.examine(&real) {
                        self.note(format!(
                            "no game or disc at the top of {}; looking below it",
                            shown(path)
                        ));
                    }
                    self.scan(&real, 2, true, false);
                }
            }
            Place::Volumes(path) => {
                if let Some(real) = self.open_place(path) {
                    for child in self.list(&real) {
                        if child.directory && !self.stopped {
                            self.run(&Place::Volume(child.path));
                        }
                    }
                }
            }
            Place::Prefix(path) => {
                if let Some(real) = self.open_place(path) {
                    self.prefix(&real);
                }
            }
            Place::Prefixes(path) => {
                if let Some(real) = self.open_place(path) {
                    self.scan(&real, 1, false, true);
                }
            }
        }
    }

    /// One bounded listing, symlinks and unreadable entries skipped.
    fn list(&mut self, directory: &Path) -> Vec<Child> {
        let mut children = Vec::new();
        if self.out_of_budget() {
            return children;
        }
        let read = match fs::read_dir(directory) {
            Ok(read) => read,
            Err(error) => {
                self.note_once(
                    directory,
                    format!("cannot read {}: {error}", shown(directory)),
                );
                return children;
            }
        };
        for entry in read.take(MAX_DIRECTORY_ENTRIES) {
            if self.out_of_budget() {
                break;
            }
            self.entries += 1;
            let Ok(entry) = entry else {
                self.skipped_unreadable += 1;
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                self.skipped_unreadable += 1;
                continue;
            };
            // A symlink can loop, or lead out of the place; neither is read.
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) {
                self.skipped_links += 1;
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                self.skipped_unreadable += 1;
                continue;
            };
            let len = if kind.is_file() && is_image_name(&name) {
                entry.metadata().map_or(0, |meta| meta.len())
            } else {
                0
            };
            children.push(Child {
                name,
                path: entry.path(),
                directory: kind.is_dir(),
                len,
            });
        }
        children
    }

    /// Looks in `root` and the folders below it, `depth` listings deep, at
    /// folders named like the game and (at the top level) disc images.
    fn scan(&mut self, root: &Path, depth: u8, images: bool, prefixes: bool) {
        let mut queue = VecDeque::from([(root.to_owned(), 0u8)]);
        let mut expanded = 0;
        while let Some((directory, level)) = queue.pop_front() {
            if level >= depth {
                continue;
            }
            for child in self.list(&directory) {
                if self.stopped {
                    return;
                }
                if child.directory {
                    if is_title(&child.name) {
                        self.examine(&child.path);
                    }
                    if prefixes
                        && level == 0
                        && expanded < MAX_PREFIXES
                        && child.path.join("drive_c").is_dir()
                    {
                        expanded += 1;
                        self.prefix(&child.path);
                    }
                    // Hidden folders hold other programs' caches and settings.
                    if level + 1 < depth && !child.name.starts_with('.') {
                        queue.push_back((child.path, level + 1));
                    }
                } else if images && level == 0 {
                    self.image(&child);
                }
            }
        }
    }

    /// A Wine prefix: the folder the original installer recorded, and the
    /// program folders of each drive the prefix maps (`C:` is `drive_c`, the
    /// other letters are the links in `dosdevices`).
    fn prefix(&mut self, prefix: &Path) {
        if self.out_of_budget() || !self.seen_prefixes.insert(prefix.to_owned()) {
            return;
        }
        let drives = wine_drives(prefix);
        if let Some(text) = read_registry(&prefix.join("system.reg")) {
            self.entries += 64;
            if let Some(windows) = environment::wine_install_path(&text) {
                match environment::wine_split_path(&windows) {
                    Some((letter, below)) => {
                        match drives.iter().find(|(known, _)| *known == letter) {
                            Some((_, root)) => self.run(&Place::Exact(root.join(below))),
                            None => self.note(format!(
                                "left out {windows}, recorded in {}: the prefix has no drive {}:",
                                shown(prefix),
                                letter.to_ascii_uppercase()
                            )),
                        }
                    }
                    None => self.note(format!(
                        "left out {windows}, recorded in {}: not a plain Windows path",
                        shown(prefix)
                    )),
                }
            }
        }
        for (letter, root) in &drives {
            for place in environment::wine_drive_places(root, *letter == 'c') {
                self.run(&place);
            }
        }
    }

    /// Checks one folder that may be an installed game or a disc, whatever its
    /// name, and publishes it if it passes the chooser's own validation.
    /// False when the folder has nothing to offer.
    fn examine(&mut self, directory: &Path) -> bool {
        if self.out_of_budget() {
            return false;
        }
        let real = match self.resolve(directory) {
            Ok(real) => real,
            Err(error) => {
                self.skipped(directory, &error);
                return false;
            }
        };
        if !self.seen_dirs.insert(place_key(&real)) {
            return true;
        }
        self.entries += 1;
        match installed(&real, self.canonicalize) {
            Ok(Some(found)) => {
                self.seen_dirs.extend(found.covered);
                self.publish(found.path, found.source, found.version, found.missing);
                return true;
            }
            Ok(None) => {}
            Err(reason) => {
                self.note(format!(
                    "{} looks like an installed game but setup would not accept it: {reason}",
                    shown(directory)
                ));
                return false;
            }
        }
        if !has_disc_layout(&real) {
            return false;
        }
        // The disc's title folder is covered by the root's candidate, found
        // by name in the root's own listing (in the spelling stored on disk)
        // so a differently cased request cannot miss it.
        let child = crate::content_path::entry(&real, TITLE_FOLDER)
            .ok()
            .flatten()
            .unwrap_or_else(|| real.content_join(TITLE_FOLDER));
        self.seen_dirs.insert(place_key(&child));
        match DiscPlan::open(&real) {
            Ok(_) => {
                self.publish(plain(real), Source::DiscFolder, None, Vec::new());
                true
            }
            Err(error) => {
                self.note(format!(
                    "{} has the disc files but they were not accepted: {error}",
                    shown(directory)
                ));
                false
            }
        }
    }

    /// Cheap checks on a file first: name, size, then a bounded read of the
    /// volume descriptors. Only a survivor gets the full disc check.
    fn image(&mut self, child: &Child) {
        if !is_image_name(&child.name)
            || !self.limits.image_bytes.contains(&child.len)
            || self.images >= self.limits.max_images
            || self.out_of_budget()
        {
            return;
        }
        let real = match self.resolve(&child.path) {
            Ok(real) => real,
            Err(error) => {
                self.skipped(&child.path, &error);
                return;
            }
        };
        if !self.seen_files.insert(place_key(&real)) {
            return;
        }
        self.images += 1;
        match IsoImage::open(&real)
            .map(drop)
            .and_then(|()| DiscPlan::open(&real).map(drop))
        {
            Ok(()) => self.publish(plain(real), Source::DiscImage, None, Vec::new()),
            Err(error) => self.note(format!(
                "{} is not an image setup accepts: {error}",
                shown(&child.path)
            )),
        }
    }

    fn publish(
        &mut self,
        path: PathBuf,
        source: Source,
        version: Option<&'static str>,
        missing: Vec<String>,
    ) {
        let Ok(mut found) = self.sink.lock() else {
            return;
        };
        if found.iter().any(|known| known.path == path) {
            return;
        }
        let order = found.len();
        let line = if source == Source::MinimumInstall {
            format!(
                "found a Minimum install at {}: not offered, it needs the disc too",
                shown(&path)
            )
        } else if source == Source::IncompleteInstall {
            format!(
                "found an installed game at {} that lacks {} game files: not offered, setup would refuse it",
                shown(&path),
                missing.len()
            )
        } else {
            format!("offering {} ({source:?})", shown(&path))
        };
        found.push(Candidate {
            path,
            source,
            version,
            missing,
            order,
        });
        drop(found);
        self.note(line);
    }
}

/// Windows resolves folders to `\\?\C:\...`; the chooser returns `C:\...`.
#[cfg(windows)]
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}
#[cfg(not(windows))]
fn plain(path: PathBuf) -> PathBuf {
    path
}

/// What tells that a folder or image was already looked at, whichever way it
/// was spelled (`\\?\D:\Game`, `D:\Game`, a different case on a volume that
/// ignores case).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum PlaceKey {
    /// The file system's own identity: volume and file number. Two spellings
    /// of one folder share it, and two folders that differ only in case on a
    /// case-sensitive volume do not.
    #[cfg(unix)]
    Identity(u64, u64),
    /// The path itself, when the identity cannot be read.
    Path(PathBuf),
}

fn place_key(path: &Path) -> PlaceKey {
    #[cfg(unix)]
    if let Ok(metadata) = fs::metadata(path) {
        use std::os::unix::fs::MetadataExt as _;
        return PlaceKey::Identity(metadata.dev(), metadata.ino());
    }
    PlaceKey::Path(lexical_key(path))
}

/// A path as a comparable spelling when there is no identity: `\\?\` taken
/// off, and lower case on Windows, whose volumes ignore case (a path that
/// could not be canonicalized keeps the case it was written in, while a
/// listing gives the case stored on disk).
fn lexical_key(path: &Path) -> PathBuf {
    let path = plain(path.to_owned());
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path
    }
}

/// A path as the log shows it: one separator style, and without the `\\?\`
/// prefix Windows gives resolved paths.
fn shown(path: &Path) -> String {
    plain(path.to_owned())
        .components()
        .collect::<PathBuf>()
        .display()
        .to_string()
}

fn system_canonicalize(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// The real folder or file behind `path`, and why the system refused to give
/// it when the answer is the path's own absolute spelling instead.
///
/// `fs::canonicalize` is not reliable for the roots of drives: on Windows it
/// can fail with "Incorrect function" for the root of an optical or virtual
/// drive, and such a drive is exactly where a game disc is. The fallback is
/// the absolute path as written, and only for something that exists, is not a
/// link (a link is what canonicalizing protects against) and has no `..`.
fn resolve_with(
    path: &Path,
    canonicalize: fn(&Path) -> io::Result<PathBuf>,
) -> io::Result<(PathBuf, Option<io::Error>)> {
    let refused = match canonicalize(path) {
        Ok(real) => return Ok((real, None)),
        Err(error) => error,
    };
    let failure = |error: io::Error| {
        io::Error::new(
            error.kind(),
            format!("{error}; resolving it said: {refused}"),
        )
    };
    let metadata = fs::symlink_metadata(path).map_err(failure)?;
    if metadata.file_type().is_symlink() {
        return Err(failure(io::Error::other("it is a link")));
    }
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(failure(io::Error::other("it contains ..")));
    }
    let absolute = std::path::absolute(path).map_err(failure)?;
    Ok((absolute, Some(refused)))
}

/// A Windows drive root (`D:\` or `\\?\D:\`): no parent, but a place, not
/// the top of everything.
fn is_drive_root(path: &Path) -> bool {
    let mut parts = path.components();
    matches!(
        parts.next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    ) && matches!(parts.next(), Some(Component::RootDir))
        && parts.next().is_none()
}

/// Why a folder must not be searched: it is the top of the file system, or it
/// holds the home folder. A drive root is neither, whatever else is on it:
/// only the folders named like the game are opened in it.
fn too_broad(real: &Path, home: Option<&Path>) -> Option<&'static str> {
    if is_drive_root(real) {
        None
    } else if real.parent().is_none() {
        Some("it is the top of the file system")
    } else if home.is_some_and(|home| home != real && home.starts_with(real)) {
        Some("it holds the home folder")
    } else {
        None
    }
}

/// A folder the original installer or a Wine prefix would have written.
fn has_installed_layout(directory: &Path) -> bool {
    directory.content_join("gamedata").is_dir() && directory.content_join("mc.exe").is_file()
}

/// An installed game folder found by the search, and the folders it covers.
struct InstalledFolder {
    path: PathBuf,
    source: Source,
    version: Option<&'static str>,
    missing: Vec<String>,
    covered: Vec<PlaceKey>,
}

/// An installed game folder (or the folder holding one), judged the way setup
/// judges a chosen folder: the files the engine reads (`content::missing`)
/// first, then the startup check. `Ok(None)` when the folder is not laid out
/// like an installed game, `Err` with the reason when it is but setup would
/// refuse it. A folder that lacks files is still returned, as a Minimum or an
/// incomplete install, so the player can be told; it is never offered.
fn installed(
    directory: &Path,
    canonicalize: fn(&Path) -> io::Result<PathBuf>,
) -> Result<Option<InstalledFolder>, String> {
    let child = directory.content_join(TITLE_FOLDER);
    if !has_installed_layout(directory) && !has_installed_layout(&child) {
        return Ok(None);
    }
    let paths: GamePaths = super::discover(directory, None)?;
    let missing = content::fatal_gaps(&paths);
    let source = if missing.is_empty() {
        paths.validate()?;
        Source::Installed
    } else if content::only_scene_files(&missing) {
        Source::MinimumInstall
    } else {
        Source::IncompleteInstall
    };
    let version = discovery::digest(&paths.executable)
        .ok()
        .map(|hash| discovery::executable_version(&hash));
    let covered = [directory.to_owned(), child, paths.assets.clone()]
        .into_iter()
        .filter_map(|path| resolve_with(&path, canonicalize).ok())
        .map(|(path, _)| place_key(&path))
        .collect();
    Ok(Some(InstalledFolder {
        path: paths.assets,
        source,
        version,
        missing,
        covered,
    }))
}

fn has_disc_layout(directory: &Path) -> bool {
    let has_header = |folder: &Path| {
        folder.content_join(CABINET_HEADER).is_file() && folder.content_join(CABINET).is_file()
    };
    has_header(directory) || has_header(&directory.content_join(TITLE_FOLDER))
}

/// Folder names that can be this game. Other Monopoly titles are filtered out
/// later by validation; the engine's own folders are never the answer.
fn is_title(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    (name.contains("monopoly") || name.contains("tycoon")) && !name.contains("openmt")
}

fn is_image_name(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["iso", "img", "bin"]
                .iter()
                .any(|k| ext.eq_ignore_ascii_case(k))
        })
}

/// The drives of a Wine prefix as `(lower-case letter, folder)`: `C:` is its
/// `drive_c`, and `D:` to `Y:` are the links in `dosdevices` that point at a
/// folder (a link that names a device, or nothing, is no drive). `Z:` is the
/// whole file system and is never searched. The target is only named here;
/// `open_place` still refuses the file system root and network mounts.
fn wine_drives(prefix: &Path) -> Vec<(char, PathBuf)> {
    let links = prefix.join("dosdevices");
    let mut drives = vec![('c', prefix.join("drive_c"))];
    for letter in 'd'..='y' {
        if let Ok(target) = fs::read_link(links.join(format!("{letter}:"))) {
            drives.push((letter, links.join(target)));
        }
    }
    drives
}

fn read_registry(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_REGISTRY_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Searches on its own thread and waits at most the limits' budget plus a
/// short grace, so a share that stops answering costs a few seconds and no
/// more: the abandoned thread ends when its system call returns. With a
/// progress window, closing it skips the search. Returns the candidates in
/// offer order.
pub(crate) fn find_with(
    mut window: Option<super::disc::progress::ProgressWindow>,
    environment: impl FnOnce() -> Environment + Send + 'static,
    limits: Limits,
) -> Vec<Candidate> {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let cancel = Arc::new(AtomicBool::new(false));
    let (finished, done) = mpsc::channel();
    let give_up = Instant::now() + limits.budget + limits.grace;
    let worker = {
        let (sink, cancel) = (sink.clone(), cancel.clone());
        std::thread::Builder::new()
            .name("game-search".into())
            .spawn(move || {
                #[cfg(windows)]
                windows::do_not_ask_about_empty_drives();
                search_into(&environment(), &limits, &cancel, &sink);
                let _ = finished.send(());
            })
    };
    if worker.is_err() {
        return Vec::new();
    }
    let mut seen_window = false;
    let mut skipped = false;
    loop {
        if let Some(window) = window.as_mut() {
            if window.is_running() {
                seen_window = true;
            } else if seen_window {
                skipped = true;
                break;
            }
        }
        match done.recv_timeout(Duration::from_millis(50)) {
            Err(RecvTimeoutError::Timeout) if Instant::now() < give_up => {}
            _ => break,
        }
    }
    cancel.store(true, Ordering::Relaxed);
    if skipped {
        return Vec::new();
    }
    ranked(&sink)
}

/// Held while a test mounts a disc on the real machine (see
/// `tests::macos`), and by [`find`] in tests: a search of the real machine in
/// another test thread must not offer a volume that exists only for a moment.
#[cfg(test)]
pub(crate) static REAL_MACHINE: Mutex<()> = Mutex::new(());

/// The real machine, with the default limits.
pub(crate) fn find(window: Option<super::disc::progress::ProgressWindow>) -> Vec<Candidate> {
    #[cfg(test)]
    let _quiet = REAL_MACHINE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    find_with(window, Environment::current, Limits::default())
}

//! Looks for a copy of the game the player already has, so setup can offer it
//! before asking them to find it themselves.
//!
//! The search is read-only and bounded. It reads only the short per-OS list of
//! places in [`environment::places`] (program folders, Wine prefixes, mounted
//! volumes, the usual download folders), never follows a symlink, never reads a
//! network mount, and stops at a wall-clock time budget, an entry budget and a
//! candidate limit. A folder or disc image is offered only when it passes the
//! same checks the chooser path applies to a selected source.
mod environment;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

use super::{GamePaths, disc::DiscPlan, discovery};
use crate::{content_path::ContentPath as _, iso9660::IsoImage};
pub use environment::{Environment, Place};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    ops::RangeInclusive,
    path::{Path, PathBuf},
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
}

#[derive(Clone, Debug)]
pub struct Candidate {
    /// The folder or image setup would use; what the chooser would return.
    pub path: PathBuf,
    pub source: Source,
    /// The executable's recognized version, for installed games.
    pub version: Option<&'static str>,
    order: usize,
}
impl Candidate {
    #[cfg(test)]
    pub(crate) fn for_tests(path: PathBuf, source: Source, version: Option<&'static str>) -> Self {
        Self {
            path,
            source,
            version,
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
    seen_dirs: HashSet<PathBuf>,
    seen_files: HashSet<PathBuf>,
    seen_prefixes: HashSet<PathBuf>,
    network: Vec<PathBuf>,
}

/// Runs the whole search on this thread. Candidates are published to `sink` as
/// they pass validation, so a caller that gives up still has them.
pub fn search_into(
    env: &Environment,
    limits: &Limits,
    cancel: &AtomicBool,
    sink: &Mutex<Vec<Candidate>>,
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
    };
    for place in environment::places(env) {
        if walk.out_of_budget() {
            break;
        }
        walk.run(&place);
    }
    Walked {
        complete: !walk.stopped,
        entries_read: walk.entries,
        images_opened: walk.images,
    }
}

/// What a search read, for tests of its bounds.
#[cfg_attr(not(test), allow(dead_code))]
pub struct Walked {
    /// False when a limit or a cancel stopped the search early.
    pub complete: bool,
    pub entries_read: usize,
    pub images_opened: usize,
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

    /// The real folder behind a place, unless it is somewhere the search must
    /// not read: the filesystem root, a folder holding the home folder, or a
    /// network mount.
    fn open_place(&mut self, path: &Path) -> Option<PathBuf> {
        if self.out_of_budget() {
            return None;
        }
        let real = fs::canonicalize(path).ok()?;
        let broad = real.parent().is_none()
            || self.env.home.as_ref().is_some_and(|home| {
                fs::canonicalize(home).is_ok_and(|home| home != real && home.starts_with(&real))
            });
        let remote = self.network.iter().any(|point| real.starts_with(point));
        (real.is_dir() && !broad && !remote).then_some(real)
    }

    fn run(&mut self, place: &Place) {
        match place {
            Place::Programs { path, depth } => {
                if let Some(real) = self.open_place(path) {
                    self.scan(&real, *depth, false, false);
                }
            }
            Place::Exact(path) => {
                if let Some(real) = self.open_place(path) {
                    self.examine(&real);
                }
            }
            Place::Loose { path, depth } => {
                if let Some(real) = self.open_place(path) {
                    self.scan(&real, *depth, true, false);
                }
            }
            Place::Volume(path) => {
                if let Some(real) = self.open_place(path) {
                    self.examine(&real);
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
        let Ok(read) = fs::read_dir(directory) else {
            return children;
        };
        for entry in read.take(MAX_DIRECTORY_ENTRIES) {
            if self.out_of_budget() {
                break;
            }
            self.entries += 1;
            let Ok(entry) = entry else { continue };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            // A symlink can loop, or lead out of the place; neither is read.
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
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
    /// program folders of its `C:` drive.
    fn prefix(&mut self, prefix: &Path) {
        if self.out_of_budget() || !self.seen_prefixes.insert(prefix.to_owned()) {
            return;
        }
        if let Some(text) = read_registry(&prefix.join("system.reg")) {
            self.entries += 64;
            if let Some(path) = environment::wine_install_path(&text)
                .and_then(|windows| environment::wine_path_in_prefix(prefix, &windows))
            {
                self.run(&Place::Exact(path));
            }
        }
        for place in environment::prefix_places(prefix) {
            self.run(&place);
        }
    }

    /// Checks one folder that may be an installed game or a disc, whatever its
    /// name, and publishes it if it passes the chooser's own validation.
    fn examine(&mut self, directory: &Path) {
        if self.out_of_budget() {
            return;
        }
        let Ok(real) = fs::canonicalize(directory) else {
            return;
        };
        if !self.seen_dirs.insert(real.clone()) {
            return;
        }
        self.entries += 1;
        if let Some((candidate, covered)) = installed(&real) {
            self.seen_dirs.extend(covered);
            self.publish(candidate.0, candidate.1, candidate.2);
        } else if has_disc_layout(&real) {
            if let Ok(child) = real.content_join(TITLE_FOLDER).canonicalize() {
                self.seen_dirs.insert(child);
            }
            if DiscPlan::open(&real).is_ok() {
                self.publish(plain(real), Source::DiscFolder, None);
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
        let Ok(real) = fs::canonicalize(&child.path) else {
            return;
        };
        if !self.seen_files.insert(real.clone()) {
            return;
        }
        self.images += 1;
        if IsoImage::open(&real).is_ok() && DiscPlan::open(&real).is_ok() {
            self.publish(plain(real), Source::DiscImage, None);
        }
    }

    fn publish(&mut self, path: PathBuf, source: Source, version: Option<&'static str>) {
        let Ok(mut found) = self.sink.lock() else {
            return;
        };
        if found.iter().any(|known| known.path == path) {
            return;
        }
        let order = found.len();
        found.push(Candidate {
            path,
            source,
            version,
            order,
        });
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

/// A folder the original installer or a Wine prefix would have written.
fn has_installed_layout(directory: &Path) -> bool {
    directory.content_join("gamedata").is_dir() && directory.content_join("mc.exe").is_file()
}

/// An installed game folder (or the folder holding one) that setup accepts.
/// Returns the candidate and the folders it covers.
#[allow(clippy::type_complexity)]
fn installed(directory: &Path) -> Option<((PathBuf, Source, Option<&'static str>), Vec<PathBuf>)> {
    let child = directory.content_join(TITLE_FOLDER);
    if !has_installed_layout(directory) && !has_installed_layout(&child) {
        return None;
    }
    // Exactly what choosing this folder does: discovery, then the checks
    // setup runs before it reports (`finish`).
    let paths: GamePaths = super::discover(directory, None).ok()?;
    paths.validate().ok()?;
    let version = discovery::digest(&paths.executable)
        .ok()
        .map(|hash| discovery::executable_version(&hash));
    let covered = [directory.to_owned(), child, paths.assets.clone()]
        .into_iter()
        .filter_map(|path| fs::canonicalize(path).ok())
        .collect();
    Some(((paths.assets, Source::Installed, version), covered))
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

/// The real machine, with the default limits.
pub(crate) fn find(window: Option<super::disc::progress::ProgressWindow>) -> Vec<Candidate> {
    find_with(window, Environment::current, Limits::default())
}

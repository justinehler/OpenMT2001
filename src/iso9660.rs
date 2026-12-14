//! Read-only ISO 9660 / Joliet access without mounting or buffering the image.
//!
//! `IsoImage::open` prefers the highest-level Joliet descriptor. Directory
//! records follow ECMA-119, sections 8–9; Rock Ridge and interleaved files are
//! not supported. The source must remain unchanged while any handle is alive.
//! Setup can use `FileProvider` for cabinet input, then `plan_subtree` to learn
//! the required output size before presenting progress or copying anything.
//!
//! Besides plain 2048-byte-sector `.iso` files, raw CD-ROM dumps are read in
//! place: 2352-byte sectors (Redump `.bin`, CloneCD `.img`) and 2448-byte
//! sectors that carry 96 bytes of subchannel data (Alcohol `.mdf`), MODE1 or
//! MODE2 Form 1. The layout is detected from the CD-ROM sync pattern; callers
//! always see logical 2048-byte sectors. `resolve_cue_sheet_data_path` and
//! `resolve_companion_image_path` find the data file a `.cue`, `.ccd` or `.mds`
//! descriptor refers to.
//!
//! Real pressings carry oddities that Linux and Windows tolerate, so directory
//! reading is lenient about *entries* and strict about *extraction*. A record
//! with a fake extent, an unusable or unsafe name or an unsupported feature is
//! left out of listings and copy plans and reported through `SkippedEntry`;
//! its siblings stay readable. Looking such an entry up by name fails with
//! `InvalidData`, and nothing unsafe is ever extracted. Resource limits (entry
//! counts, depth, directory size, extents, truncated sources) still fail.
//!
//! An image slightly shorter than the volume it declares still opens, since
//! rips are often trimmed, and extents are checked against the real length. One
//! that is missing much more was cut off and is refused.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const SECTOR: u64 = 2048;
const MAX_DESCRIPTORS: u64 = 128;
const MAX_DIRECTORY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;
const MAX_DEPTH: usize = 64;
const MAX_EXTENTS: usize = 1024;
const MAX_PLAN_PATH_BYTES: usize = 16 * 1024 * 1024;
/// Skipped records kept for diagnostics per listing or plan; the rest are counted.
const MAX_SKIPPED: usize = 1024;
/// Largest `.cue` sheet read. Real sheets are a few hundred bytes.
const MAX_CUE_BYTES: u64 = 1024 * 1024;
/// The 12-byte synchronization pattern that starts every raw CD-ROM sector.
const CD_SYNC: [u8; 12] = [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0];
/// Raw CD-ROM sector sizes: 2352 bytes, optionally followed by 96 subchannel bytes.
const RAW_STRIDES: [u64; 2] = [2352, 2448];

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Trait object usable by cabinet readers that require both `Read` and `Seek`.
pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// A cabinet reader can ask this provider for `data1.hdr`, `data1.cab`, etc.
/// Paths are relative to the provider root and use `/` between directories.
pub trait FileProvider {
    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>>;
}

#[derive(Clone, Debug)]
struct Extent {
    offset: u64,
    len: u64,
}

/// One directory entry. Names have the ISO version suffix removed.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub len: u64,
    extents: Vec<Extent>,
}

/// A directory record that was left out because it cannot be used safely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedEntry {
    /// The record's name, escaped for display. Diagnostics only: never a path.
    /// Inside a copy plan this is the `/`-separated path below the plan root.
    pub name: String,
    pub reason: &'static str,
    /// Case-folded decoded name, empty when the name could not be decoded.
    key: String,
}

/// A directory's usable entries plus the records that were left out.
#[derive(Clone, Debug, Default)]
pub struct DirectoryListing {
    pub entries: Vec<Entry>,
    /// At most 1024 skipped records are kept; see `skipped_total`.
    pub skipped: Vec<SkippedEntry>,
    /// Every skipped record, including any beyond those kept in `skipped`.
    pub skipped_total: usize,
}

impl DirectoryListing {
    fn skip(&mut self, unusable: Unusable) {
        self.skipped_total += 1;
        if self.skipped.len() < MAX_SKIPPED {
            self.skipped.push(SkippedEntry {
                name: unusable.display,
                reason: unusable.reason,
                key: unusable.key,
            });
        }
    }

    fn finish(&mut self, entry: Result<Entry, Unusable>) {
        match entry {
            Ok(entry) => self.entries.push(entry),
            Err(unusable) => self.skip(unusable),
        }
    }
}

/// Why one record cannot be used, with enough of its name to report it.
struct Unusable {
    display: String,
    key: String,
    reason: &'static str,
}

impl Unusable {
    fn unnamed(reason: &'static str) -> Self {
        Self {
            display: String::from("(unnamed record)"),
            key: String::new(),
            reason,
        }
    }

    fn named(name: &str, reason: &'static str) -> Self {
        Self {
            display: name.escape_debug().to_string(),
            key: folded(name),
            reason,
        }
    }

    fn into_error(self) -> io::Error {
        invalid(self.reason)
    }
}

/// Where the 2048 user bytes of each logical sector sit in the image file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    /// Bytes from the start of one physical sector to the next.
    stride: u64,
    /// Offset of the 2048 user bytes inside a physical sector.
    data: u64,
}

impl Layout {
    const COOKED: Self = Self {
        stride: SECTOR,
        data: 0,
    };

    fn is_cooked(self) -> bool {
        self.stride == SECTOR
    }
}

/// Presents any supported image layout as plain 2048-byte logical sectors.
/// Raw sectors contribute only their user data; sync, header, subheader, error
/// correction and subchannel bytes are never returned. Seeks are logical.
struct SectorReader<R> {
    inner: R,
    layout: Layout,
    /// Length of the logical view in bytes.
    len: u64,
    position: u64,
}

impl<R> SectorReader<R> {
    fn new(inner: R, layout: Layout, physical_len: u64) -> Self {
        let len = if layout.is_cooked() {
            physical_len
        } else {
            // A final sector that lost only its error-correction bytes still
            // holds all of its user data.
            let whole = physical_len / layout.stride;
            let partial = physical_len % layout.stride >= layout.data + SECTOR;
            (whole + u64::from(partial)) * SECTOR
        };
        Self {
            inner,
            layout,
            len,
            position: 0,
        }
    }
}

impl<R: Read + Seek> Read for SectorReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.position >= self.len {
            return Ok(0);
        }
        let mut count = (buffer.len() as u64).min(self.len - self.position);
        let physical = if self.layout.is_cooked() {
            self.position
        } else {
            let within = self.position % SECTOR;
            count = count.min(SECTOR - within);
            self.position / SECTOR * self.layout.stride + self.layout.data + within
        };
        self.inner.seek(SeekFrom::Start(physical))?;
        let read = self.inner.read(&mut buffer[..count as usize])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl<R> Seek for SectorReader<R> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(position) => i128::from(position),
            SeekFrom::Current(delta) => i128::from(self.position) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.len) + i128::from(delta),
        };
        self.position = u64::try_from(position)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "ISO seek out of range"))?;
        Ok(self.position)
    }
}

/// Reads `out.len()` bytes at `at`, or reports `false` when the image is shorter.
fn probe<R: Read + Seek>(source: &mut R, at: u64, len: u64, out: &mut [u8]) -> io::Result<bool> {
    if at.checked_add(out.len() as u64).is_none_or(|end| end > len) {
        return Ok(false);
    }
    source.seek(SeekFrom::Start(at))?;
    source.read_exact(out)?;
    Ok(true)
}

/// Works out how logical sectors are stored. A plain image carries the first
/// volume descriptor at sector 16 of 2048-byte sectors. A raw image carries the
/// CD-ROM sync pattern at the start of sector 16 for its sector size.
fn detect_layout<R: Read + Seek>(source: &mut R, len: u64) -> io::Result<Layout> {
    let mut id = [0; 5];
    if probe(source, 16 * SECTOR + 1, len, &mut id)? && &id == b"CD001" {
        return Ok(Layout::COOKED);
    }
    for stride in RAW_STRIDES {
        let mut header = [0; 24];
        if probe(source, 16 * stride, len, &mut header)? && header[..12] == CD_SYNC {
            return raw_layout(stride, &header);
        }
    }
    let mut head = [0; 12];
    if probe(source, 0, len, &mut head)? && head == CD_SYNC {
        return Err(invalid(
            "raw CD-ROM image has no ISO 9660 data at sector 16; only 2352- and 2448-byte \
             MODE1 or MODE2 Form 1 sectors are supported",
        ));
    }
    Ok(Layout::COOKED)
}

/// `header` is the start of a raw sector: sync, MSF address, mode, and for MODE2
/// the 8-byte subheader. MODE1 puts user data after 16 bytes, MODE2 Form 1
/// after 24. The mode of the volume descriptor sector applies to the image.
fn raw_layout(stride: u64, header: &[u8; 24]) -> io::Result<Layout> {
    let data = match header[15] {
        1 => 16,
        2 if header[18] & 0x20 == 0 => 24,
        2 => return Err(invalid("MODE2 Form 2 sectors hold no ISO 9660 descriptors")),
        _ => return Err(invalid("unsupported CD-ROM sector mode")),
    };
    Ok(Layout { stride, data })
}

/// A read-only image. Independent file handles share a synchronized source,
/// but maintain separate logical cursors (including on platforms where cloned
/// OS file handles share an offset).
pub struct IsoImage<R> {
    source: Arc<Mutex<SectorReader<R>>>,
    /// Length of the readable logical image. Extents are checked against it,
    /// not against the (possibly wrong or trimmed) size the volume declares.
    image_len: u64,
    root: Entry,
    joliet: bool,
}

impl IsoImage<File> {
    /// Opens the image with read-only permissions. No mount is performed.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::new(File::open(path)?)
    }
}

impl<R: Read + Seek> IsoImage<R> {
    pub fn new(mut source: R) -> io::Result<Self> {
        let physical_len = source.seek(SeekFrom::End(0))?;
        let layout = detect_layout(&mut source, physical_len)?;
        let mut source = SectorReader::new(source, layout, physical_len);
        let image_len = source.len;
        let mut primary = None;
        let mut joliet = None;
        for index in 16..16 + MAX_DESCRIPTORS {
            let mut sector = [0; SECTOR as usize];
            source.seek(SeekFrom::Start(index * SECTOR))?;
            match source.read_exact(&mut sector) {
                Ok(()) => {}
                // A set that runs off the end of a trimmed image is complete
                // enough once its primary descriptor has been read.
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof && primary.is_some() => {
                    break;
                }
                Err(error) => return Err(error),
            }
            if &sector[1..6] != b"CD001" {
                if primary.is_some() {
                    break;
                }
                return Err(invalid("invalid ISO volume descriptor"));
            }
            // Descriptors of an unknown version are not ours to interpret.
            if sector[6] != 1 {
                continue;
            }
            match sector[0] {
                1 => primary = Some(sector),
                2 if sector[88..90] == *b"%/" => {
                    let rank = match sector[90] {
                        b'@' => 1,
                        b'C' => 2,
                        b'E' => 3,
                        _ => continue,
                    };
                    if joliet.as_ref().is_none_or(|(old, _)| rank > *old) {
                        joliet = Some((rank, sector));
                    }
                }
                255 => break,
                _ => {}
            }
        }
        let primary = primary.ok_or_else(|| invalid("ISO has no primary volume"))?;
        if image_len < 18 * SECTOR {
            return Err(invalid("ISO volume exceeds image bounds"));
        }
        // Joliet is preferred; a Joliet tree that cannot be opened falls back
        // to the primary tree instead of rejecting the disc.
        let mut candidates = Vec::with_capacity(2);
        if let Some((_, sector)) = joliet {
            candidates.push((true, sector));
        }
        candidates.push((false, primary));
        let mut failure = None;
        for (is_joliet, descriptor) in candidates {
            // Trimmed rips are slightly short of the volume they declare; an
            // image missing much more than that was cut off, and says so.
            let declared_len = u64::from(le_u32(&descriptor[80..84])) * SECTOR;
            let root = if declared_len > image_len.saturating_add(trim_allowance(declared_len)) {
                Err(invalid("ISO volume exceeds image bounds"))
            } else {
                root_entry(&descriptor, is_joliet, image_len)
            };
            match root {
                Ok(root) => {
                    return Ok(Self {
                        source: Arc::new(Mutex::new(source)),
                        image_len,
                        root,
                        joliet: is_joliet,
                    });
                }
                Err(error) => {
                    failure.get_or_insert(error);
                }
            }
        }
        Err(failure.unwrap_or_else(|| invalid("invalid ISO root directory")))
    }

    pub fn uses_joliet(&self) -> bool {
        self.joliet
    }

    /// Resolves a relative path without case sensitivity. Empty means root.
    /// Absolute paths, `.`/`..`, backslashes and empty components are rejected.
    /// An entry that exists but was skipped as unusable fails with `InvalidData`.
    pub fn lookup(&self, path: &str) -> io::Result<Entry> {
        let mut current = self.root.clone();
        let mut visited = HashSet::from([current.extents[0].offset]);
        let mut budget = MAX_ENTRIES;
        for (depth, name) in components(path)?.iter().enumerate() {
            if depth >= MAX_DEPTH {
                return Err(invalid("ISO path depth limit exceeded"));
            }
            let key = folded(name);
            let listing = self.scan(&current, &mut budget)?;
            current = match listing
                .entries
                .into_iter()
                .find(|entry| folded(&entry.name) == key)
            {
                Some(entry) => entry,
                None => {
                    return Err(
                        match listing.skipped.iter().find(|skipped| skipped.key == key) {
                            Some(skipped) => invalid(skipped.reason),
                            None => io::Error::new(io::ErrorKind::NotFound, "ISO path not found"),
                        },
                    );
                }
            };
            if current.is_dir && !visited.insert(current.extents[0].offset) {
                return Err(invalid("ISO directory loop detected"));
            }
        }
        Ok(current)
    }

    /// The usable entries of a directory. Unusable records are left out; use
    /// `list_dir_with_skipped` to see them.
    pub fn list_dir(&self, path: &str) -> io::Result<Vec<Entry>> {
        Ok(self.list_dir_with_skipped(path)?.entries)
    }

    pub fn list_dir_with_skipped(&self, path: &str) -> io::Result<DirectoryListing> {
        let mut budget = MAX_ENTRIES;
        self.scan(&self.lookup(path)?, &mut budget)
    }

    pub fn open_file(&self, path: &str) -> io::Result<IsoFile<R>> {
        let entry = self.lookup(path)?;
        if entry.is_dir {
            return Err(invalid("cannot open an ISO directory as a file"));
        }
        Ok(self.file(&entry))
    }

    fn file(&self, entry: &Entry) -> IsoFile<R> {
        IsoFile {
            source: Arc::clone(&self.source),
            extents: entry.extents.clone(),
            len: entry.len,
            position: 0,
        }
    }

    /// Reads one directory. Records that cannot be used are collected rather
    /// than failing the directory; structural limits and read errors still do.
    fn scan(&self, directory: &Entry, budget: &mut usize) -> io::Result<DirectoryListing> {
        if !directory.is_dir || directory.len > MAX_DIRECTORY_BYTES {
            return Err(invalid(
                "not a directory or ISO directory size limit exceeded",
            ));
        }
        let mut reader = self.file(directory);
        let mut listing = DirectoryListing::default();
        let mut chain: Option<Chain> = None;
        let mut sector = [0; SECTOR as usize];
        let mut remaining = directory.len;
        while remaining > 0 {
            let count = remaining.min(SECTOR) as usize;
            reader.read_exact(&mut sector[..count])?;
            remaining -= count as u64;
            let mut at = 0;
            while at < count {
                let len = usize::from(sector[at]);
                // A zero length pads out the rest of the sector; what follows
                // it is not examined, as in other implementations.
                if len == 0 {
                    break;
                }
                // Records never cross sectors, so a bad length only costs the
                // rest of this sector.
                if len < 34 || len > count - at {
                    listing.skip(Unusable::unnamed("corrupt ISO directory record"));
                    break;
                }
                *budget = budget
                    .checked_sub(1)
                    .ok_or_else(|| invalid("ISO entry limit exceeded"))?;
                let bytes = &sector[at..at + len];
                at += len;
                // The format's two binary self/parent identifiers are not names.
                if bytes[32] == 1 && bytes[33] <= 1 {
                    continue;
                }
                take_record(bytes, self.joliet, self.image_len, &mut chain, &mut listing);
            }
        }
        if let Some(open) = chain {
            listing.skip(open.unterminated());
        }
        // Names that differ only by case cannot be told apart on the
        // destination, so none of them is trusted.
        let mut counts = HashMap::<String, usize>::new();
        for entry in &listing.entries {
            *counts.entry(folded(&entry.name)).or_default() += 1;
        }
        if counts.values().any(|count| *count > 1) {
            for entry in std::mem::take(&mut listing.entries) {
                if counts[&folded(&entry.name)] > 1 {
                    listing.skip(Unusable::named(
                        &entry.name,
                        "ambiguous case-insensitive ISO name",
                    ));
                } else {
                    listing.entries.push(entry);
                }
            }
        }
        Ok(listing)
    }

    /// Validates the entire subtree and calculates its total file size before
    /// writing. Directory loops/aliases, excessive depth and entry counts fail.
    /// Unusable records are left out of the plan and listed by `skipped`.
    pub fn plan_subtree(&self, path: &str) -> io::Result<CopyPlan<R>> {
        let root = self.lookup(path)?;
        if !root.is_dir {
            return Err(invalid("ISO copy source must be a directory"));
        }
        let mut plan = CopyPlan {
            source: Arc::clone(&self.source),
            items: Vec::new(),
            total_size: 0,
            file_count: 0,
            skipped: Vec::new(),
            skipped_total: 0,
        };
        let mut visited = HashSet::new();
        let mut budget = MAX_ENTRIES;
        let mut path_budget = MAX_PLAN_PATH_BYTES;
        let mut stack = vec![(root, PathBuf::new(), 0)];
        while let Some((directory, relative, depth)) = stack.pop() {
            if depth > MAX_DEPTH || !visited.insert(directory.extents[0].offset) {
                return Err(invalid("ISO directory loop/alias or depth limit exceeded"));
            }
            let listing = self.scan(&directory, &mut budget)?;
            plan.skipped_total += listing.skipped_total;
            for mut skipped in listing.skipped {
                if plan.skipped.len() < MAX_SKIPPED {
                    skipped.name = display_path(&relative, &skipped.name);
                    plan.skipped.push(skipped);
                }
            }
            for entry in listing.entries {
                let relative = relative.join(&entry.name);
                path_budget = path_budget
                    .checked_sub(relative.as_os_str().len())
                    .ok_or_else(|| invalid("ISO copy path storage limit exceeded"))?;
                if entry.is_dir {
                    stack.push((entry.clone(), relative.clone(), depth + 1));
                } else {
                    plan.total_size = plan
                        .total_size
                        .checked_add(entry.len)
                        .ok_or_else(|| invalid("ISO subtree size overflow"))?;
                    plan.file_count += 1;
                }
                plan.items.push((relative, entry));
            }
        }
        // Parents precede children regardless of traversal order.
        plan.items
            .sort_by_key(|(path, _)| path.components().count());
        Ok(plan)
    }
}

impl<R: Read + Seek> FileProvider for IsoImage<R> {
    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        Ok(Box::new(self.open_file(path)?))
    }
}

/// How far an image may fall short of the volume it declares and still count as
/// a trimmed rip: 1%, and at least 16 sectors (rips commonly lose the pregap or
/// a few unreadable trailing sectors). Extents are always checked against the
/// real length, so entries inside the missing part are skipped, never read.
fn trim_allowance(declared_len: u64) -> u64 {
    (declared_len / 100).max(16 * SECTOR)
}

/// The root directory named by a volume descriptor.
fn root_entry(descriptor: &[u8], joliet: bool, image_len: u64) -> io::Result<Entry> {
    // Volume set and sequence numbers do not matter for a single image, and
    // the byte-order copies are not cross-checked (see `le_u32`).
    if le_u16(&descriptor[128..130]) != SECTOR as u16 {
        return Err(invalid("only 2048-byte ISO logical blocks are supported"));
    }
    let root_len = usize::from(descriptor[156]);
    if root_len < 34 || 156 + root_len > descriptor.len() {
        return Err(invalid("invalid ISO root record"));
    }
    let root_record = &descriptor[156..156 + root_len];
    let (mut root, more) = record(root_record, joliet, image_len).map_err(Unusable::into_error)?;
    if !root.is_dir || more || root_record[32] != 1 || root_record[33] != 0 {
        return Err(invalid("invalid ISO root directory"));
    }
    root.name.clear();
    Ok(root)
}

/// Fields are stored twice, little- then big-endian. The little-endian copy is
/// authoritative, as in Linux: pressings whose copies disagree still open, and
/// every value is bounds-checked before use.
fn le_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn le_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

/// A multi-extent file being assembled from consecutive directory records.
struct Chain {
    /// The raw identifier all sections share.
    identifier: Vec<u8>,
    /// The file so far, or why it can no longer be used.
    entry: Result<Entry, Unusable>,
}

impl Chain {
    fn unterminated(self) -> Unusable {
        match self.entry {
            Ok(entry) => Unusable::named(&entry.name, "unterminated ISO multi-extent file"),
            Err(unusable) => unusable,
        }
    }
}

fn extend_chain(
    head: Result<Entry, Unusable>,
    section: Result<Entry, Unusable>,
) -> Result<Entry, Unusable> {
    let mut head = head?;
    let section = section?;
    if section.is_dir || head.extents.len() >= MAX_EXTENTS {
        return Err(Unusable::named(
            &head.name,
            "invalid ISO multi-extent sequence",
        ));
    }
    let Some(len) = head.len.checked_add(section.len) else {
        return Err(Unusable::named(&head.name, "ISO file size overflow"));
    };
    head.len = len;
    head.extents.extend(section.extents);
    Ok(head)
}

/// Folds one ordinary directory record into the listing, keeping the state of
/// a multi-extent file that continues over several records.
fn take_record(
    bytes: &[u8],
    joliet: bool,
    image_len: u64,
    chain: &mut Option<Chain>,
    listing: &mut DirectoryListing,
) {
    let raw = bytes.get(33..33 + usize::from(bytes[32])).unwrap_or(&[]);
    // A differently named record ends a chain that never reached its last section.
    if let Some(open) = chain.take_if(|open| open.identifier != raw) {
        listing.skip(open.unterminated());
    }
    let more = bytes[25] & 128 != 0;
    let parsed = record(bytes, joliet, image_len).map(|(entry, _)| entry);
    match chain.take() {
        Some(open) => {
            let entry = extend_chain(open.entry, parsed);
            if more {
                *chain = Some(Chain {
                    identifier: open.identifier,
                    entry,
                });
            } else {
                listing.finish(entry);
            }
        }
        None if more => {
            *chain = Some(Chain {
                identifier: raw.to_vec(),
                entry: parsed,
            });
        }
        None => listing.finish(parsed),
    }
}

/// Decodes one directory record. A record that cannot be used is described by
/// `Unusable` and never aborts the directory it belongs to.
fn record(bytes: &[u8], joliet: bool, image_len: u64) -> Result<(Entry, bool), Unusable> {
    if bytes.len() < 34 || usize::from(bytes[0]) != bytes.len() {
        return Err(Unusable::unnamed("short ISO directory record"));
    }
    let name_len = usize::from(bytes[32]);
    let Some(raw) = bytes.get(33..33 + name_len) else {
        return Err(Unusable::unnamed("short ISO name"));
    };
    if raw.is_empty() {
        return Err(Unusable::unnamed("empty ISO name"));
    }
    let name = if raw.len() == 1 && raw[0] <= 1 {
        String::new()
    } else {
        match decode_name(raw, joliet) {
            Ok(name) => name,
            Err(reason) => {
                return Err(Unusable {
                    display: display_name(raw, joliet),
                    key: String::new(),
                    reason,
                });
            }
        }
    };
    let unusable = |reason| Unusable {
        display: display_name(raw, joliet),
        key: folded(&name),
        reason,
    };
    if !name.is_empty() {
        check_name(&name).map_err(unusable)?;
    }
    let is_dir = bytes[25] & 2 != 0;
    let more = bytes[25] & 128 != 0;
    if bytes[26] != 0 || bytes[27] != 0 {
        return Err(unusable("interleaved ISO files are unsupported"));
    }
    if le_u16(&bytes[28..30]) != 1 {
        return Err(unusable("ISO entry references another volume"));
    }
    // Associated files are hidden from listings, as Linux does by default.
    if bytes[25] & 4 != 0 {
        return Err(unusable("associated ISO files are unsupported"));
    }
    let offset = (u64::from(le_u32(&bytes[2..6])) + u64::from(bytes[1])) * SECTOR;
    let len = u64::from(le_u32(&bytes[10..14]));
    if offset > image_len || len > image_len - offset {
        return Err(unusable("ISO extent exceeds image bounds"));
    }
    if is_dir && (more || len == 0 || len > MAX_DIRECTORY_BYTES) {
        return Err(unusable("invalid ISO directory extent"));
    }
    if more && (len == 0 || len % SECTOR != 0) {
        return Err(unusable("unaligned ISO multi-extent section"));
    }
    Ok((
        Entry {
            name,
            is_dir,
            len,
            extents: vec![Extent { offset, len }],
        },
        more,
    ))
}

/// Decodes an identifier and drops its `;N` version suffix (`;1`, `;2`, …).
fn decode_name(raw: &[u8], joliet: bool) -> Result<String, &'static str> {
    let decoded = if joliet {
        if !raw.len().is_multiple_of(2) {
            return Err("odd-length Joliet name");
        }
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        String::from_utf16(&units).map_err(|_| "invalid Joliet name")?
    } else {
        std::str::from_utf8(raw)
            .map_err(|_| "non-UTF-8 primary ISO name")?
            .to_owned()
    };
    let mut decoded = strip_version(&decoded).to_owned();
    if !joliet && decoded.ends_with('.') {
        decoded.pop();
    }
    Ok(decoded)
}

/// Removes a trailing `;` and 1–5 decimal digits (ISO versions run 1–32767).
fn strip_version(name: &str) -> &str {
    match name.rsplit_once(';') {
        Some((stem, version))
            if (1..=5).contains(&version.len()) && version.bytes().all(|b| b.is_ascii_digit()) =>
        {
            stem
        }
        _ => name,
    }
}

/// An identifier rendered for reports even when it cannot be decoded.
fn display_name(raw: &[u8], joliet: bool) -> String {
    let text = if joliet {
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    text.escape_debug().to_string()
}

fn display_path(parent: &Path, name: &str) -> String {
    let mut path = String::new();
    for part in parent.components() {
        path.push_str(&part.as_os_str().to_string_lossy());
        path.push('/');
    }
    path.push_str(name);
    path
}

fn folded(name: &str) -> String {
    name.to_lowercase()
}

fn check_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty()
        || name == "."
        || name.contains("..")
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return Err("unsafe ISO path component");
    }
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && matches!(base.as_bytes()[3], b'1'..=b'9'))
    {
        return Err("reserved output filename in ISO");
    }
    Ok(())
}

fn safe_name(name: &str) -> io::Result<()> {
    check_name(name).map_err(invalid)
}

fn components(path: &str) -> io::Result<Vec<&str>> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() > MAX_DEPTH {
        return Err(invalid("ISO path depth limit exceeded"));
    }
    for part in &parts {
        safe_name(part)?;
    }
    Ok(parts)
}

/// Finds the data file a `.cue` sheet names with `FILE "name" BINARY`, for use
/// with `IsoImage::open`. The first binary file that holds a data track wins;
/// files that carry only audio tracks are passed over. The name must stay
/// inside the cue sheet's directory: absolute paths, drive prefixes and `..`
/// components are refused, subdirectories are allowed, and a name that differs
/// only by case from the real file is accepted, as sheets often travel between
/// Windows and Linux. Returns `None` when there is no usable data file.
pub fn resolve_cue_sheet_data_path(cue_path: &Path) -> Option<PathBuf> {
    let directory = containing_directory(cue_path)?;
    let mut bytes = Vec::new();
    File::open(cue_path)
        .ok()?
        .take(MAX_CUE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_CUE_BYTES {
        return None;
    }
    // Sheets are text in assorted encodings; a name that does not survive
    // decoding simply fails to resolve.
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    struct CueFile {
        name: String,
        binary: bool,
        /// For each `TRACK`, whether it is audio.
        tracks: Vec<bool>,
    }
    let mut files = Vec::<CueFile>::new();
    for line in text.lines() {
        let (keyword, rest) = split_word(line.trim());
        if keyword.eq_ignore_ascii_case("FILE") {
            let (name, kind) = file_arguments(rest);
            files.push(CueFile {
                name,
                binary: kind.eq_ignore_ascii_case("BINARY"),
                tracks: Vec::new(),
            });
        } else if keyword.eq_ignore_ascii_case("TRACK") {
            let mode = split_word(split_word(rest).1).0;
            if let Some(file) = files.last_mut() {
                file.tracks.push(mode.eq_ignore_ascii_case("AUDIO"));
            }
        }
    }
    let data_file = files
        .into_iter()
        .find(|file| file.binary && (file.tracks.is_empty() || file.tracks.contains(&false)))?;
    confined_file(&directory, &data_file.name)
}

/// The image beside a `.ccd` (CloneCD, `.img`) or `.mds` (Alcohol, `.mdf`)
/// descriptor, found by file stem and confined to the descriptor's directory.
pub fn resolve_companion_image_path(descriptor: &Path) -> Option<PathBuf> {
    let extension = descriptor.extension()?.to_str()?.to_ascii_lowercase();
    let image = match extension.as_str() {
        "ccd" => "img",
        "mds" => "mdf",
        _ => return None,
    };
    let stem = descriptor.file_stem()?.to_str()?;
    confined_file(
        &containing_directory(descriptor)?,
        &format!("{stem}.{image}"),
    )
}

fn containing_directory(file: &Path) -> Option<PathBuf> {
    file.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
        .ok()
}

/// Splits off the first whitespace-delimited word.
fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.find(char::is_whitespace) {
        Some(end) => (&text[..end], text[end..].trim_start()),
        None => (text, ""),
    }
}

/// The arguments of `FILE`: a quoted or bare name, then the file type.
fn file_arguments(rest: &str) -> (String, &str) {
    if let Some(quoted) = rest.strip_prefix('"') {
        if let Some((name, after)) = quoted.split_once('"') {
            return (name.to_owned(), split_word(after).0);
        }
        return (String::new(), "");
    }
    let (name, after) = split_word(rest);
    (name.to_owned(), split_word(after).0)
}

/// Resolves `name`, relative to `directory` (canonical), to an existing regular
/// file that is still inside `directory` once symbolic links are followed.
fn confined_file(directory: &Path, name: &str) -> Option<PathBuf> {
    if name.contains('\0') || name.starts_with(['/', '\\']) || name.as_bytes().get(1) == Some(&b':')
    {
        return None;
    }
    let mut resolved = directory.to_path_buf();
    for part in name
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
    {
        if part == ".." || part.contains(':') {
            return None;
        }
        resolved = child_ignoring_case(&resolved, part)?;
    }
    let resolved = resolved.canonicalize().ok()?;
    (resolved != directory && resolved.starts_with(directory) && resolved.is_file())
        .then_some(resolved)
}

/// `parent/name`, or the one entry of `parent` that matches without regard to case.
fn child_ignoring_case(parent: &Path, name: &str) -> Option<PathBuf> {
    let exact = parent.join(name);
    if fs::symlink_metadata(&exact).is_ok() {
        return Some(exact);
    }
    let mut found = None;
    for entry in fs::read_dir(parent).ok()? {
        let entry = entry.ok()?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        {
            if found.is_some() {
                return None;
            }
            found = Some(entry.path());
        }
    }
    found
}

/// A bounded streaming file view. Seeks are relative to the file, never to the
/// image. Seeking past EOF is allowed; reads there return zero.
pub struct IsoFile<R> {
    source: Arc<Mutex<SectorReader<R>>>,
    extents: Vec<Extent>,
    len: u64,
    position: u64,
}

impl<R: Read + Seek> Read for IsoFile<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.position >= self.len {
            return Ok(0);
        }
        let mut relative = self.position;
        for extent in &self.extents {
            if relative >= extent.len {
                relative -= extent.len;
                continue;
            }
            let count = (buffer.len() as u64).min(extent.len - relative) as usize;
            let mut source = self
                .source
                .lock()
                .map_err(|_| io::Error::other("ISO reader lock poisoned"))?;
            source.seek(SeekFrom::Start(extent.offset + relative))?;
            let read = source.read(&mut buffer[..count])?;
            if read == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "ISO source was truncated",
                ));
            }
            self.position += read as u64;
            return Ok(read);
        }
        Err(invalid("ISO file extent lengths disagree"))
    }
}

impl<R> Seek for IsoFile<R> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(position) => i128::from(position),
            SeekFrom::Current(delta) => i128::from(self.position) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.len) + i128::from(delta),
        };
        self.position = u64::try_from(position)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "ISO seek out of range"))?;
        Ok(self.position)
    }
}

/// Progress includes an initial zero and a final total, including empty trees.
#[derive(Clone, Copy, Debug)]
pub struct CopyProgress {
    pub bytes_copied: u64,
    pub total_bytes: u64,
}

/// Prevalidated copy operation, with output size available before any writes.
pub struct CopyPlan<R> {
    source: Arc<Mutex<SectorReader<R>>>,
    items: Vec<(PathBuf, Entry)>,
    total_size: u64,
    file_count: usize,
    skipped: Vec<SkippedEntry>,
    skipped_total: usize,
}

impl<R: Read + Seek> CopyPlan<R> {
    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn file_count(&self) -> usize {
        self.file_count
    }

    /// Records left out of the plan because they could not be used safely, with
    /// `/`-separated paths below the plan root (at most 1024 are kept).
    pub fn skipped(&self) -> &[SkippedEntry] {
        &self.skipped
    }

    /// How many records were left out, including any beyond those in `skipped`.
    pub fn skipped_total(&self) -> usize {
        self.skipped_total
    }

    /// Copies into a **new** destination directory; existing destinations are
    /// never overwritten. The caller owns the destination parent and must not
    /// mutate it concurrently. All writes are in a private sibling staging
    /// directory; each file is written to a temp file and renamed, and the
    /// complete tree is renamed into place only after success. Callback errors
    /// cancel copying and remove staging. Source paths cannot escape the tree.
    pub fn copy_to(
        &self,
        destination: impl AsRef<Path>,
        mut progress: impl FnMut(CopyProgress) -> io::Result<()>,
    ) -> io::Result<()> {
        let destination = destination.as_ref();
        let name = destination
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("invalid copy destination"))?;
        safe_name(name)?;
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent = parent.canonicalize()?;
        let destination = parent.join(name);
        if destination.try_exists()? || fs::symlink_metadata(&destination).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "copy destination already exists",
            ));
        }
        let staging = Staging::create(&parent)?;
        let tree = staging.0.join("tree");
        fs::create_dir(&tree)?;
        let mut copied = 0;
        progress(CopyProgress {
            bytes_copied: 0,
            total_bytes: self.total_size,
        })?;
        let mut buffer = [0; 64 * 1024];
        for (relative, entry) in &self.items {
            let target = tree.join(relative);
            if entry.is_dir {
                fs::create_dir(&target)?;
                continue;
            }
            // A separate namespace at staging root avoids clashes with ISO names.
            let temporary = staging.0.join(".openmt-file-tmp");
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            let mut input = IsoFile {
                source: Arc::clone(&self.source),
                extents: entry.extents.clone(),
                len: entry.len,
                position: 0,
            };
            loop {
                let count = input.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                output.write_all(&buffer[..count])?;
                copied += count as u64;
                progress(CopyProgress {
                    bytes_copied: copied,
                    total_bytes: self.total_size,
                })?;
            }
            output.sync_all()?;
            drop(output);
            // Some destination filesystems also fold Unicode normalization or
            // additional case pairs. Reject aliases rather than replacing a
            // file that was already copied into our private staging tree.
            if target.try_exists()? || fs::symlink_metadata(&target).is_ok() {
                return Err(invalid("ISO names alias on the destination filesystem"));
            }
            fs::rename(temporary, target)?;
        }
        if destination.try_exists()? || fs::symlink_metadata(&destination).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "copy destination appeared during copy",
            ));
        }
        fs::rename(&tree, &destination)?;
        Ok(())
    }
}

struct Staging(PathBuf);
impl Staging {
    fn create(parent: &Path) -> io::Result<Self> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        for _ in 0..128 {
            let path = parent.join(format!(
                ".openmt-iso-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot allocate ISO staging directory",
        ))
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
#[path = "iso9660/tests.rs"]
mod tests;

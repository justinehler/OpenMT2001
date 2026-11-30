//! Read-only ISO 9660 / Joliet access without mounting or buffering the image.
//!
//! `IsoImage::open` prefers the highest-level Joliet descriptor. Directory
//! records follow ECMA-119, sections 8–9; Rock Ridge and interleaved files are
//! not supported. The source must remain unchanged while any handle is alive.
//! Setup can use `FileProvider` for cabinet input, then `plan_subtree` to learn
//! the required output size before presenting progress or copying anything.

use std::collections::HashSet;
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

/// A read-only image. Independent file handles share a synchronized source,
/// but maintain separate logical cursors (including on platforms where cloned
/// OS file handles share an offset).
pub struct IsoImage<R> {
    source: Arc<Mutex<R>>,
    volume_len: u64,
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
        let source_len = source.seek(SeekFrom::End(0))?;
        source.seek(SeekFrom::Start(0))?;
        let mut sync = [0; 12];
        if source_len >= 12 {
            source.read_exact(&mut sync)?;
            if sync == [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0] {
                return Err(invalid(
                    "raw 2352-byte-sector images are unsupported; supply a 2048-byte-sector ISO",
                ));
            }
        }
        let mut primary = None;
        let mut joliet = None;
        let mut ended = false;
        for index in 16..16 + MAX_DESCRIPTORS {
            let mut sector = [0; SECTOR as usize];
            source.seek(SeekFrom::Start(index * SECTOR))?;
            source.read_exact(&mut sector)?;
            if &sector[1..6] != b"CD001" || sector[6] != 1 {
                return Err(invalid("invalid ISO volume descriptor"));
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
                255 => {
                    ended = true;
                    break;
                }
                _ => {}
            }
        }
        if !ended {
            return Err(invalid("ISO volume descriptor limit exceeded"));
        }
        let primary = primary.ok_or_else(|| invalid("ISO has no primary volume"))?;
        let is_joliet = joliet.is_some();
        let descriptor = joliet.map_or(primary, |(_, sector)| sector);
        let blocks = both_u32(&descriptor[80..88])?;
        if both_u16(&descriptor[128..132])? != SECTOR as u16 {
            return Err(invalid("only 2048-byte ISO logical blocks are supported"));
        }
        if both_u16(&descriptor[120..124])? != 1 || both_u16(&descriptor[124..128])? != 1 {
            return Err(invalid("multi-volume ISO sets are unsupported"));
        }
        let volume_len = u64::from(blocks) * SECTOR;
        if volume_len > source_len || volume_len < 18 * SECTOR {
            return Err(invalid("ISO volume exceeds image bounds"));
        }
        let root_len = usize::from(descriptor[156]);
        if root_len < 34 || 156 + root_len > descriptor.len() {
            return Err(invalid("invalid ISO root record"));
        }
        let root_record = &descriptor[156..156 + root_len];
        let (mut root, more) = record(root_record, is_joliet, volume_len)?;
        if !root.is_dir || more || root_record[32] != 1 || root_record[33] != 0 {
            return Err(invalid("invalid ISO root directory"));
        }
        root.name.clear();
        Ok(Self {
            source: Arc::new(Mutex::new(source)),
            volume_len,
            root,
            joliet: is_joliet,
        })
    }

    pub fn uses_joliet(&self) -> bool {
        self.joliet
    }

    /// Resolves a relative path without case sensitivity. Empty means root.
    /// Absolute paths, `.`/`..`, backslashes and empty components are rejected.
    pub fn lookup(&self, path: &str) -> io::Result<Entry> {
        let mut current = self.root.clone();
        let mut visited = HashSet::from([current.extents[0].offset]);
        let mut budget = MAX_ENTRIES;
        for (depth, name) in components(path)?.iter().enumerate() {
            if depth >= MAX_DEPTH {
                return Err(invalid("ISO path depth limit exceeded"));
            }
            let key = folded(name);
            current = self
                .directory(&current, &mut budget)?
                .into_iter()
                .find(|entry| folded(&entry.name) == key)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "ISO path not found"))?;
            if current.is_dir && !visited.insert(current.extents[0].offset) {
                return Err(invalid("ISO directory loop detected"));
            }
        }
        Ok(current)
    }

    pub fn list_dir(&self, path: &str) -> io::Result<Vec<Entry>> {
        let mut budget = MAX_ENTRIES;
        self.directory(&self.lookup(path)?, &mut budget)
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

    fn directory(&self, directory: &Entry, budget: &mut usize) -> io::Result<Vec<Entry>> {
        if !directory.is_dir || directory.len > MAX_DIRECTORY_BYTES {
            return Err(invalid(
                "not a directory or ISO directory size limit exceeded",
            ));
        }
        let mut reader = self.file(directory);
        let mut entries = Vec::<Entry>::new();
        let mut names = HashSet::new();
        let mut pending: Option<Entry> = None;
        let mut sector = [0; SECTOR as usize];
        let mut remaining = directory.len;
        while remaining > 0 {
            let count = remaining.min(SECTOR) as usize;
            reader.read_exact(&mut sector[..count])?;
            remaining -= count as u64;
            let mut at = 0;
            while at < count {
                let len = usize::from(sector[at]);
                if len == 0 {
                    if sector[at..count].iter().any(|byte| *byte != 0) {
                        return Err(invalid("nonzero ISO directory padding"));
                    }
                    break;
                }
                if len < 34 || len > count - at {
                    return Err(invalid("ISO directory record crosses sector boundary"));
                }
                *budget = budget
                    .checked_sub(1)
                    .ok_or_else(|| invalid("ISO entry limit exceeded"))?;
                let bytes = &sector[at..at + len];
                let (entry, more) = record(bytes, self.joliet, self.volume_len)?;
                at += len;
                // The format's two binary self/parent identifiers are not names.
                if bytes[32] == 1 && bytes[33] <= 1 {
                    if !entry.is_dir || pending.is_some() {
                        return Err(invalid("invalid ISO self/parent record"));
                    }
                    continue;
                }
                let entry = if let Some(mut previous) = pending.take() {
                    if entry.is_dir
                        || previous.name != entry.name
                        || previous.extents.len() >= MAX_EXTENTS
                    {
                        return Err(invalid("invalid ISO multi-extent sequence"));
                    }
                    previous.len = previous
                        .len
                        .checked_add(entry.len)
                        .ok_or_else(|| invalid("ISO file size overflow"))?;
                    previous.extents.extend(entry.extents);
                    previous
                } else {
                    if !names.insert(folded(&entry.name)) {
                        return Err(invalid("ambiguous case-insensitive ISO name"));
                    }
                    entry
                };
                if more {
                    pending = Some(entry);
                } else {
                    entries.push(entry);
                }
            }
        }
        if pending.is_some() {
            return Err(invalid("unterminated ISO multi-extent file"));
        }
        Ok(entries)
    }

    /// Validates the entire subtree and calculates its total file size before
    /// writing. Directory loops/aliases, excessive depth and entry counts fail.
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
        };
        let mut visited = HashSet::new();
        let mut budget = MAX_ENTRIES;
        let mut path_budget = MAX_PLAN_PATH_BYTES;
        let mut stack = vec![(root, PathBuf::new(), 0)];
        while let Some((directory, relative, depth)) = stack.pop() {
            if depth > MAX_DEPTH || !visited.insert(directory.extents[0].offset) {
                return Err(invalid("ISO directory loop/alias or depth limit exceeded"));
            }
            for entry in self.directory(&directory, &mut budget)? {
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

fn both_u32(bytes: &[u8]) -> io::Result<u32> {
    let little = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let big = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if little != big {
        return Err(invalid("ISO byte-order copies disagree"));
    }
    Ok(little)
}

fn both_u16(bytes: &[u8]) -> io::Result<u16> {
    let little = u16::from_le_bytes([bytes[0], bytes[1]]);
    let big = u16::from_be_bytes([bytes[2], bytes[3]]);
    if little != big {
        return Err(invalid("ISO byte-order copies disagree"));
    }
    Ok(little)
}

fn record(bytes: &[u8], joliet: bool, volume_len: u64) -> io::Result<(Entry, bool)> {
    if bytes.len() < 34 || usize::from(bytes[0]) != bytes.len() {
        return Err(invalid("short ISO directory record"));
    }
    let name_len = usize::from(bytes[32]);
    let name = bytes
        .get(33..33 + name_len)
        .ok_or_else(|| invalid("short ISO name"))?;
    if name.is_empty() {
        return Err(invalid("empty ISO name"));
    }
    let is_dir = bytes[25] & 2 != 0;
    let more = bytes[25] & 128 != 0;
    if bytes[26] != 0 || bytes[27] != 0 {
        return Err(invalid("interleaved ISO files are unsupported"));
    }
    if both_u16(&bytes[28..32])? != 1 {
        return Err(invalid("ISO entry references another volume"));
    }
    if bytes[25] & 0x64 != 0 {
        return Err(invalid(
            "associated files or reserved ISO flags are unsupported",
        ));
    }
    let offset = (u64::from(both_u32(&bytes[2..10])?) + u64::from(bytes[1])) * SECTOR;
    let len = u64::from(both_u32(&bytes[10..18])?);
    if offset > volume_len || len > volume_len - offset {
        return Err(invalid("ISO extent exceeds volume bounds"));
    }
    if is_dir && (more || len == 0 || len > MAX_DIRECTORY_BYTES) {
        return Err(invalid("invalid ISO directory extent"));
    }
    if more && (len == 0 || len % SECTOR != 0) {
        return Err(invalid("unaligned ISO multi-extent section"));
    }
    let name = if name.len() == 1 && name[0] <= 1 {
        String::new()
    } else {
        let decoded = if joliet {
            if name.len() % 2 != 0 {
                return Err(invalid("odd-length Joliet name"));
            }
            let units: Vec<u16> = name
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&units).map_err(|_| invalid("invalid Joliet name"))?
        } else {
            std::str::from_utf8(name)
                .map_err(|_| invalid("non-UTF-8 primary ISO name"))?
                .to_owned()
        };
        let mut decoded = decoded.strip_suffix(";1").unwrap_or(&decoded).to_owned();
        if !joliet && decoded.ends_with('.') {
            decoded.pop();
        }
        safe_name(&decoded)?;
        decoded
    };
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

fn folded(name: &str) -> String {
    name.to_lowercase()
}

fn safe_name(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name == "."
        || name.contains("..")
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return Err(invalid("unsafe ISO path component"));
    }
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && matches!(base.as_bytes()[3], b'1'..=b'9'))
    {
        return Err(invalid("reserved output filename in ISO"));
    }
    Ok(())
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

/// A bounded streaming file view. Seeks are relative to the file, never to the
/// image. Seeking past EOF is allowed; reads there return zero.
pub struct IsoFile<R> {
    source: Arc<Mutex<R>>,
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
    source: Arc<Mutex<R>>,
    items: Vec<(PathBuf, Entry)>,
    total_size: u64,
    file_count: usize,
}

impl<R: Read + Seek> CopyPlan<R> {
    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn file_count(&self) -> usize {
        self.file_count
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

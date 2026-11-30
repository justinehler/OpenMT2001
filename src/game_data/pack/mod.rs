//! Untrusted, local-only V1 data packs. Payload schemas belong to their item
//! owners; this container never interprets or converts opaque payload bytes.
//!
//! V1 uses canonical contiguous extents (manifest, directory, then payloads),
//! ASCII identities of 1..=128 bytes and no extensions. Integrity is damage
//! detection, not authentication. No method here opens any provenance source.
mod generation;
mod items;
mod manifest;
mod wire;

pub use generation::BuildLock;
pub use manifest::*;

use serde::{Deserialize, Serialize};
use std::{
    fmt,
    fs::File,
    io::{self, Read},
    path::Path,
};

pub const PREFIX_LEN: usize = 128;
pub const CONTAINER_MAJOR: u16 = 1;
pub const CONTAINER_MINOR: u16 = 0;
pub const MAX_ITEMS: usize = 16_384;
pub const MAX_MANIFEST: usize = 1024 * 1024;
pub const MAX_DIRECTORY: usize = 4 * 1024 * 1024;
pub const MAX_ITEM: u64 = 16 * 1024 * 1024;
pub const MAX_FILE: u64 = 128 * 1024 * 1024;
pub const MAX_IDENTITY: usize = 128;
pub const CODEC_NONE: u16 = 0;

/// Only namespace, name and major participate in directory ordering/uniqueness.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub namespace: String,
    pub name: String,
    pub major: u16,
}

/// The one availability/reason byte in a V1 directory record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Availability {
    Resolved = 0,
    Derived = 1,
    Missing = 2,
    Ambiguous = 3,
    Malformed = 4,
    DependencyMissing = 5,
    UnsupportedSchema = 6,
}
impl Availability {
    pub fn is_present(self) -> bool {
        matches!(self, Self::Resolved | Self::Derived)
    }
    fn decode(value: u8) -> Result<Self> {
        match value {
            0 => Ok(Self::Resolved),
            1 => Ok(Self::Derived),
            2 => Ok(Self::Missing),
            3 => Ok(Self::Ambiguous),
            4 => Ok(Self::Malformed),
            5 => Ok(Self::DependencyMissing),
            6 => Ok(Self::UnsupportedSchema),
            _ => Err(Error::Invalid("unknown availability/reason")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: Key,
    pub minor: u16,
    pub kind: u16,
    pub codec: u16,
    pub availability: Availability,
    pub source_id: u32,
    pub method_id: u32,
    /// Encoded bytes; V1 writers accept only codec 0 (uncompressed).
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: Key,
    pub minor: u16,
    pub kind: u16,
    pub codec: u16,
    pub availability: Availability,
    pub source_id: u32,
    pub method_id: u32,
    pub offset: u64,
    pub encoded_len: u64,
    pub decoded_len: u64,
    pub sha256: [u8; 32],
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Manifest(serde_json::Error),
    Invalid(&'static str),
    UnsupportedContainer { major: u16, minor: u16 },
    UnsupportedCodec(u16),
    Unavailable(Availability),
    Rebuild(&'static str),
    Busy(String),
}
pub type Result<T> = std::result::Result<T, Error>;
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "pack I/O: {e}"),
            Self::Manifest(e) => write!(f, "pack manifest: {e}"),
            Self::Invalid(e) => write!(f, "invalid pack: {e}"),
            Self::UnsupportedContainer { major, minor } => write!(
                f,
                "unsupported pack {major}.{minor}; leave it untouched and build another generation"
            ),
            Self::UnsupportedCodec(c) => write!(f, "unsupported item codec {c}"),
            Self::Unavailable(a) => write!(f, "item unavailable: {a:?}"),
            Self::Rebuild(e) => write!(f, "pack rebuild required: {e}"),
            Self::Busy(owner) => write!(f, "pack build already in progress: {owner}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Manifest(e)
    }
}

pub struct Pack {
    manifest: Manifest,
    entries: Vec<Entry>,
    bytes: Vec<u8>,
}
impl Pack {
    /// Reads only this pack, with a size check before allocation. Rechecks EOF
    /// after the declared file length to reject a concurrently growing file.
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if !(PREFIX_LEN as u64..=MAX_FILE).contains(&len) {
            return Err(Error::Invalid("file size limit"));
        }
        let mut prefix = [0; PREFIX_LEN];
        file.read_exact(&mut prefix)?;
        wire::prefix(&prefix, len)?;
        let mut bytes = vec![0; len as usize];
        bytes[..PREFIX_LEN].copy_from_slice(&prefix);
        file.read_exact(&mut bytes[PREFIX_LEN..])?;
        if file.read(&mut [0])? != 0 {
            return Err(Error::Invalid("file grew while reading"));
        }
        Self::decode(bytes)
    }
    pub fn decode(bytes: Vec<u8>) -> Result<Self> {
        wire::decode(bytes)
    }
    /// Sorts invented/local items by semantic key. Duplicate major keys fail.
    pub fn encode(manifest: &Manifest, items: &[Item]) -> Result<Vec<u8>> {
        wire::encode(manifest, items)
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub fn entry(&self, key: &Key) -> Option<&Entry> {
        self.entries
            .binary_search_by(|e| e.key.cmp(key))
            .ok()
            .map(|i| &self.entries[i])
    }
    /// Unknown codecs can be integrity-checked and skipped, but cannot supply
    /// a decoded item. Unknown optional schemas need never be requested.
    pub fn payload(&self, key: &Key) -> Result<Option<&[u8]>> {
        let Some(e) = self.entry(key) else {
            return Ok(None);
        };
        if !e.availability.is_present() {
            return Err(Error::Unavailable(e.availability));
        }
        if e.codec != CODEC_NONE {
            return Err(Error::UnsupportedCodec(e.codec));
        }
        Ok(Some(
            &self.bytes[e.offset as usize..(e.offset + e.encoded_len) as usize],
        ))
    }
    /// Diagnostic engine commits and detection labels do not invalidate a pack.
    /// Callers supply their required catalogue/extractor/provenance revisions.
    /// Missing optional items are retained; required schemas fail locally.
    pub fn check_compatible(&self, required: &Requirements) -> Result<()> {
        let m = &self.manifest;
        if m.catalogue_revision != required.catalogue_revision
            || m.extractor_revision != required.extractor_revision
        {
            return Err(Error::Rebuild("catalogue or extractor revision changed"));
        }
        if m.provenance != required.provenance {
            return Err(Error::Rebuild("source, patch or locale changed"));
        }
        let dependencies: std::collections::BTreeMap<_, _> = m
            .dependencies
            .iter()
            .map(|dependency| (&dependency.item, &dependency.requires))
            .collect();
        let mut pending = Vec::new();
        for schema in &required.items {
            let e = self
                .entry(&schema.key)
                .ok_or(Error::Rebuild("required item major missing"))?;
            if e.minor < schema.minor || e.kind != schema.kind {
                return Err(Error::Rebuild("required item schema changed"));
            }
            pending.push(&schema.key);
        }
        let mut checked = std::collections::BTreeSet::new();
        while let Some(key) = pending.pop() {
            if !checked.insert(key) {
                continue;
            }
            self.payload(key)?;
            if let Some(schemas) = dependencies.get(key) {
                pending.extend(schemas.iter().map(|schema| &schema.key));
            }
        }
        Ok(())
    }
}

fn identity(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_IDENTITY
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        || matches!(value, "." | "..")
    {
        return Err(Error::Invalid("invalid ASCII identity"));
    }
    Ok(())
}
fn key_valid(key: &Key) -> Result<()> {
    identity(&key.namespace)?;
    identity(&key.name)?;
    if key.major == 0 {
        return Err(Error::Invalid("zero schema major"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

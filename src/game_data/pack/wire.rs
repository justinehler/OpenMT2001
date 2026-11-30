use super::*;
use sha2::{Digest, Sha256};
use std::ops::Range;

pub(super) fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(super) struct Prefix {
    manifest: Range<usize>,
    directory: Range<usize>,
    count: usize,
}

/// This layout is deliberately independent of Rust structure padding.
pub(super) fn prefix(bytes: &[u8], actual: u64) -> Result<Prefix> {
    if bytes.len() < PREFIX_LEN || !(PREFIX_LEN as u64..=MAX_FILE).contains(&actual) {
        return Err(Error::Invalid("file size limit"));
    }
    let mut c = Cursor::new(&bytes[..PREFIX_LEN]);
    if c.take(8)? != b"OMTDPACK" {
        return Err(Error::Invalid("magic"));
    }
    let major = c.u16()?;
    let minor = c.u16()?;
    if major != CONTAINER_MAJOR || minor != CONTAINER_MINOR {
        return Err(Error::UnsupportedContainer { major, minor });
    }
    if c.u32()? != PREFIX_LEN as u32 {
        return Err(Error::Invalid("header length"));
    }
    if c.u64()? != actual {
        return Err(Error::Invalid("file length"));
    }
    let directory_offset = c.u64()?;
    let directory_len = c.u64()?;
    let manifest_offset = c.u64()?;
    let manifest_len = c.u64()?;
    let count = c.u32()? as usize;
    if count > MAX_ITEMS {
        return Err(Error::Invalid("item count limit"));
    }
    if c.u32()? != 0 {
        return Err(Error::Invalid("prefix flags"));
    }
    c.take(32)?;
    if c.take(32)?.iter().any(|b| *b != 0) {
        return Err(Error::Invalid("prefix reserved bytes"));
    }
    if manifest_len == 0 || manifest_len > MAX_MANIFEST as u64 {
        return Err(Error::Invalid("manifest size limit"));
    }
    if directory_len > MAX_DIRECTORY as u64 || (count as u64) * 85 > directory_len {
        return Err(Error::Invalid("directory size limit"));
    }
    let manifest = extent(manifest_offset, manifest_len, actual)?;
    let directory = extent(directory_offset, directory_len, actual)?;
    if manifest.start != PREFIX_LEN || directory.start != manifest.end {
        return Err(Error::Invalid("metadata extents are not canonical"));
    }
    Ok(Prefix {
        manifest,
        directory,
        count,
    })
}
fn extent(offset: u64, len: u64, actual: u64) -> Result<Range<usize>> {
    let end = offset
        .checked_add(len)
        .ok_or(Error::Invalid("extent overflow"))?;
    if offset < PREFIX_LEN as u64 || end > actual {
        return Err(Error::Invalid("extent out of range"));
    }
    Ok(offset as usize..end as usize)
}

pub(super) fn decode(bytes: Vec<u8>) -> Result<Pack> {
    let p = prefix(&bytes, bytes.len() as u64)?;
    if digest(&bytes[PREFIX_LEN..]) != bytes[64..96] {
        return Err(Error::Invalid("whole-file digest"));
    }
    let manifest: Manifest = serde_json::from_slice(&bytes[p.manifest])?;
    let mut directory = Cursor::new(&bytes[p.directory.clone()]);
    let mut entries: Vec<Entry> = Vec::with_capacity(p.count);
    let mut next = p.directory.end as u64;
    let mut decoded_total = 0u64;
    for _ in 0..p.count {
        let record_len = directory.u32()? as usize;
        if record_len < 85 {
            return Err(Error::Invalid("directory record length"));
        }
        let mut record = Cursor::new(directory.take(record_len - 4)?);
        let key = Key {
            namespace: record.string()?,
            name: record.string()?,
            major: record.u16()?,
        };
        key_valid(&key)?;
        if entries.last().is_some_and(|e| e.key >= key) {
            return Err(Error::Invalid("duplicate or unsorted directory key"));
        }
        let minor = record.u16()?;
        let kind = record.u16()?;
        let codec = record.u16()?;
        let offset = record.u64()?;
        let encoded_len = record.u64()?;
        let decoded_len = record.u64()?;
        let sha256 = record.array()?;
        let availability = Availability::decode(record.u8()?)?;
        let source_id = record.u32()?;
        let method_id = record.u32()?;
        if record.u16()? != 0 || !record.done() {
            return Err(Error::Invalid("directory reserved bytes or extension"));
        }
        if decoded_len > MAX_ITEM || encoded_len > MAX_ITEM {
            return Err(Error::Invalid("item size limit"));
        }
        decoded_total = decoded_total
            .checked_add(decoded_len)
            .ok_or(Error::Invalid("decoded size overflow"))?;
        if decoded_total > MAX_FILE {
            return Err(Error::Invalid("total decoded size limit"));
        }
        if availability.is_present() {
            let payload = extent(offset, encoded_len, bytes.len() as u64)?;
            if offset != next {
                return Err(Error::Invalid(
                    "overlapping, unsorted or gapped payload extents",
                ));
            }
            if codec == CODEC_NONE && encoded_len != decoded_len {
                return Err(Error::Invalid("uncompressed length mismatch"));
            }
            if digest(&bytes[payload.clone()]) != sha256 {
                return Err(Error::Invalid("item digest"));
            }
            next = payload.end as u64;
        } else if offset != 0 || encoded_len != 0 || decoded_len != 0 || sha256 != [0; 32] {
            return Err(Error::Invalid("absent item has payload or digest"));
        }
        entries.push(Entry {
            key,
            minor,
            kind,
            codec,
            offset,
            encoded_len,
            decoded_len,
            sha256,
            availability,
            source_id,
            method_id,
        });
    }
    if !directory.done() || next != bytes.len() as u64 {
        return Err(Error::Invalid("unclaimed directory or payload bytes"));
    }
    manifest.validate(&entries)?;
    Ok(Pack {
        manifest,
        entries,
        bytes,
    })
}

pub(super) fn encode(manifest: &Manifest, items: &[Item]) -> Result<Vec<u8>> {
    if items.len() > MAX_ITEMS {
        return Err(Error::Invalid("item count limit"));
    }
    let mut sorted: Vec<_> = items.iter().collect();
    sorted.sort_by(|a, b| a.key.cmp(&b.key));
    let mut entries = Vec::with_capacity(items.len());
    let mut directory_len = 0usize;
    let mut payload_len = 0u64;
    for item in &sorted {
        key_valid(&item.key)?;
        if entries.last().is_some_and(|e: &Entry| e.key == item.key) {
            return Err(Error::Invalid("duplicate directory key"));
        }
        if item.codec != CODEC_NONE {
            return Err(Error::UnsupportedCodec(item.codec));
        }
        if item.payload.len() as u64 > MAX_ITEM
            || (!item.availability.is_present() && !item.payload.is_empty())
        {
            return Err(Error::Invalid("item payload size or absence"));
        }
        directory_len += 83 + item.key.namespace.len() + item.key.name.len();
        payload_len = payload_len
            .checked_add(item.payload.len() as u64)
            .ok_or(Error::Invalid("payload size overflow"))?;
        if directory_len > MAX_DIRECTORY || payload_len > MAX_FILE {
            return Err(Error::Invalid("directory or payload size limit"));
        }
        entries.push(Entry {
            key: item.key.clone(),
            minor: item.minor,
            kind: item.kind,
            codec: item.codec,
            availability: item.availability,
            source_id: item.source_id,
            method_id: item.method_id,
            offset: 0,
            encoded_len: item.payload.len() as u64,
            decoded_len: item.payload.len() as u64,
            sha256: if item.availability.is_present() {
                digest(&item.payload)
            } else {
                [0; 32]
            },
        });
    }
    manifest.validate(&entries)?;
    let mut json = LimitedJson(Vec::new());
    serde_json::to_writer(&mut json, manifest)?;
    let json = json.0;
    let mut next = PREFIX_LEN as u64 + json.len() as u64 + directory_len as u64;
    let file_len = next
        .checked_add(payload_len)
        .ok_or(Error::Invalid("file size overflow"))?;
    if file_len > MAX_FILE {
        return Err(Error::Invalid("file size limit"));
    }
    let mut bytes = Vec::with_capacity(file_len as usize);
    bytes.extend_from_slice(&[0; PREFIX_LEN]);
    bytes.extend_from_slice(&json);
    for e in &mut entries {
        if e.availability.is_present() {
            e.offset = next;
            next += e.encoded_len;
        }
        let record_len = 83 + e.key.namespace.len() + e.key.name.len();
        bytes.extend_from_slice(&(record_len as u32).to_le_bytes());
        for value in [&e.key.namespace, &e.key.name] {
            bytes.extend_from_slice(&(value.len() as u16).to_le_bytes());
            bytes.extend_from_slice(value.as_bytes());
        }
        for value in [e.key.major, e.minor, e.kind, e.codec] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        for value in [e.offset, e.encoded_len, e.decoded_len] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&e.sha256);
        bytes.push(e.availability as u8);
        bytes.extend_from_slice(&e.source_id.to_le_bytes());
        bytes.extend_from_slice(&e.method_id.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    for item in sorted {
        bytes.extend_from_slice(&item.payload);
    }
    bytes[..8].copy_from_slice(b"OMTDPACK");
    bytes[8..10].copy_from_slice(&CONTAINER_MAJOR.to_le_bytes());
    bytes[10..12].copy_from_slice(&CONTAINER_MINOR.to_le_bytes());
    bytes[12..16].copy_from_slice(&(PREFIX_LEN as u32).to_le_bytes());
    for (at, value) in [
        (16, file_len),
        (24, (PREFIX_LEN + json.len()) as u64),
        (32, directory_len as u64),
        (40, PREFIX_LEN as u64),
        (48, json.len() as u64),
    ] {
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }
    bytes[56..60].copy_from_slice(&(items.len() as u32).to_le_bytes());
    let hash = digest(&bytes[PREFIX_LEN..]);
    bytes[64..96].copy_from_slice(&hash);
    Ok(bytes)
}

struct LimitedJson(Vec<u8>);
impl io::Write for LimitedJson {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_MANIFEST - self.0.len() {
            return Err(io::Error::other("manifest size limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(len)
            .ok_or(Error::Invalid("record size overflow"))?;
        let value = self
            .bytes
            .get(self.at..end)
            .ok_or(Error::Invalid("truncated record"))?;
        self.at = end;
        Ok(value)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut result = [0; N];
        result.copy_from_slice(self.take(N)?);
        Ok(result)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    fn string(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        if len == 0 || len > MAX_IDENTITY {
            return Err(Error::Invalid("identity size limit"));
        }
        let value =
            std::str::from_utf8(self.take(len)?).map_err(|_| Error::Invalid("identity UTF-8"))?;
        identity(value)?;
        Ok(value.to_owned())
    }
    fn done(&self) -> bool {
        self.at == self.bytes.len()
    }
}

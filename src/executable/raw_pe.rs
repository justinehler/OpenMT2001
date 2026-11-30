//! Bounded PE32 parsing; this module alone translates native VAs to file offsets.

use std::borrow::Cow;

use super::schema::{FileOffset, SourceSpan, UserVa};

#[derive(Clone, Debug)]
pub struct Section {
    pub rva: u32,
    pub virtual_size: u32,
    pub raw: SourceSpan,
    pub characteristics: u32,
}

impl Section {
    pub fn mapped_len(&self) -> u64 {
        u64::from(self.virtual_size).max(self.raw.len as u64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relocation {
    pub address: UserVa,
    pub kind: u8,
}

pub struct RawPe<'a> {
    bytes: Cow<'a, [u8]>,
    base: UserVa,
    sections: Vec<Section>,
    relocations: Vec<Relocation>,
}

impl<'a> RawPe<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.get(..2) != Some(b"MZ") {
            return Err("missing DOS signature".into());
        }
        let pe = le32(bytes, 0x3c)? as usize;
        let coff = take(bytes, pe, 24)?;
        if coff.get(..4) != Some(b"PE\0\0") || le16(coff, 4)? != 0x14c {
            return Err("expected x86 PE image".into());
        }
        let count = usize::from(le16(coff, 6)?);
        // PE loaders support at most 96 sections. Bound parser work as well.
        if count > 96 {
            return Err("too many PE sections".into());
        }
        let optional_size = usize::from(le16(coff, 20)?);
        let optional = pe.checked_add(24).ok_or("PE header overflow")?;
        let header = take(bytes, optional, optional_size)?;
        if optional_size < 32 || le16(header, 0)? != 0x10b {
            return Err("expected PE32 optional header".into());
        }
        let base = UserVa(le32(header, 28)?);
        let table = optional
            .checked_add(optional_size)
            .ok_or("PE table overflow")?;
        let entries = take(bytes, table, count * 40)?;
        let mut sections = Vec::with_capacity(count);
        for entry in entries.as_chunks::<40>().0 {
            let section = Section {
                virtual_size: le32(entry, 8)?,
                rva: le32(entry, 12)?,
                raw: SourceSpan {
                    len: le32(entry, 16)? as usize,
                    offset: FileOffset(le32(entry, 20)? as usize),
                },
                characteristics: le32(entry, 36)?,
            };
            take(bytes, section.raw.offset.0, section.raw.len)?;
            if u64::from(base.0) + u64::from(section.rva) + section.mapped_len() > 1u64 << 32 {
                return Err("PE section virtual range overflow".into());
            }
            sections.push(section);
        }
        // Check independently of table order. Both kinds of alias make a raw
        // source/provenance ambiguous, even if the aliased payload is equal.
        for (index, section) in sections.iter().enumerate() {
            for other in &sections[..index] {
                if overlaps(
                    section.rva as u64,
                    section.mapped_len(),
                    other.rva as u64,
                    other.mapped_len(),
                ) {
                    return Err("overlapping PE virtual sections".into());
                }
                if overlaps(
                    section.raw.offset.0 as u64,
                    section.raw.len as u64,
                    other.raw.offset.0 as u64,
                    other.raw.len as u64,
                ) {
                    return Err("overlapping PE raw sections".into());
                }
            }
        }
        let mut image = Self {
            bytes: Cow::Borrowed(bytes),
            base,
            sections,
            relocations: Vec::new(),
        };
        // Short optional headers are retained for existing authored test PEs.
        // A present directory must fit the header that declares it.
        if header.len() >= 96 {
            let directories = le32(header, 92)? as usize;
            if directories > (header.len() - 96) / 8 {
                return Err("truncated PE data directories".into());
            }
            if directories > 5 {
                let rva = le32(header, 96 + 5 * 8)?;
                let size = le32(header, 100 + 5 * 8)?;
                if size != 0 {
                    let address = UserVa(
                        base.0
                            .checked_add(rva)
                            .ok_or("relocation address overflow")?,
                    );
                    image.relocations =
                        image.parse_relocations(image.at(address, size as usize)?)?;
                }
            }
        }
        Ok(image)
    }

    /// Own the file alongside its parsed metadata, without self references.
    pub fn parse_owned(bytes: Vec<u8>) -> Result<RawPe<'static>, String> {
        let RawPe {
            base,
            sections,
            relocations,
            ..
        } = RawPe::parse(&bytes)?;
        Ok(RawPe {
            bytes: Cow::Owned(bytes),
            base,
            sections,
            relocations,
        })
    }

    /// Whole-source identity for reviewed extraction fast paths, never an
    /// admission restriction or a digest of a short payload.
    pub(crate) fn source_sha256(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        Sha256::digest(self.bytes.as_ref()).into()
    }

    pub fn base(&self) -> UserVa {
        self.base
    }
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }
    pub fn relocations(&self) -> &[Relocation] {
        &self.relocations
    }

    pub fn file_at(&self, span: SourceSpan) -> Result<&[u8], String> {
        take(&self.bytes, span.offset.0, span.len)
    }

    /// Read only initialized section bytes, including file-alignment padding.
    /// No relocation fixups or virtual zero-fill bytes are synthesized.
    pub fn at(&self, address: UserVa, len: usize) -> Result<&[u8], String> {
        self.file_at(SourceSpan {
            offset: self.file_offset(address, len)?,
            len,
        })
    }

    pub fn file_offset(&self, address: UserVa, len: usize) -> Result<FileOffset, String> {
        let rva = address
            .0
            .checked_sub(self.base.0)
            .ok_or("address precedes image")?;
        for section in &self.sections {
            if let Some(delta) = rva.checked_sub(section.rva) {
                let delta = delta as usize;
                if delta
                    .checked_add(len)
                    .is_some_and(|end| end <= section.raw.len)
                {
                    return Ok(FileOffset(section.raw.offset.0 + delta));
                }
            }
        }
        Err(format!(
            "native address {:08x} length {len} is not backed by image bytes",
            address.0
        ))
    }

    /// Identity validation includes a section's virtual zero-fill tail.
    pub fn contains_virtual(&self, address: UserVa, len: u32) -> bool {
        let Some(rva) = address.0.checked_sub(self.base.0) else {
            return false;
        };
        self.sections.iter().any(|section| {
            rva.checked_sub(section.rva)
                .is_some_and(|delta| u64::from(delta) + u64::from(len) <= section.mapped_len())
        })
    }

    /// Require payload sources to belong to a single initialized section.
    pub fn contains_source(&self, source: SourceSpan) -> bool {
        self.sections.iter().any(|section| {
            source
                .offset
                .0
                .checked_sub(section.raw.offset.0)
                .is_some_and(|delta| {
                    delta
                        .checked_add(source.len)
                        .is_some_and(|end| end <= section.raw.len)
                })
        })
    }

    fn parse_relocations(&self, mut bytes: &[u8]) -> Result<Vec<Relocation>, String> {
        let mut relocations = Vec::new();
        while !bytes.is_empty() {
            let page = le32(bytes, 0)?;
            let size = le32(bytes, 4)? as usize;
            if size < 8 || !size.is_multiple_of(2) || size > bytes.len() {
                return Err("malformed PE relocation block".into());
            }
            for entry in bytes[8..size].as_chunks::<2>().0 {
                let entry = u16::from_le_bytes([entry[0], entry[1]]);
                let kind = (entry >> 12) as u8;
                if kind == 0 {
                    continue;
                } // alignment entry
                if kind != 3 {
                    return Err("unsupported PE32 relocation kind".into());
                }
                let address = UserVa(
                    self.base
                        .0
                        .checked_add(page)
                        .and_then(|base| base.checked_add(u32::from(entry & 0xfff)))
                        .ok_or("PE relocation target overflow")?,
                );
                if !self.contains_virtual(address, 4) {
                    return Err("PE relocation target outside image".into());
                }
                relocations.push(Relocation { address, kind });
            }
            bytes = &bytes[size..];
        }
        Ok(relocations)
    }
}

fn overlaps(start: u64, len: u64, other: u64, other_len: u64) -> bool {
    len != 0 && other_len != 0 && start < other + other_len && other < start + len
}

fn take(bytes: &[u8], at: usize, len: usize) -> Result<&[u8], String> {
    let end = at.checked_add(len).ok_or("PE offset overflow")?;
    bytes
        .get(at..end)
        .ok_or_else(|| "PE range outside file".into())
}

fn le16(bytes: &[u8], at: usize) -> Result<u16, String> {
    let bytes = take(bytes, at, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn le32(bytes: &[u8], at: usize) -> Result<u32, String> {
    let bytes = take(bytes, at, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

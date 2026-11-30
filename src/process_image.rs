//! Owned *process allocation* cells, never a fresh-game/warm-load reset.
//! Data comes from the supplied PE; no original payload is embedded here.
use std::collections::BTreeMap;

struct Allocation {
    bytes: Vec<u8>,
    initialized: Vec<bool>,
}
pub struct Cells {
    allocations: BTreeMap<u32, Allocation>,
}
impl Cells {
    /// Raw preferred-address allocation of a whole image, only right for 1.4.
    /// Tests use it as an oracle; the game builds the interface entities from
    /// `interface_birth` and named data, and startup uses `ProcessSchema`.
    pub fn process_allocation(pe: &[u8]) -> Result<Self, String> {
        use crate::executable::{raw_pe::RawPe, schema::UserVa};
        let raw = RawPe::parse(pe)?;
        let total: u64 = raw
            .sections()
            .iter()
            .map(|section| section.mapped_len())
            .sum();
        if total > 64 * 1024 * 1024 {
            return Err("supplied PE allocation too large".into());
        }
        let mut cells = Self {
            allocations: BTreeMap::new(),
        };
        for section in raw.sections() {
            let len = section.mapped_len() as usize;
            if len == 0 {
                continue;
            }
            let start = raw
                .base()
                .0
                .checked_add(section.rva)
                .ok_or("PE address overflow")?;
            let bytes = loader_bytes(&raw, UserVa(start), len)?;
            cells.insert(start, bytes, true)?;
        }
        Ok(cells)
    }

    /// Birth storage of the interface entities, keyed by the engine's own
    /// 1.4 positions on every game version. Static child objects and the
    /// zero-filled tail start as zero; the only other entries are the two
    /// method roles the primitive constructors check. Nothing is copied from
    /// the supplied file: names, tables and constants are named game data.
    pub fn interface_birth() -> Self {
        let mut cells = Self {
            allocations: BTreeMap::new(),
        };
        for (start, bytes) in [
            // Child statics and the first auction object, then the tail.
            (0x560820, vec![0; 0x561000 - 0x560820]),
            (0x561000, vec![0; 0x9aaf18 - 0x561000]),
            // Navigator slot04 and the default Text reset slot.
            (0x52557c, 0x43d010u32.to_le_bytes().to_vec()),
            (0x525934, 0x43b370u32.to_le_bytes().to_vec()),
        ] {
            let known = vec![true; bytes.len()];
            cells.allocations.insert(
                start,
                Allocation {
                    bytes,
                    initialized: known,
                },
            );
        }
        cells
    }

    pub(crate) fn from_process_schema(
        raw: &crate::executable::raw_pe::RawPe<'_>,
        bindings: &[crate::executable::process::ProcessBinding],
    ) -> Result<Self, String> {
        let mut cells = Self {
            allocations: BTreeMap::new(),
        };
        let total: u64 = bindings.iter().map(|binding| u64::from(binding.len)).sum();
        if total > 64 * 1024 * 1024 {
            return Err("process schema allocation too large".into());
        }
        for binding in bindings {
            cells.insert(
                binding.canonical,
                loader_bytes(raw, binding.native, binding.len as usize)?,
                true,
            )?;
        }
        Ok(cells)
    }
    /// Loader zero-fill for declared process fields only. Heap allocations still
    /// require their individual constructors before any byte can be read.
    pub(crate) fn zeroed_loader(fields: &[(u32, u32)]) -> Result<Self, String> {
        let mut cells = Self {
            allocations: BTreeMap::new(),
        };
        for &(address, len) in fields {
            cells.insert(address, vec![0; len as usize], true)?;
        }
        Ok(cells)
    }

    fn insert(&mut self, start: u32, bytes: Vec<u8>, known: bool) -> Result<(), String> {
        let end = u64::from(start) + bytes.len() as u64;
        if end > u64::from(u32::MAX) + 1 {
            return Err("UI allocation wraps address space".into());
        }
        if self.allocations.iter().any(|(&s, a)| {
            u64::from(s) < end && u64::from(start) < u64::from(s) + a.bytes.len() as u64
        }) {
            return Err("overlapping UI allocation".into());
        }
        self.allocations.insert(
            start,
            Allocation {
                initialized: vec![known; bytes.len()],
                bytes,
            },
        );
        Ok(())
    }
    /// Native heap storage is NOT presumed zero. Every consumed byte must be
    /// supplied by its actual constructor/layout writer before a read.
    pub fn heap_allocation(&mut self, start: u32, length: usize) -> Result<(), String> {
        self.insert(start, vec![0; length], false)
    }
    fn location(&self, address: u32, length: usize) -> Result<(u32, usize), String> {
        let (&start, a) = self
            .allocations
            .range(..=address)
            .next_back()
            .ok_or_else(|| format!("UI cell{address:08x} has no allocation"))?;
        let offset = (address - start) as usize;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > a.bytes.len())
        {
            return Err(format!(
                "UI cell range{address:08x}/{length} leaves actual allocation"
            ));
        }
        Ok((start, offset))
    }
    pub fn read(&self, address: u32, length: usize) -> Result<&[u8], String> {
        let (s, o) = self.location(address, length)?;
        let a = &self.allocations[&s];
        if a.initialized[o..o + length].iter().any(|v| !*v) {
            return Err(format!(
                "UI cell{address:08x}/{length} lacks actual constructor/layout producer"
            ));
        }
        Ok(&a.bytes[o..o + length])
    }
    pub fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), String> {
        let (s, o) = self.location(address, bytes.len())?;
        let a = self.allocations.get_mut(&s).unwrap();
        a.bytes[o..o + bytes.len()].copy_from_slice(bytes);
        a.initialized[o..o + bytes.len()].fill(true);
        Ok(())
    }
    pub fn byte(&self, a: u32) -> Result<u8, String> {
        Ok(self.read(a, 1)?[0])
    }
    pub fn half(&self, a: u32) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.read(a, 2)?.try_into().unwrap()))
    }
    pub fn word(&self, a: u32) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.read(a, 4)?.try_into().unwrap()))
    }
    pub fn float(&self, a: u32) -> Result<f32, String> {
        Ok(f32::from_bits(self.word(a)?))
    }
    pub fn set_byte(&mut self, a: u32, v: u8) -> Result<(), String> {
        self.write(a, &[v])
    }
    pub fn set_word(&mut self, a: u32, v: u32) -> Result<(), String> {
        self.write(a, &v.to_le_bytes())
    }
    pub fn rect(&self, a: u32) -> Result<[f32; 4], String> {
        Ok([
            self.float(a)?,
            self.float(a + 4)?,
            self.float(a + 8)?,
            self.float(a + 12)?,
        ])
    }
    pub fn extent(&self, a: u32) -> Result<[f32; 5], String> {
        let r = self.rect(a)?;
        Ok([r[0], r[1], r[2], r[3], self.float(a + 16)?])
    }
    pub fn ntbs(&self, a: u32, max: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        for i in 0..max {
            let b = self.byte(a.checked_add(i as u32).ok_or("NTBS address overflow")?)?;
            if b == 0 {
                return Ok(out);
            }
            out.push(b);
        }
        Err("supplied UI NTBS exceeds bounded actual consumer".into())
    }
}

/// Windows' initialized copy followed by virtual-tail zero fill. A read can
/// straddle that boundary, but it cannot leave its actual mapped section.
fn loader_bytes(
    raw: &crate::executable::raw_pe::RawPe<'_>,
    address: crate::executable::schema::UserVa,
    len: usize,
) -> Result<Vec<u8>, String> {
    let rva = address
        .0
        .checked_sub(raw.base().0)
        .ok_or("loader address precedes image")?;
    for section in raw.sections() {
        if let Some(offset) = rva.checked_sub(section.rva)
            && u64::from(offset) + len as u64 <= section.mapped_len()
        {
            let mut bytes = vec![0; len];
            let initialized = section.raw.len.saturating_sub(offset as usize).min(len);
            if initialized != 0 {
                bytes[..initialized].copy_from_slice(raw.at(address, initialized)?);
            }
            return Ok(bytes);
        }
    }
    Err(format!(
        "loader field {:08x}/{len} leaves mapped storage",
        address.0
    ))
}

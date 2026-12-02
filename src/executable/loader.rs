//! Native loader-byte extraction, shared by resolved process bindings and
//! the raw-image test/oracle path. Addresses are supplied-image VAs, never
//! canonical gameplay keys or a presumed version's section positions.

/// Windows' initialized copy followed by virtual-tail zero fill. A read can
/// straddle that boundary, but it cannot leave its actual mapped section.
pub(crate) fn loader_bytes(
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
            && u64::from(offset)
                .checked_add(len as u64)
                .is_some_and(|end| end <= section.mapped_len())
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

#[cfg(test)]
mod tests {
    use super::loader_bytes;
    use crate::executable::{raw_pe::RawPe, schema::UserVa};

    // Invented metadata and data only, with independently moved native storage.
    fn fixture(base: u32, rva: u32) -> Vec<u8> {
        let mut bytes = vec![0; 0x208];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        for (at, value) in [(0x84, 0x14cu16), (0x86, 1), (0x94, 32), (0x98, 0x10b)] {
            bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
        }
        for (at, value) in [
            (0x3c, 0x80u32),
            (0xb4, base),
            (0xc0, 24),
            (0xc4, rva),
            (0xc8, 8),
            (0xcc, 0x200),
            (0xdc, 0xc0000040),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[0x200..].copy_from_slice(&[13, 27, 41, 55, 69, 83, 97, 111]);
        bytes
    }

    #[test]
    fn loader_uses_native_storage_and_zero_fills_only_its_mapped_tail() {
        for (base, rva) in [
            (0x1100_0000, 0x3000),
            (0x2300_0000, 0x7000),
            (0x3700_0000, 0x9000),
            (0x4900_0000, 0x5000),
        ] {
            let bytes = fixture(base, rva);
            let raw = RawPe::parse(&bytes).unwrap();
            let start = base + rva;
            assert_eq!(
                loader_bytes(&raw, UserVa(start), 8).unwrap(),
                bytes[0x200..]
            );
            assert_eq!(
                loader_bytes(&raw, UserVa(start + 6), 5).unwrap(),
                [97, 111, 0, 0, 0]
            );
            assert_eq!(loader_bytes(&raw, UserVa(start + 20), 4).unwrap(), [0; 4]);
            assert!(loader_bytes(&raw, UserVa(start + 23), 2).is_err());
            assert!(loader_bytes(&raw, UserVa(base - 1), 1).is_err());
            assert!(loader_bytes(&raw, UserVa(start - 1), 1).is_err());
        }
    }

    #[test]
    fn oversized_loader_range_returns_an_error() {
        let bytes = fixture(0x1100_0000, 0x3000);
        let raw = RawPe::parse(&bytes).unwrap();
        assert!(loader_bytes(&raw, UserVa(0x1100_3001), usize::MAX).is_err());
    }
}

//! Explicit V2 runtime records embedded beside the recovered native records.
//! This extension is not evidence of original-game compatibility. No host I/O.
use super::SaveFile;
/// Section tag the engine writes for its extension. The original 1.4 save
/// loader (0x4bc290) reads each section's tag and length, and only acts on a
/// section whose tag shares a bit with the mask it was asked for. Tag 0 shares
/// no bit with any mask, so the original skips the whole section by its declared
/// length and carries on to the next one. Any tag with a mask bit it does not
/// know raises the "unknown section" error and stops the load.
pub const TAG: u32 = 0;
/// Tag that engine builds wrote before the original's loader behaviour was
/// checked. The original refuses such saves; the engine still reads them.
pub const LEGACY_TAG: u32 = 0x56320001;
const MAGIC: &[u8; 8] = b"OMT2SAVE";
pub const VERSION: u32 = 1;
// VERSION1: frontend base runtime records1..13.
// VERSION2: base plus14 auction continuation OR15 strategic host view.
// VERSION3: base plus16 independent placement RNG, optionally14 OR15.
// VERSION4: VERSION3 plus17 complete portable dust pool and independent RNG.
// VERSION5: VERSION4 plus18 legacy empty-map offline Skirmish selection.
// VERSION6: same exact section set, with versioned map provenance in18.
// The frontend validates each exact record set; this container keeps payloads
// opaque and retains VERSION1 as the default for legacy append callers.
pub struct Extension<'a> {
    pub version: u32,
    pub records: std::collections::BTreeMap<u32, &'a [u8]>,
}
impl<'a> Extension<'a> {
    /// The retained frontend's exact supported runtime record sets.
    pub fn validate_runtime_section_set(&self) -> Result<(), String> {
        let auction = self.records.contains_key(&14);
        let view = self.records.contains_key(&15);
        let valid = match self.version {
            1 => self.records.len() == 13,
            2 => self.records.len() == 14 && auction != view,
            3 => {
                self.records.contains_key(&16)
                    && !(auction && view)
                    && self.records.len() == 14 + usize::from(auction || view)
            }
            4 => {
                self.records.contains_key(&16)
                    && self.records.contains_key(&17)
                    && !(auction && view)
                    && self.records.len() == 15 + usize::from(auction || view)
            }
            5 | 6 => {
                self.records.contains_key(&16)
                    && self.records.contains_key(&17)
                    && self.records.contains_key(&18)
                    && !(auction && view)
                    && self.records.len() == 16 + usize::from(auction || view)
            }
            _ => false,
        };
        if !(1..=13).all(|tag| self.records.contains_key(&tag)) || !valid {
            return Err("V2 runtime section set is incomplete or unsupported".into());
        }
        Ok(())
    }
    /// The extension section is the one with `LEGACY_TAG`, or the one with
    /// `TAG` whose payload starts with the extension magic. Any other section
    /// with `TAG` is not ours and is ignored.
    pub fn parse(save: &SaveFile<'a>) -> Result<Option<Self>, String> {
        let mut sections = save
            .sections
            .iter()
            .filter(|s| s.tag == LEGACY_TAG || (s.tag == TAG && s.payload.starts_with(MAGIC)));
        let Some(section) = sections.next() else {
            return Ok(None);
        };
        if sections.next().is_some() {
            return Err("duplicate V2 save extension".into());
        }
        let bytes = section.payload;
        let version = bytes
            .get(8..12)
            .map(|row| u32::from_le_bytes(row.try_into().unwrap()));
        if bytes.get(..8) != Some(MAGIC) || !matches!(version, Some(1..=6)) {
            return Err("unsupported V2 save extension version".into());
        }
        let mut at = 12;
        let mut records = std::collections::BTreeMap::new();
        while at < bytes.len() {
            let header = bytes
                .get(at..at + 8)
                .ok_or("truncated V2 extension header")?;
            let tag = u32::from_le_bytes(header[..4].try_into().unwrap());
            let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
            at += 8;
            let end = at.checked_add(size).ok_or("V2 extension length overflow")?;
            let payload = bytes.get(at..end).ok_or("truncated V2 extension record")?;
            if records.insert(tag, payload).is_some() {
                return Err("duplicate V2 extension record".into());
            }
            at = end;
        }
        Ok(Some(Self {
            version: version.unwrap(),
            records,
        }))
    }
    pub fn required(&self, tag: u32) -> Result<&'a [u8], String> {
        self.records
            .get(&tag)
            .copied()
            .ok_or_else(|| format!("V2 save missing runtime record {tag}"))
    }
}
/// Append a single versioned extension before the native eight-byte terminator.
pub fn append(native: &mut Vec<u8>, records: &[(u32, Vec<u8>)]) -> Result<(), String> {
    append_version(native, records, VERSION)
}
pub fn append_version(
    native: &mut Vec<u8>,
    records: &[(u32, Vec<u8>)],
    version: u32,
) -> Result<(), String> {
    if !matches!(version, 1..=6) {
        return Err("unsupported V2 save extension output version".into());
    }
    let save = SaveFile::parse(native)?;
    if Extension::parse(&save)?.is_some() {
        return Err("save already contains a V2 extension".into());
    }
    let mut payload = MAGIC.to_vec();
    payload.extend_from_slice(&version.to_le_bytes());
    let mut seen = std::collections::BTreeSet::new();
    for (tag, row) in records {
        if !seen.insert(*tag) {
            return Err("duplicate V2 extension output record".into());
        }
        payload.extend_from_slice(&tag.to_le_bytes());
        payload.extend_from_slice(
            &u32::try_from(row.len())
                .map_err(|_| "V2 record exceeds DWORD")?
                .to_le_bytes(),
        );
        payload.extend_from_slice(row);
    }
    let terminator = native.split_off(native.len() - 8);
    native.extend_from_slice(&TAG.to_le_bytes());
    native.extend_from_slice(
        &u32::try_from(payload.len())
            .map_err(|_| "V2 extension exceeds DWORD")?
            .to_le_bytes(),
    );
    native.extend_from_slice(&payload);
    native.extend_from_slice(&terminator);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the original 1.4 loader (0x4bc290) has a case for this tag: the
    /// version, the reserved no-op, and one bit per section from 0x4 and from
    /// 0x10 up to 0x400000.
    fn original_knows(tag: u32) -> bool {
        matches!(tag, 1 | 2 | 4) || (tag.is_power_of_two() && (0x10..=0x40_0000).contains(&tag))
    }

    /// Walks a save the way the original's loader does for a section mask: a
    /// section is acted on only when its tag shares a bit with the mask, an
    /// unknown tag stops the load with an error, and the cursor always moves by
    /// the declared length. Returns the tags acted on and the cursor after the
    /// terminator tag.
    fn original_walk(bytes: &[u8], mut requested: u32) -> Result<(Vec<u32>, usize), u32> {
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let (mut cursor, mut acted) = (0, Vec::new());
        loop {
            let tag = word(cursor);
            cursor += 4;
            let mut length = 0;
            if tag != u32::MAX {
                length = word(cursor) as usize;
                cursor += 4;
            }
            if requested & tag != 0 {
                match tag {
                    u32::MAX => return Ok((acted, cursor)),
                    1 | 0x2000 => requested &= !tag,
                    tag if original_knows(tag) => {}
                    tag => return Err(tag),
                }
                acted.push(tag);
            }
            if requested == 0 {
                return Ok((acted, cursor));
            }
            cursor += length;
        }
    }

    fn section(tag: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = tag.to_le_bytes().to_vec();
        bytes.extend((payload.len() as u32).to_le_bytes());
        bytes.extend(payload);
        bytes
    }

    /// A save shaped like the original's: version, metadata, building and
    /// player tables, then the terminator word and its padding.
    fn native_save(extra: &[(u32, &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (tag, payload) in [
            (1, &[7u8; 40][..]),
            (0x2000, &[1; 16]),
            (4, &[2; 24]),
            (0x40, &[3; 12]),
            (0x400, &[4; 8]),
        ] {
            bytes.extend(section(tag, payload));
        }
        for (tag, payload) in extra {
            bytes.extend(section(*tag, payload));
        }
        bytes.extend(u32::MAX.to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes
    }

    fn base_records() -> Vec<(u32, Vec<u8>)> {
        (1..=13).map(|tag| (tag, vec![tag as u8; 3])).collect()
    }

    /// Byte-for-byte what the engine wrote before the retag: the extension
    /// under `LEGACY_TAG`, built here without the writer so the old format
    /// stays pinned even though the writer no longer produces it.
    fn legacy_save(records: &[(u32, Vec<u8>)], version: u32) -> Vec<u8> {
        let mut payload = b"OMT2SAVE".to_vec();
        payload.extend(version.to_le_bytes());
        for (tag, row) in records {
            payload.extend(tag.to_le_bytes());
            payload.extend((row.len() as u32).to_le_bytes());
            payload.extend(row);
        }
        native_save(&[(0x5632_0001, &payload)])
    }

    #[test]
    fn writer_uses_the_skippable_tag_and_round_trips() {
        let mut bytes = native_save(&[]);
        let native_len = bytes.len();
        append_version(&mut bytes, &base_records(), 1).unwrap();
        let at = native_len - 8;
        assert_eq!(bytes[at..at + 4], TAG.to_le_bytes());
        assert_eq!(
            bytes[at + 4..at + 8],
            ((bytes.len() - native_len) as u32 - 8).to_le_bytes()
        );
        assert!(!bytes.windows(4).any(|w| w == &LEGACY_TAG.to_le_bytes()[..]));
        let save = SaveFile::parse(&bytes).unwrap();
        let extension = Extension::parse(&save).unwrap().unwrap();
        assert_eq!(extension.version, 1);
        assert_eq!(extension.records.len(), 13);
        assert_eq!(extension.required(7).unwrap(), [7, 7, 7]);
        extension.validate_runtime_section_set().unwrap();
        assert!(append_version(&mut bytes, &base_records(), 1).is_err());
    }

    #[test]
    fn saves_written_with_the_old_tag_still_load() {
        for version in 1..=2 {
            let mut records = base_records();
            if version == 2 {
                records.push((15, vec![9]));
            }
            let bytes = legacy_save(&records, version);
            let save = SaveFile::parse(&bytes).unwrap();
            let extension = Extension::parse(&save).unwrap().unwrap();
            assert_eq!(extension.version, version);
            assert_eq!(extension.records.len(), records.len());
            for (tag, row) in &records {
                assert_eq!(extension.required(*tag).unwrap(), row);
            }
            extension.validate_runtime_section_set().unwrap();
            // The writer refuses to stack a second extension on an old one.
            let mut again = bytes.clone();
            assert!(append_version(&mut again, &records, version).is_err());
        }
        // Old and new tags together are two extensions, not one.
        let mut both = legacy_save(&base_records(), 1);
        assert!(append_version(&mut both, &base_records(), 1).is_err());
        let mut payload = b"OMT2SAVE".to_vec();
        payload.extend(1u32.to_le_bytes());
        let bytes = native_save(&[(LEGACY_TAG, &payload), (TAG, &payload)]);
        assert!(
            Extension::parse(&SaveFile::parse(&bytes).unwrap())
                .err()
                .unwrap()
                .contains("duplicate")
        );
    }

    #[test]
    fn a_section_with_the_same_tag_that_is_not_ours_is_not_the_extension() {
        // The original never writes tag 0 or 2, but a save may carry one; only
        // the magic marks our section.
        for tag in [TAG, 2] {
            for payload in [&b""[..], b"OMT2", b"NOTOURS!\x01\0\0\0", &[0u8; 64]] {
                let bytes = native_save(&[(tag, payload)]);
                let save = SaveFile::parse(&bytes).unwrap();
                assert!(Extension::parse(&save).unwrap().is_none(), "tag {tag}");
                // Ours can still be added next to it and is the only one found.
                let mut bytes = bytes;
                append_version(&mut bytes, &base_records(), 1).unwrap();
                let save = SaveFile::parse(&bytes).unwrap();
                let extension = Extension::parse(&save).unwrap().unwrap();
                assert_eq!(extension.records.len(), 13);
            }
        }
        // Tag 2 carrying our magic is still not the extension.
        let mut payload = b"OMT2SAVE".to_vec();
        payload.extend(1u32.to_le_bytes());
        let bytes = native_save(&[(2, &payload)]);
        assert!(
            Extension::parse(&SaveFile::parse(&bytes).unwrap())
                .unwrap()
                .is_none()
        );
        // Our magic with a version this build cannot read is an error.
        let mut payload = b"OMT2SAVE".to_vec();
        payload.extend(99u32.to_le_bytes());
        let bytes = native_save(&[(TAG, &payload)]);
        assert!(Extension::parse(&SaveFile::parse(&bytes).unwrap()).is_err());
        let bytes = native_save(&[(TAG, b"OMT2SAVE")]);
        assert!(Extension::parse(&SaveFile::parse(&bytes).unwrap()).is_err());
    }

    #[test]
    fn the_original_loader_walks_past_the_new_section_but_refused_the_old_one() {
        let native = native_save(&[]);
        let (native_acted, native_end) = original_walk(&native, u32::MAX).unwrap();
        assert_eq!(native_acted, [1, 0x2000, 4, 0x40, 0x400]);
        let mut written = native.clone();
        append_version(&mut written, &base_records(), 1).unwrap();
        // Same sections acted on, and the terminator is found at the same place
        // relative to the end: the whole extension was skipped by its length.
        let (acted, end) = original_walk(&written, u32::MAX).unwrap();
        assert_eq!(acted, native_acted);
        assert_eq!(written.len() - end, native.len() - native_end);
        // Every mask the original uses on a profile save also passes.
        for mask in [1, 0x2000, 0x400] {
            original_walk(&written, mask).unwrap();
        }
        let old = legacy_save(&base_records(), 1);
        assert_eq!(original_walk(&old, u32::MAX), Err(LEGACY_TAG));
        // The profile list asks for masks (metadata, mode) that share no bit
        // with the old tag, so old saves listed fine and failed only on load.
        for mask in [1, 0x2000, 0x400] {
            original_walk(&old, mask).unwrap();
        }
    }
    #[test]
    fn supported_runtime_versions_require_exact_records() {
        for version in 1..=6 {
            let mut records: std::collections::BTreeMap<u32, &[u8]> =
                (1..=13).map(|tag| (tag, &[][..])).collect();
            if version == 2 {
                records.insert(15, &[]);
            }
            if version >= 3 {
                records.insert(16, &[]);
            }
            if version >= 4 {
                records.insert(17, &[]);
            }
            if version >= 5 {
                records.insert(18, &[]);
            }
            let mut extension = Extension { version, records };
            extension.validate_runtime_section_set().unwrap();
            if version >= 3 {
                extension.records.insert(14, &[]);
                extension.validate_runtime_section_set().unwrap();
                extension.records.insert(15, &[]);
                assert!(extension.validate_runtime_section_set().is_err());
                extension.records.remove(&15);
            }
            if version >= 5 {
                extension.records.remove(&18);
                assert!(extension.validate_runtime_section_set().is_err());
                extension.records.insert(18, &[]);
            }
            extension.records.insert(19, &[]);
            assert!(extension.validate_runtime_section_set().is_err());
            extension.records.remove(&19);
            extension.records.remove(&7);
            assert!(extension.validate_runtime_section_set().is_err());
        }
    }
}

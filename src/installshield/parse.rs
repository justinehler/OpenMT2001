use super::*;

const HEADER_LIMIT: u64 = 16 << 20;
const COUNT_LIMIT: usize = 32768;

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn slice(&self, at: usize, len: usize) -> io::Result<&'a [u8]> {
        self.0
            .get(
                at..at
                    .checked_add(len)
                    .ok_or_else(|| invalid("offset overflow"))?,
            )
            .ok_or_else(|| invalid("header offset out of bounds"))
    }
    fn u16(&self, at: usize) -> io::Result<u16> {
        let b = self.slice(at, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&self, at: usize) -> io::Result<u32> {
        let b = self.slice(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&self, at: usize) -> io::Result<u64> {
        Ok(u64::from(self.u32(at)?) | (u64::from(self.u32(at + 4)?) << 32))
    }
    fn string(&self, at: usize, unicode: bool, budget: &mut usize) -> io::Result<String> {
        let available = self
            .0
            .get(at..)
            .ok_or_else(|| invalid("string offset out of bounds"))?;
        let value = if unicode {
            let mut words = Vec::new();
            let mut ended = false;
            for pair in available[..available.len().min(4096)].as_chunks::<2>().0 {
                let word = u16::from_le_bytes(*pair);
                if word == 0 {
                    ended = true;
                    break;
                }
                words.push(word);
            }
            if !ended {
                return Err(invalid("unterminated or oversized string"));
            }
            String::from_utf16(&words).map_err(|_| invalid("invalid UTF-16 name"))?
        } else {
            let end = available
                .iter()
                .take(4096)
                .position(|b| *b == 0)
                .ok_or_else(|| invalid("unterminated or oversized string"))?;
            // IS6 stores bytes in the installer's codepage. ASCII and UTF-8
            // names are lossless; unknown codepages fail rather than aliasing.
            std::str::from_utf8(&available[..end])
                .map_err(|_| invalid("unsupported name encoding"))?
                .to_owned()
        };
        *budget = budget
            .checked_sub(value.len())
            .ok_or_else(|| invalid("decoded name budget exceeded"))?;
        Ok(value)
    }
}

pub(super) fn common(bytes: &[u8]) -> io::Result<u32> {
    let b = Bytes(bytes);
    if b.u32(0)? != 0x28635349 {
        return Err(invalid("not an InstallShield cabinet"));
    }
    let raw = b.u32(4)?;
    let version = match raw >> 24 {
        1 => (raw >> 12) & 15,
        2 | 4 => (raw & 0xffff) / 100,
        _ => return Err(invalid("unsupported InstallShield version")),
    };
    if !(6..=17).contains(&version) {
        return Err(invalid(
            "only InstallShield 6–17 chunked cabinets are supported",
        ));
    }
    Ok(version)
}

fn linked_descriptors(b: &Bytes<'_>, table: usize) -> io::Result<Vec<usize>> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for slot in 0..71 {
        let mut at = b.u32(table + 4 * slot)? as usize;
        while at != 0 {
            if !seen.insert(at) || result.len() >= 4096 {
                return Err(invalid("cyclic or oversized descriptor list"));
            }
            b.slice(at, 12)?;
            result.push(b.u32(at + 4)? as usize);
            at = b.u32(at + 8)? as usize;
        }
    }
    Ok(result)
}

pub(super) fn open<S: Source>(source: S, limits: Limits) -> io::Result<Cabinet<S>> {
    if limits.max_volumes == 0 {
        return Err(invalid("zero volume limit"));
    }
    let mut stream = match source.open("data1.hdr") {
        Ok(stream) => stream,
        Err(e) if e.kind() == io::ErrorKind::NotFound => source.open("data1.cab")?,
        Err(e) => return Err(e),
    };
    let len = stream.seek(SeekFrom::End(0))?;
    if len > HEADER_LIMIT {
        return Err(invalid("cabinet header exceeds metadata limit"));
    }
    stream.seek(SeekFrom::Start(0))?;
    let mut data = vec![0; len as usize];
    stream.read_exact(&mut data)?;
    drop(stream);
    let version = common(&data)?;
    let b = Bytes(&data);
    let base = b.u32(12)? as usize;
    let descriptor = Bytes(b.slice(base, b.u32(16)? as usize)?);
    descriptor.slice(0, 0x276)?;
    let table_offset = descriptor.u32(12)? as usize;
    let table_size = descriptor.u32(20)? as usize;
    if table_size != descriptor.u32(24)? as usize {
        return Err(invalid("inconsistent file table sizes"));
    }
    let table = Bytes(
        b.slice(
            base.checked_add(table_offset)
                .ok_or_else(|| invalid("table offset overflow"))?,
            table_size,
        )?,
    );
    let dirs = descriptor.u32(28)? as usize;
    let count = descriptor.u32(40)? as usize;
    if dirs > COUNT_LIMIT || count > COUNT_LIMIT {
        return Err(invalid("metadata count limit exceeded"));
    }
    table.slice(0, dirs * 4)?;
    let records = descriptor.u32(44)? as usize;
    table.slice(records, count * 0x57)?;
    let unicode = version >= 17;
    let mut budget = 32 << 20;
    let mut directories = Vec::new();
    for i in 0..dirs {
        directories.push(table.string(table.u32(i * 4)? as usize, unicode, &mut budget)?);
    }
    let mut files = Vec::new();
    for i in 0..count {
        let at = records + i * 0x57;
        let flags = table.u16(at)?;
        let name_at = table.u32(at + 58)? as usize;
        let offset = table.u64(at + 18)?;
        let named = flags & 8 == 0 && name_at != 0;
        let valid = named && offset != 0;
        let external = named && offset == 0;
        let name = if name_at == 0 {
            String::new()
        } else {
            table.string(name_at, unicode, &mut budget)?
        };
        if named {
            safe_leaf(&name)?;
        }
        let dir = table.u16(at + 62)? as usize;
        let stored_directory = directories
            .get(dir)
            .ok_or_else(|| invalid("directory index out of bounds"))?;
        let directory = if named {
            directory(stored_directory)?
        } else {
            String::new()
        };
        budget = budget
            .checked_sub(directory.len())
            .ok_or_else(|| invalid("decoded name budget exceeded"))?;
        let expanded_bytes = table.u64(at + 2)?;
        let stored_bytes = table.u64(at + 10)?;
        let volume = table.u16(at + 85)?;
        if valid
            && (expanded_bytes > limits.max_file_bytes
                || volume == 0
                || volume > limits.max_volumes)
        {
            return Err(invalid("file exceeds extraction limits"));
        }
        if valid && flags & !15 != 0 {
            return Err(invalid("unsupported file flags"));
        }
        if valid && flags & 4 == 0 && expanded_bytes != stored_bytes {
            return Err(invalid("stored size mismatch"));
        }
        let mut md5 = [0; 16];
        md5.copy_from_slice(table.slice(at + 26, 16)?);
        let link = table.slice(at + 84, 1)?[0];
        if link > 3 {
            return Err(invalid("unsupported file link flags"));
        }
        let previous = if link & 1 != 0 {
            Some(table.u32(at + 76)? as usize)
        } else {
            None
        };
        if previous.is_some_and(|p| p >= count) {
            return Err(invalid("file link out of bounds"));
        }
        files.push(File {
            index: i,
            name,
            directory,
            expanded_bytes,
            stored_bytes,
            md5,
            compressed: flags & 4 != 0,
            obfuscated: flags & 2 != 0,
            valid,
            external,
            flags,
            offset,
            volume,
            previous,
        });
    }
    // Validate/flatten alias chains in linear time; recursion and repeated
    // full-chain walks would let hostile metadata exhaust stack or CPU.
    let mut states = vec![0u8; files.len()];
    for index in 0..files.len() {
        let mut chain = Vec::new();
        let mut current = index;
        while states[current] != 2 {
            if states[current] == 1 {
                return Err(invalid("cyclic file link"));
            }
            states[current] = 1;
            chain.push(current);
            let Some(previous) = files[current].previous else {
                break;
            };
            if !files[previous].valid
                || files[previous].expanded_bytes != files[current].expanded_bytes
                || files[previous].md5 != files[current].md5
            {
                return Err(invalid("inconsistent file link"));
            }
            current = previous;
        }
        let resolved = files[current].previous.unwrap_or(current);
        for member in chain {
            states[member] = 2;
            if member != resolved {
                files[member].previous = Some(resolved);
            }
        }
    }
    let mut groups = Vec::new();
    let mut names = HashSet::new();
    for at in linked_descriptors(&descriptor, 0x3e)? {
        let name = descriptor.string(descriptor.u32(at)? as usize, unicode, &mut budget)?;
        if !names.insert(name.clone()) {
            return Err(invalid("duplicate file group"));
        }
        let first = descriptor.u32(at + 22)? as usize;
        let last = descriptor.u32(at + 26)? as usize;
        if first > last || last >= count {
            return Err(invalid("group file range out of bounds"));
        }
        let expanded_bytes =
            files[first..=last]
                .iter()
                .filter(|f| f.valid)
                .try_fold(0u64, |n, f| {
                    n.checked_add(f.expanded_bytes)
                        .ok_or_else(|| invalid("group size overflow"))
                })?;
        groups.push(FileGroup {
            name,
            files: first..=last,
            expanded_bytes,
        });
    }
    let mut components = Vec::new();
    let mut names = HashSet::new();
    for at in linked_descriptors(&descriptor, 0x15a)? {
        let name = descriptor.string(descriptor.u32(at)? as usize, unicode, &mut budget)?;
        if !names.insert(name.clone()) {
            return Err(invalid("duplicate component"));
        }
        let n = descriptor.u16(at + 0x6f)? as usize;
        if n > 4096 {
            return Err(invalid("component group count limit exceeded"));
        }
        let table = descriptor.u32(at + 0x71)? as usize;
        descriptor.slice(table, n * 4)?;
        let mut file_groups = Vec::new();
        for i in 0..n {
            let name = descriptor.string(
                descriptor.u32(table + i * 4)? as usize,
                unicode,
                &mut budget,
            )?;
            if !groups.iter().any(|g| g.name == name) {
                return Err(invalid("component refers to unknown group"));
            }
            file_groups.push(name);
        }
        components.push(Component { name, file_groups });
    }
    Ok(Cabinet {
        source,
        version,
        limits,
        files,
        groups,
        components,
    })
}

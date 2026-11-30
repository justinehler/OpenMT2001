use super::*;

const MAX_MEMBERS: usize = 4096;
const MAX_FOLDERS: usize = 64;
const MAX_BLOCKS: usize = 16384;
const MAX_METADATA: usize = 4 << 20;

struct Folder {
    start: usize,
    end: usize,
    expanded: u64,
}
struct Member {
    stored_name: String,
    path: String,
    bytes: u64,
}

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn slice(&self, offset: usize, length: usize) -> io::Result<&'a [u8]> {
        self.0
            .get(
                offset
                    ..offset
                        .checked_add(length)
                        .ok_or_else(|| invalid("CAB offset overflow"))?,
            )
            .ok_or_else(|| invalid("truncated or out-of-bounds Microsoft CAB"))
    }
    fn u16(&self, offset: usize) -> io::Result<u16> {
        let b = self.slice(offset, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&self, offset: usize) -> io::Result<u32> {
        let b = self.slice(offset, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

pub(super) fn read(bytes: &[u8], limits: Limits) -> io::Result<HashMap<String, Vec<u8>>> {
    // Search structural CAB headers rather than assuming a launcher size, PE
    // section offset, package hash, or patch version. Launcher code can contain
    // the four-byte magic as an ordinary literal; that alone is not a CAB.
    let mut found = None;
    let mut candidates = 0;
    let mut damaged = None;
    for (offset, magic) in bytes.windows(4).enumerate() {
        if magic != b"MSCF" {
            continue;
        }
        candidates += 1;
        if candidates > 64 {
            return Err(invalid("too many embedded CAB candidates"));
        }
        let candidate = Bytes(&bytes[offset..]);
        if candidate.slice(0, 36).is_err()
            || candidate.u32(4)? != 0
            || candidate.u32(12)? != 0
            || candidate.u32(20)? != 0
            || candidate.slice(24, 2)? != [3, 1]
        {
            continue;
        }
        let validated = (|| {
            let cabinet = candidate.slice(0, candidate.u32(8)? as usize)?;
            Ok::<_, io::Error>((cabinet, validate(cabinet, limits)?))
        })();
        match validated {
            Ok(cabinet) => {
                if found.is_some() {
                    return Err(invalid(
                        "ambiguous patch: multiple embedded Microsoft cabinets",
                    ));
                }
                found = Some(cabinet);
            }
            Err(error) => damaged = Some(error),
        }
    }
    let (bytes, members) = found.ok_or_else(|| {
        damaged.map_or_else(
            || invalid("unknown patch: no supported embedded Microsoft CAB"),
            |error| context("damaged or unsupported patch Microsoft CAB", error),
        )
    })?;
    let mut cabinet = cab::Cabinet::new(Cursor::new(bytes))
        .map_err(|e| context("invalid patch Microsoft CAB", e))?;
    let mut objects = HashMap::new();
    let mut object_directory = None;
    for member in members {
        let (directory, leaf) = member
            .path
            .rsplit_once('/')
            .unwrap_or(("", member.path.as_str()));
        let leaf = leaf.to_ascii_lowercase();
        let inner = leaf == "data1.hdr"
            || leaf
                .strip_prefix("data")
                .and_then(|s| s.strip_suffix(".cab"))
                .is_some_and(|n| {
                    !n.is_empty()
                        && n.bytes().all(|b| b.is_ascii_digit())
                        && n.parse::<u16>().is_ok_and(|number| {
                            number > 0
                                && number <= limits.inner.max_volumes
                                && n == number.to_string()
                        })
                });
        if inner {
            let directory = directory.to_ascii_lowercase();
            if object_directory.as_ref().is_some_and(|d| *d != directory) {
                return Err(invalid(
                    "ambiguous patch: inner cabinets occur in multiple directories",
                ));
            }
            object_directory = Some(directory);
            if objects.contains_key(&leaf) {
                return Err(invalid("duplicate inner cabinet object"));
            }
        }
        // Decode every member, even skipped support files, to validate checksums
        // and detect corrupt MSZip blocks. Nothing is written to the filesystem.
        let mut reader = cabinet
            .read_file(&member.stored_name)
            .map_err(|e| context("damaged patch Microsoft CAB member", e))?;
        if inner {
            let mut data = Vec::new();
            reader
                .by_ref()
                .take(member.bytes + 1)
                .read_to_end(&mut data)
                .map_err(|e| context("damaged patch Microsoft CAB data", e))?;
            if data.len() as u64 != member.bytes {
                return Err(invalid("truncated inner cabinet object"));
            }
            objects.insert(leaf, data);
        } else {
            let copied = io::copy(&mut reader, &mut io::sink())
                .map_err(|e| context("damaged patch Microsoft CAB data", e))?;
            if copied != member.bytes {
                return Err(invalid("truncated patch support member"));
            }
        }
    }
    if !objects.contains_key("data1.cab") {
        return Err(invalid("unknown patch: no inner data1.cab"));
    }
    Ok(objects)
}

fn validate(bytes: &[u8], limits: Limits) -> io::Result<Vec<Member>> {
    let b = Bytes(bytes);
    let file_offset = b.u32(16)? as usize;
    let folders = b.u16(26)? as usize;
    let files = b.u16(28)? as usize;
    let flags = b.u16(30)?;
    if folders == 0 || folders > MAX_FOLDERS || files == 0 || files > MAX_MEMBERS {
        return Err(invalid("Microsoft CAB metadata count limit exceeded"));
    }
    // Multi-cabinet MS CAB sets are not these self-contained patch packages.
    if flags & !4 != 0 || b.u16(34)? != 0 {
        return Err(invalid("unsupported split or flagged Microsoft CAB"));
    }
    let (mut at, folder_reserved, data_reserved) = if flags == 4 {
        (
            40 + b.u16(36)? as usize,
            b.slice(38, 1)?[0] as usize,
            b.slice(39, 1)?[0] as usize,
        )
    } else {
        (36, 0, 0)
    };
    if file_offset > MAX_METADATA || at + folders * (8 + folder_reserved) > file_offset {
        return Err(invalid(
            "Microsoft CAB file table overlaps header or exceeds metadata limit",
        ));
    }
    let mut folder_data = Vec::new();
    let mut expanded = 0u64;
    let mut block_count = 0;
    for _ in 0..folders {
        let start = b.u32(at)? as usize;
        let blocks = b.u16(at + 4)? as usize;
        let compression = b.u16(at + 6)?;
        if !matches!(compression, 0 | 1) || blocks == 0 {
            return Err(invalid(
                "only nonempty stored or MSZip CAB folders are supported",
            ));
        }
        block_count += blocks;
        if block_count > MAX_BLOCKS {
            return Err(invalid("Microsoft CAB block limit exceeded"));
        }
        let mut end = start;
        let mut folder_bytes = 0;
        for _ in 0..blocks {
            b.slice(end, 8 + data_reserved)?;
            let stored = b.u16(end + 4)? as usize;
            let size = b.u16(end + 6)? as usize;
            if size == 0
                || size > 32768
                || stored == 0
                || stored > 38912
                || (compression == 0 && size != stored)
            {
                return Err(invalid("invalid Microsoft CAB data block size"));
            }
            let data = b.slice(end + 8 + data_reserved, stored)?;
            if compression == 1 && !data.starts_with(b"CK") {
                return Err(invalid("invalid MSZip data block signature"));
            }
            end += 8 + data_reserved + stored;
            folder_bytes += size as u64;
        }
        expanded += folder_bytes;
        if expanded > limits.max_outer_bytes {
            return Err(invalid("expanded Microsoft CAB exceeds size limit"));
        }
        folder_data.push(Folder {
            start,
            end,
            expanded: folder_bytes,
        });
        at += 8 + folder_reserved;
    }
    at = file_offset;
    let mut members = Vec::new();
    let mut paths = HashSet::new();
    let mut member_bytes = 0;
    let mut decode_work = 0u64;
    for _ in 0..files {
        let size = u64::from(b.u32(at)?);
        let offset = u64::from(b.u32(at + 4)?);
        let folder = folder_data
            .get(b.u16(at + 8)? as usize)
            .ok_or_else(|| invalid("invalid Microsoft CAB member folder"))?;
        if offset > folder.expanded || size > folder.expanded - offset {
            return Err(invalid("Microsoft CAB member outside expanded folder"));
        }
        decode_work += offset + size;
        if decode_work > 1 << 30 {
            return Err(invalid("Microsoft CAB decompression work limit exceeded"));
        }
        member_bytes += size;
        // Cap repeated/overlapping member expansions independently of folders.
        if member_bytes > limits.max_outer_bytes {
            return Err(invalid("Microsoft CAB members exceed size limit"));
        }
        let tail = bytes
            .get(at + 16..)
            .ok_or_else(|| invalid("truncated Microsoft CAB member"))?;
        let len = tail
            .iter()
            .take(1024)
            .position(|byte| *byte == 0)
            .ok_or_else(|| invalid("unterminated or oversized Microsoft CAB name"))?;
        let name = std::str::from_utf8(&tail[..len])
            .map_err(|_| invalid("unsupported Microsoft CAB name encoding"))?;
        // These packages use a single leading backslash as an archive root
        // marker. Strip that marker only; directory validation rejects UNC,
        // absolute, drive, traversal, reserved and empty path components.
        let path = installshield::directory(name.strip_prefix('\\').unwrap_or(name))?;
        if path.is_empty() || !paths.insert(path.to_lowercase()) {
            return Err(invalid("empty or duplicate Microsoft CAB member name"));
        }
        members.push(Member {
            stored_name: name.to_owned(),
            path,
            bytes: size,
        });
        at += 16 + len + 1;
        if at > MAX_METADATA {
            return Err(invalid("Microsoft CAB metadata limit exceeded"));
        }
    }
    let mut ranges: Vec<_> = folder_data.iter().map(|f| (f.start, f.end)).collect();
    ranges.sort_unstable();
    let mut previous = at;
    for (start, end) in ranges {
        if start < previous {
            return Err(invalid("overlapping Microsoft CAB metadata or data"));
        }
        previous = end;
    }
    Ok(members)
}

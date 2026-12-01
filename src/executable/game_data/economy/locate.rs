//! Bounded instruction/data grammars, not copied instruction windows or value
//! signatures. Operands supply data locations; their values never select a build.
use super::*;

const ANY: (u8, u8) = (0, 0);

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
fn shape(bytes: &[u8], at: usize, instruction: &[(u8, u8)]) -> bool {
    bytes
        .get(at..at + instruction.len())
        .is_some_and(|input| input.iter().zip(instruction).all(|(b, (v, m))| b & m == *v))
}
fn put(map: &mut BTreeMap<u32, Result<u32, Absence>>, key: u32, value: u32) {
    match map.get(&key) {
        None => {
            map.insert(key, Ok(value));
        }
        Some(Ok(previous)) if *previous == value => {}
        _ => {
            map.insert(key, Err(Absence::Ambiguous));
        }
    }
}
fn readable(raw: &RawPe<'_>, at: u32, len: usize) -> bool {
    raw.at(UserVa(at), len).is_ok()
        && raw.sections().iter().any(|section| {
            let begin = u64::from(raw.base().0) + u64::from(section.rva);
            section.characteristics & 0x2000_0000 == 0
                && u64::from(at) >= begin
                && u64::from(at) + len as u64 <= begin + section.raw.len as u64
        })
        && !raw.relocations().iter().any(|r| {
            u64::from(r.address.0) < u64::from(at) + len as u64
                && u64::from(at) < u64::from(r.address.0) + 4
        })
}

pub(super) fn discover(raw: &RawPe<'_>) -> BTreeMap<u32, Result<u32, Absence>> {
    let mut map = BTreeMap::new();
    // Bound both scan cost and candidate storage for malformed input.
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len));
    if total.is_none_or(|n| n > 64 * 1024 * 1024) {
        return map;
    }
    for section in raw.sections() {
        let Ok(bytes) = raw.file_at(section.raw) else {
            continue;
        };
        let Some(start) = raw.base().0.checked_add(section.rva) else {
            continue;
        };
        if section.characteristics & 0x2000_0000 == 0 {
            building_defaults(raw, bytes, start, &mut map);
            // A complete row-ordinal catalogue also supports data-only copies.
            for at in (0..bytes.len().saturating_sub(45 * 116 - 1)).step_by(4) {
                let table = &bytes[at..at + 45 * 116];
                if word(table, 0) == Some(0)
                    && word(table, 116) == Some(1)
                    && table
                        .as_chunks::<116>()
                        .0
                        .iter()
                        .enumerate()
                        .all(|(i, row)| word(row, 0) == Some(i as u32))
                {
                    put(&mut map, 0x53a960, start + at as u32);
                }
            }
            continue;
        }
        if section.characteristics & 0x8000_0000 != 0 {
            continue;
        }
        // 4634c0: four BusinessInfo fields copied by the allocator. Their
        // widths, row-relative offsets and common index register identify the table.
        let mut loads = Vec::new();
        for at in 0..bytes.len().saturating_sub(5) {
            if matches!(bytes[at], 0x8a | 0x8b)
                && bytes[at + 1] & 0xc0 == 0x80
                && bytes[at + 1] & 7 != 4
                && let Some(address) = word(bytes, at + 2)
            {
                loads.push((at, bytes[at], bytes[at + 1] & 7, address));
            }
        }
        for row in loads.windows(4) {
            let [a, b, c, d] = row else {
                continue;
            };
            if a.1 == 0x8b
                && b.1 == 0x8a
                && c.1 == 0x8a
                && d.1 == 0x8b
                && a.2 == b.2
                && a.2 == c.2
                && a.2 == d.2
                && b.3 == a.3.wrapping_add(0x50)
                && c.3 == b.3.wrapping_add(1)
                && d.3 == a.3.wrapping_add(0x64)
                && d.0 - a.0 < 64
                && let Some(base) = a.3.checked_sub(0x0c)
                && readable(raw, base, 45 * 116)
            {
                put(&mut map, 0x53a960, base);
            }
        }
        // 47a540: terminated string scan followed by two fixed-width copies to
        // adjacent fields. Immediates are locations/counts, never game values.
        for at in 0..bytes.len().saturating_sub(73) {
            if bytes[at] != 0xbf {
                continue;
            }
            if !shape(bytes, at + 5, &[(0x83, 255), (0xc8, 0xf8), ANY])
                || !shape(bytes, at + 8, &[(0x33, 255), (0xc0, 0xc0)])
                || !shape(bytes, at + 10, &[(0xf2, 255), (0xae, 255)])
            {
                continue;
            }
            let first = at + 34;
            let second = at + 52;
            let copy = |start| {
                shape(
                    bytes,
                    start,
                    &[(0x8d, 255), (0xb8, 0xf8), ANY, ANY, ANY, ANY],
                ) && bytes.get(start + 6) == Some(&0xb9)
                    && word(bytes, start + 7) == Some(66)
                    && bytes.get(start + 11) == Some(&0xbe)
                    && shape(bytes, start + 16, &[(0xf3, 255), (0xa5, 255)])
            };
            if !copy(first)
                || !copy(second)
                || word(bytes, first + 2) != Some(0x104)
                || word(bytes, second + 2) != Some(0x20c)
            {
                continue;
            }
            let (Some(name), Some(strategy), Some(finance)) = (
                word(bytes, at + 1),
                word(bytes, first + 12),
                word(bytes, second + 12),
            ) else {
                continue;
            };
            if readable(raw, name, 260)
                && readable(raw, strategy, 264)
                && readable(raw, finance, 264)
            {
                for (key, value) in [(0x53edb8, name), (0x53fa18, strategy), (0x540570, finance)] {
                    put(&mut map, key, value);
                }
            }
        }
    }
    map
}
fn valid_building_defaults(raw: &RawPe<'_>, address: u32) -> bool {
    let Ok(bytes) = raw.at(UserVa(address), 3 * 46) else {
        return false;
    };
    let rows = bytes.as_chunks::<46>().0;
    rows.iter().all(|r| {
        let Some(end) = r[..32].iter().position(|b| *b == 0) else {
            return false;
        };
        end > 0
            && r[..end]
                .iter()
                .all(|b| b.is_ascii_alphabetic() || *b == b'_')
            && r[end..32].iter().all(|b| *b == 0)
    }) && rows[0][..32] != rows[1][..32]
        && rows[0][..32] != rows[2][..32]
        && rows[1][..32] != rows[2][..32]
}
fn building_defaults(
    raw: &RawPe<'_>,
    bytes: &[u8],
    start: u32,
    map: &mut BTreeMap<u32, Result<u32, Absence>>,
) {
    for at in 0..bytes.len().saturating_sub(3 * 46 - 1) {
        if (at == 0 || bytes[at - 1] == 0)
            && bytes[at].is_ascii_alphabetic()
            && let Some(address) = start.checked_add(at as u32)
            && valid_building_defaults(raw, address)
        {
            put(map, 0x5365d0, address);
        }
    }
}

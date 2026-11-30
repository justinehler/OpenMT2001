//! Registration roles and bounded source names; loader operands stay source-side.
use super::*;
use crate::executable::instruction_shape::matches;
struct Record {
    at: usize,
    end: usize,
    target: u32,
    path: String,
}
fn path(raw: &RawPe<'_>, address: u32) -> Option<String> {
    let offset = raw.file_offset(UserVa(address), 1).ok()?.0;
    let section = raw.sections().iter().find(|s| {
        s.characteristics & 0x2000_0000 == 0
            && offset >= s.raw.offset.0
            && offset < s.raw.offset.0 + s.raw.len
    })?;
    let len = 260.min(section.raw.offset.0 + section.raw.len - offset);
    let bytes = raw
        .file_at(SourceSpan {
            offset: FileOffset(offset),
            len,
        })
        .ok()?;
    let end = bytes.iter().position(|b| *b == 0)?;
    let bytes = &bytes[..end];
    if bytes.is_empty()
        || !bytes.iter().all(|b| (b' '..=b'~').contains(b))
        || !bytes.contains(&b'.')
        || !bytes.iter().any(|b| matches!(*b, b'/' | b'\\'))
    {
        return None;
    }
    String::from_utf8(bytes.to_vec()).ok()
}
fn mutable_handle(raw: &RawPe<'_>, address: u32) -> bool {
    raw.sections().iter().any(|s| {
        let start = u64::from(raw.base().0) + u64::from(s.rva);
        s.characteristics & 0x8000_0000 != 0
            && s.characteristics & 0x2000_0000 == 0
            && u64::from(address) >= start
            && u64::from(address) + 16 <= start + s.mapped_len()
    })
}
fn record(raw: &RawPe<'_>, bytes: &[u8], at: usize, start: u32) -> Option<Record> {
    let flag = if matches(bytes, at, 0x50, 0xf8, None, 1) {
        1
    } else if matches(bytes, at, 0x6a, 0xff, None, 2) {
        2
    } else {
        return None;
    };
    let handle = at + flag;
    let name = handle + 5;
    if !matches(bytes, handle, 0x68, 0xff, None, 5) || !matches(bytes, name, 0x68, 0xff, None, 5) {
        return None;
    }
    if !mutable_handle(raw, word(&bytes[handle + 1..])) {
        return None;
    }
    let path = path(raw, word(&bytes[name + 1..]))?;
    let mut call = name + 5;
    // Optional initializer store between the path operand and the call. Match
    // the instruction form only, wildcarding register, SIB and all operands.
    if matches(bytes, call, 0x89, 0xff, Some((0xc7, 0x44)), 4) {
        call += 4;
    } else if matches(bytes, call, 0xc7, 0xff, Some((0xf8, 0x80)), 10) {
        call += 10;
    }
    if !matches(bytes, call, 0xe8, 0xff, None, 5) {
        return None;
    }
    let target = start
        .wrapping_add(call as u32)
        .wrapping_add(5)
        .wrapping_add(word(&bytes[call + 1..]));
    Some(Record {
        at,
        end: call + 5,
        target,
        path,
    })
}
fn registration(
    raw: &RawPe<'_>,
    bytes: &[u8],
    at: usize,
    rows: &[Record],
) -> Option<PanelResources> {
    // 4bd550: three preload operands recur in the display-selection branches,
    // then cursor and billboard registrations precede the ordered mesh calls.
    let mut paths = Vec::new();
    for i in at.saturating_sub(512)..at {
        if matches(bytes, i, 0x68, 0xff, None, 5)
            && let Some(p) = path(raw, word(&bytes[i + 1..]))
        {
            paths.push(p);
        }
    }
    if paths.len() < 8 {
        return None;
    }
    let paths = &paths[paths.len() - 8..];
    if paths[..3] != paths[3..6] || paths.iter().collect::<BTreeSet<_>>().len() != 5 {
        return None;
    }
    Some(PanelResources {
        cursor: paths[6].clone(),
        billboards: paths[7].clone(),
        meshes: rows.iter().map(|r| r.path.clone()).collect(),
    })
}
fn returns(bytes: &[u8], mut at: usize, end: usize) -> bool {
    // Decode only stack cleanup and pops from the preceding call boundary.
    // A RET in an immediate cannot terminate a family.
    while at < end {
        if matches(bytes, at, 0xc3, 0xff, None, 1) || matches(bytes, at, 0xc2, 0xff, None, 3) {
            return true;
        }
        if matches(bytes, at, 0x83, 0xff, Some((0xff, 0xc4)), 3) {
            at += 3;
        } else if matches(bytes, at, 0x81, 0xff, Some((0xff, 0xc4)), 6) {
            at += 6;
        } else if matches(bytes, at, 0x58, 0xf8, None, 1) {
            at += 1;
        } else {
            return false;
        }
    }
    false
}
fn discover(raw: &RawPe<'_>) -> Result<PanelResources, Absence> {
    if raw.file_bytes().len() > 64 * 1024 * 1024 {
        return Err(Absence::Malformed);
    }
    let mut panel_result = Err(Absence::Missing);
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        let start = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or(Absence::Malformed)?;
        let records: Vec<_> = (0..bytes.len())
            .filter_map(|at| record(raw, bytes, at, start))
            .take(8193)
            .collect();
        if records.len() > 8192 {
            return Err(Absence::Malformed);
        }
        let mut i = 0;
        while i < records.len() {
            let first = i;
            i += 1;
            while i < records.len()
                && records[i].target == records[i - 1].target
                && records[i].at - records[i - 1].at <= 64
                && !returns(bytes, records[i - 1].end, records[i].at)
            {
                i += 1;
            }
            if (44..=46).contains(&(i - first))
                && let Some(value) = registration(raw, bytes, records[first].at, &records[first..i])
            {
                panel_result = if panel_result.is_ok() || panel_result == Err(Absence::Ambiguous) {
                    Err(Absence::Ambiguous)
                } else {
                    Ok(value)
                };
            }
        }
    }
    panel_result
}
pub(super) fn extract(raw: &RawPe<'_>, b: &mut StoreBuilder) -> Result<(), String> {
    add(b, PANEL_RESOURCES, "Panel resources", discover(raw))
}

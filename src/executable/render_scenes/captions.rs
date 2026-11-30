//! Hover captions that the caption formatter embeds as strings, located through
//! its switch on the picked object's kind.
use super::*;
use crate::game_data::interface::{DESCRIPTOR_CAPTIONS, DescriptorCaptions};

/// Cases of the switch; the first one is kind one.
const CASES: usize = 12;
/// Longest caption accepted, with its terminator.
const LIMIT: u32 = 64;

/// The address of the jump table of a switch on a stored kind.
fn switch(c: &[u8]) -> Option<u32> {
    // mov kind, word [object + field]; dec kind; cmp kind, 11; ja default;
    // jmp [kind * 4 + table]
    (c.first() == Some(&0x66)
        && matches(c, 1, 0x8b, 0xff, Some((0xc0, 0x40)), 3)
        && matches(c, 4, 0x48, 0xf8, None, 1)
        && matches(c, 5, 0x83, 0xff, Some((0xf8, 0xf8)), 3)
        && c.get(7) == Some(&(CASES as u8 - 1))
        && matches(c, 8, 0x0f, 0xff, Some((0xff, 0x87)), 6)
        && matches(c, 14, 0xff, 0xff, Some((0xff, 0x24)), 7)
        && c[16] & 0xc7 == 0x85)
        .then(|| word(c, 17))
        .flatten()
}

/// A case that only passes one string to the formatter: the string's address
/// and the formatter's.
fn literal_case(raw: &RawPe<'_>, at: u32) -> Option<(u32, u32)> {
    let c = raw.at(UserVa(at), 14).ok()?;
    // push string; push caption; call formatter; add esp, 8
    (matches(c, 0, 0x68, 0xff, None, 5)
        && matches(c, 5, 0x50, 0xf8, None, 1)
        && matches(c, 6, 0xe8, 0xff, None, 5)
        && matches(c, 11, 0x83, 0xff, Some((0xff, 0xc4)), 3)
        && c[13] == 8)
        .then(|| {
            let target = word(c, 7)?.wrapping_add(at).wrapping_add(11);
            Some((word(c, 1)?, target))
        })
        .flatten()
}

/// A terminated string with no control bytes or format directives.
fn text(raw: &RawPe<'_>, at: u32) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    for offset in 0..LIMIT {
        let byte = raw.at(UserVa(at.checked_add(offset)?), 1).ok()?[0];
        match byte {
            0 => return (!text.is_empty()).then_some(text),
            0..32 | b'%' => return None,
            _ => text.push(byte),
        }
    }
    None
}

/// The captions behind one switch, when every captioned kind is a literal case
/// of the same formatter.
fn captions(raw: &RawPe<'_>, table: u32) -> Option<[Vec<u8>; 5]> {
    let targets = raw.at(UserVa(table), CASES * 4).ok()?;
    let mut formatters = BTreeSet::new();
    let mut rows: [Vec<u8>; 5] = Default::default();
    for (row, kind) in rows.iter_mut().zip(DescriptorCaptions::KINDS) {
        let target = word(targets, (usize::from(kind) - 1) * 4)?;
        let (string, formatter) = literal_case(raw, target)?;
        formatters.insert(formatter);
        *row = text(raw, string)?;
    }
    (formatters.len() == 1).then_some(rows)
}

fn locate(raw: &RawPe<'_>) -> Result<DescriptorCaptions, Absence> {
    let mut found = BTreeSet::new();
    let mut total = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        total = total
            .checked_add(section.raw.len)
            .ok_or(Absence::Malformed)?;
        if total > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        found.extend(
            (0..code.len())
                .filter_map(|at| switch(&code[at..]))
                .filter_map(|table| captions(raw, table)),
        );
    }
    if found.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let rows = found.into_iter().next().ok_or(Absence::Missing)?;
    Ok(DescriptorCaptions { rows })
}

pub(super) fn register(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        DESCRIPTOR_CAPTIONS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Scene hover captions")],
        vec![],
    )?;
    match locate(raw) {
        Ok(value) => builder.insert(DESCRIPTOR_CAPTIONS, value, false)?,
        Err(reason) => builder.unavailable(DESCRIPTOR_CAPTIONS, reason)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests;

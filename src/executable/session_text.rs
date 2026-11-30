//! Names the session and result screens pass to the script and text systems:
//! the era introduction events (4806b0) and the end credits (4b1bc0). Both are
//! located by the shape of the instructions that push them, never by a name,
//! a delay, a heading row or a native address of one version.
use super::{raw_pe::RawPe, schema::UserVa, text::TextKey};
use crate::{
    game_data::{
        Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder,
        credits::{CREDITS, CreditRecord, Credits},
        scripts::{ERA_INTRODUCTIONS, EraIntroductions},
    },
    pe::PeImage,
};

type Byte = Option<u8>;
const ANY: Byte = None;
const fn op(value: u8) -> Byte {
    Some(value)
}
fn shaped(bytes: &[u8], at: usize, pattern: &[Byte]) -> bool {
    bytes.get(at..at + pattern.len()).is_some_and(|code| {
        code.iter()
            .zip(pattern)
            .all(|(byte, expected)| expected.is_none_or(|expected| *byte == expected))
    })
}
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
/// Destination of the relative call or jump whose opcode is at `at`.
fn target(bytes: &[u8], at: usize, address: u32) -> Option<u32> {
    Some(
        address
            .wrapping_add(at as u32 + 5)
            .wrapping_add(word(bytes, at + 1)?),
    )
}
fn code<'a>(raw: &'a RawPe<'_>) -> Result<Vec<(u32, &'a [u8])>, Absence> {
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |n, section| n.checked_add(section.raw.len));
    if total.is_none_or(|total| total > 64 * 1024 * 1024) {
        return Err(Absence::Malformed);
    }
    raw.sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0 && s.characteristics & 0x8000_0000 == 0)
        .map(|section| {
            Ok((
                raw.base().0.wrapping_add(section.rva),
                raw.file_at(section.raw).map_err(|_| Absence::Malformed)?,
            ))
        })
        .collect()
}
/// A terminated string accepted by `accepts`, read no further than its end.
fn text(
    raw: &RawPe<'_>,
    address: u32,
    limit: u32,
    accepts: fn(&u8) -> bool,
) -> Result<Vec<u8>, Absence> {
    let mut bytes = Vec::new();
    for offset in 0..limit {
        let at = address.checked_add(offset).ok_or(Absence::Malformed)?;
        let byte = raw.at(UserVa(at), 1).map_err(|_| Absence::Malformed)?[0];
        if byte == 0 {
            return (!bytes.is_empty())
                .then_some(bytes)
                .ok_or(Absence::Malformed);
        }
        if !accepts(&byte) {
            break;
        }
        bytes.push(byte);
    }
    Err(Absence::Malformed)
}

/// One scheduled introduction: the decade selector for the music call, a
/// guarded skip, then the event name for the script call.
struct Introduction {
    decade: u8,
    name: u32,
    calls: [u32; 2],
}
fn introduction(bytes: &[u8], at: usize, address: u32) -> Option<Introduction> {
    let music = [
        op(0x6a),
        ANY,
        op(0x6a),
        ANY,
        op(0xb9),
        ANY,
        ANY,
        ANY,
        ANY,
        op(0xe8),
    ];
    if !shaped(bytes, at, &music) || !shaped(bytes, at + 14, &[op(0x84), op(0xdb)]) {
        return None;
    }
    // The skip is short or near according to its distance to the shared exit.
    let next = if shaped(bytes, at + 16, &[op(0x74)]) {
        at + 18
    } else if shaped(bytes, at + 16, &[op(0x0f), op(0x84)]) {
        at + 22
    } else {
        return None;
    };
    let mut event = [ANY; 18];
    event[0] = op(0x6a);
    event[2] = op(0x68);
    event[7] = op(0x68);
    event[12] = op(0xb9);
    event[17] = op(0xe8);
    shaped(bytes, next, &event).then_some(())?;
    Some(Introduction {
        decade: bytes[at + 3],
        name: word(bytes, next + 8)?,
        calls: [
            target(bytes, at + 9, address)?,
            target(bytes, next + 17, address)?,
        ],
    })
}
fn era_introductions(raw: &RawPe<'_>) -> Result<EraIntroductions, Absence> {
    let mut found: [Option<u32>; 5] = [None; 5];
    let mut calls = None;
    for (base, bytes) in code(raw)? {
        for at in 0..bytes.len() {
            let Some(site) = introduction(bytes, at, base) else {
                continue;
            };
            let Some(slot) = usize::from(site.decade)
                .checked_sub(1)
                .filter(|slot| *slot < 5)
            else {
                continue;
            };
            if found[slot].replace(site.name).is_some()
                || calls.replace(site.calls).is_some_and(|c| c != site.calls)
            {
                return Err(Absence::Ambiguous);
            }
        }
    }
    let mut names: [String; 5] = Default::default();
    for (name, address) in names.iter_mut().zip(found) {
        let bytes = text(raw, address.ok_or(Absence::Missing)?, 32, |b| {
            b.is_ascii_alphanumeric() || *b == b'_'
        })?;
        *name = String::from_utf8(bytes).map_err(|_| Absence::Malformed)?;
    }
    Ok(EraIntroductions { names })
}

/// The loop that adds one credit record per shuffled programmer name.
const PROGRAMMERS: [Byte; 33] = {
    let mut p = [ANY; 33];
    // mov eax,[esi]; three pushed immediates
    p[0] = op(0x8b);
    p[1] = op(0x06);
    p[2] = op(0x6a);
    p[4] = op(0x6a);
    p[6] = op(0x6a);
    // mov ecx,[eax*4+names]; push, push ecx, push, call
    p[8] = op(0x8b);
    p[9] = op(0x0c);
    p[10] = op(0x85);
    p[15] = op(0x6a);
    p[17] = op(0x51);
    p[18] = op(0x6a);
    p[20] = op(0xe8);
    // add esp; add esi,4; dec edi; jne
    p[25] = op(0x83);
    p[26] = op(0xc4);
    p[28] = op(0x83);
    p[29] = op(0xc6);
    p[30] = op(0x04);
    p[31] = op(0x4f);
    p[32] = op(0x75);
    p
};
const PROGRAMMER_LOOP: usize = PROGRAMMERS.len() + 1;
/// Pushed operands of the credit records that follow `at`, heading first.
fn records(bytes: &[u8], mut at: usize, address: u32, add: u32) -> Vec<[u32; 6]> {
    let mut found = Vec::new();
    let mut pushed = Vec::new();
    while found.len() <= 20 {
        match bytes.get(at) {
            Some(0x6a) if at + 1 < bytes.len() => {
                pushed.push(u32::from(bytes[at + 1]));
                at += 2;
            }
            Some(0x68) => {
                let Some(value) = word(bytes, at + 1) else {
                    break;
                };
                pushed.push(value);
                at += 5;
            }
            Some(0xe8) if target(bytes, at, address) == Some(add) => {
                pushed.reverse();
                let Ok(record) = <[u32; 6]>::try_from(std::mem::take(&mut pushed)) else {
                    break;
                };
                found.push(record);
                at += 5;
            }
            Some(0x83) if bytes.get(at + 1) == Some(&0xc4) => at += 3,
            _ => break,
        }
    }
    found
}
fn credits(image: &PeImage<'_>) -> Result<Credits, Absence> {
    let raw = image.raw();
    let mut found = None;
    for (base, bytes) in code(raw)? {
        for at in 0..bytes.len() {
            if !shaped(bytes, at, &PROGRAMMERS) {
                continue;
            }
            let add = target(bytes, at + 20, base).ok_or(Absence::Malformed)?;
            let table = word(bytes, at + 11).ok_or(Absence::Malformed)?;
            let rest = records(bytes, at + PROGRAMMER_LOOP, base, add);
            // The opening heading is the nearest single-heading record added
            // before the shuffle.
            let opening = (at.saturating_sub(256)..at)
                .rev()
                .find(|&start| {
                    (0..5).all(|n| shaped(bytes, start + n * 2, &[op(0x6a)]))
                        && shaped(bytes, start + 10, &[op(0x68)])
                        && shaped(bytes, start + 15, &[op(0xe8)])
                        && target(bytes, start + 15, base) == Some(add)
                })
                .and_then(|start| word(bytes, start + 11));
            let Some(opening) = opening else {
                continue;
            };
            if found.replace((opening, table, rest)).is_some() {
                return Err(Absence::Ambiguous);
            }
        }
    }
    let (opening, table, rest) = found.ok_or(Absence::Missing)?;
    let name = |address| text(raw, address, 96, |b| (b' '..=b'~').contains(b));
    let heading = |native: u32| {
        let key = image.canonical_text_id(native);
        (key < i32::MAX as u32)
            .then_some(TextKey(key))
            .ok_or(Absence::Malformed)
    };
    let mut programmers: [Vec<u8>; 11] = Default::default();
    for (index, programmer) in programmers.iter_mut().enumerate() {
        let pointer = raw
            .at(UserVa(table.wrapping_add(index as u32 * 4)), 4)
            .map_err(|_| Absence::Malformed)?;
        *programmer = name(word(pointer, 0).ok_or(Absence::Malformed)?)?;
    }
    let records = rest
        .into_iter()
        .map(|row| {
            Ok(CreditRecord {
                heading: (row[0] != 0).then(|| heading(row[0])).transpose()?,
                names: row[1..]
                    .iter()
                    .filter(|&&address| address != 0)
                    .map(|&address| name(address))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect::<Result<Vec<_>, Absence>>()?;
    Ok(Credits {
        opening: heading(opening)?,
        programmers,
        records: records.try_into().map_err(|_| Absence::Malformed)?,
    })
}

fn add<T: GameItem>(
    builder: &mut StoreBuilder,
    key: ItemKey<T>,
    feature: &'static str,
    value: Result<T, Absence>,
) -> Result<(), String> {
    builder.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(feature)],
        vec![],
    )?;
    match value {
        Ok(value) => builder.insert(key, value, false),
        Err(reason) => builder.unavailable(key, reason),
    }
}
pub(super) fn extract(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    add(
        builder,
        ERA_INTRODUCTIONS,
        "Era introduction events",
        era_introductions(image.raw()),
    )?;
    add(builder, CREDITS, "End credits", credits(image))
}

#[cfg(test)]
mod tests;

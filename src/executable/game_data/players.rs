//! Source-only projection of player/session fields. Discovery hashes complete
//! instruction contexts (256 bytes), never a scalar, name or descriptor payload.
use super::*;
use crate::{
    executable::{
        raw_pe::RawPe,
        schema::{FileOffset, SourceSpan, UserVa},
    },
    game_data::{GameItem, ItemKey, players::*},
};
use sha2::{Digest, Sha256};

pub(super) struct Anchor {
    pub item: usize,
    pub digest: [u8; 32],
    pub significant: u16,
}
const LENGTHS: [usize; 5] = [4, 32, 4, 24, 40];
// Whole-file identities and source offsets only. Existing raw-family metadata
// supplies 1.3; the additional known copies use the same validated projection.
// Zero marks an older appearance family without a proved source location.
const KNOWN: [(&str, [usize; 5]); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x131d10, 0x131d18, 0x11a040, 0, 0x135aa8],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x132ba0, 0x132ba8, 0x11b040, 0, 0x136984],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x13fbd0, 0x13fbd8, 0x123040, 0x13a934, 0x143b28],
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x141c78, 0x141c80, 0x125040, 0x13c9dc, 0x145d1c],
    ),
];
fn source<'a>(raw: &'a RawPe<'_>, span: SourceSpan) -> Result<&'a [u8], Absence> {
    let section = raw
        .sections()
        .iter()
        .find(|s| {
            s.characteristics & 0x2000_0000 == 0
                && span.offset.0 >= s.raw.offset.0
                && span
                    .offset
                    .0
                    .checked_add(span.len)
                    .is_some_and(|end| end <= s.raw.offset.0 + s.raw.len)
        })
        .ok_or(Absence::Malformed)?;
    let address = u64::from(raw.base().0)
        + u64::from(section.rva)
        + (span.offset.0 - section.raw.offset.0) as u64;
    if raw.relocations().iter().any(|r| {
        u64::from(r.address.0) < address + span.len as u64 && address < u64::from(r.address.0) + 4
    }) {
        return Err(Absence::Malformed);
    }
    raw.file_at(span).map_err(|_| Absence::Malformed)
}
mod signatures;
use signatures::{CONTEXT_SIZE, MIN_SIGNIFICANT, PREFIX, normalized};
fn discover(raw: &RawPe<'_>, anchors: &[Anchor]) -> [Result<SourceSpan, Absence>; 5] {
    let mut found = [Err(Absence::Missing); 5];
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len))
        .is_none_or(|n| n > 64 * 1024 * 1024)
    {
        return [Err(Absence::Malformed); 5];
    }
    let mut work = 0;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let Ok(bytes) = raw.file_at(section.raw) else {
            return [Err(Absence::Malformed); 5];
        };
        let Some(start) = raw.base().0.checked_add(section.rva) else {
            return [Err(Absence::Malformed); 5];
        };
        if bytes.len() < CONTEXT_SIZE {
            continue;
        }
        for at in PREFIX..=bytes.len() - PREFIX {
            let target = UserVa(u32::from_le_bytes([
                bytes[at],
                bytes[at + 1],
                bytes[at + 2],
                bytes[at + 3],
            ]));
            let Ok(offset) = raw.file_offset(target, 1) else {
                continue;
            };
            let readable = raw.sections().iter().any(|s| {
                s.characteristics & 0x2000_0000 == 0
                    && offset.0 >= s.raw.offset.0
                    && offset.0 < s.raw.offset.0 + s.raw.len
            });
            if !readable {
                continue;
            }
            work += 1;
            if work > 200_000 {
                return [Err(Absence::Malformed); 5];
            }
            let Some((digest, significant)) = normalized(
                raw,
                &bytes[at - PREFIX..at + PREFIX],
                start + at as u32 - PREFIX as u32,
            ) else {
                continue;
            };
            for anchor in anchors.iter().filter(|a| {
                a.digest == digest
                    && a.item < 5
                    && a.significant >= MIN_SIGNIFICANT
                    && a.significant == significant
            }) {
                let candidate = SourceSpan {
                    offset,
                    len: LENGTHS[anchor.item],
                };
                if source(raw, candidate).is_err() {
                    found[anchor.item] = Err(Absence::Malformed);
                    continue;
                }
                match found[anchor.item] {
                    Err(Absence::Missing) => found[anchor.item] = Ok(candidate),
                    Ok(previous) if previous == candidate => {}
                    _ => found[anchor.item] = Err(Absence::Ambiguous),
                }
            }
        }
    }
    found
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
fn project(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
    spans: [Result<SourceSpan, Absence>; 5],
) -> Result<(), String> {
    let bytes = |item: usize| source(raw, spans[item]?);
    let float = |item| -> Result<f32, Absence> {
        let b = bytes(item)?;
        let value = f32::from_le_bytes(b.try_into().map_err(|_| Absence::Malformed)?);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(Absence::Malformed)
        }
    };
    add(
        builder,
        INITIAL_CASH,
        "Initial player cash",
        float(0).map(|amount| InitialCash { amount }),
    )?;
    add(
        builder,
        DEFAULT_NAME,
        "Default player name",
        (|| {
            let b = bytes(1)?;
            let end = b.iter().position(|&b| b == 0).ok_or(Absence::Malformed)?;
            Ok(DefaultName {
                bytes: b[..end].to_vec(),
            })
        })(),
    )?;
    add(
        builder,
        NOTIFICATION,
        "Player cash notifications",
        float(2).map(|threshold| Notification { threshold }),
    )?;
    add(
        builder,
        APPEARANCE,
        "Player appearance",
        (|| {
            let b = bytes(3)?;
            Ok(Appearance {
                selectors: std::array::from_fn(|i| {
                    i32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
                }),
            })
        })(),
    )?;
    add(
        builder,
        SAVE_COMPATIBILITY,
        "Session save compatibility",
        (|| {
            let b = bytes(4)?;
            Ok(SaveCompatibility {
                words: std::array::from_fn(|i| {
                    u32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
                }),
            })
        })(),
    )
}
pub(super) fn extract(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
    let known = KNOWN.iter().find(|(known, _)| *known == hash);
    let fast: [Result<SourceSpan, Absence>; 5] = std::array::from_fn(|i| {
        let offset = known
            .map(|(_, offsets)| offsets[i])
            .filter(|&offset| offset != 0)
            .ok_or(Absence::Missing)?;
        let span = SourceSpan {
            offset: FileOffset(offset),
            len: LENGTHS[i],
        };
        source(raw, span).map(|_| span)
    });
    let spans = if fast.iter().all(Result::is_ok) {
        fast
    } else {
        let discovered = discover(raw, super::player_anchors::ANCHORS);
        std::array::from_fn(|i| fast[i].or(discovered[i]))
    };
    project(raw, builder, spans)
}

#[cfg(test)]
mod tests;

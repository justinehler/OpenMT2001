//! Panel table extraction using bounded domains and related source references.
mod reports;
mod resources;
mod rounding;

use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use crate::{
    game_data::{Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, panels::*},
    pe::PeImage,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

// Whole-file identities and verified source offsets, never payload signatures.
const KNOWN: [(&str, [usize; 5]); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x126240, 0x131b88, 0x131ee0, 0x125660, 0x12c5ec],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x127250, 0x132a18, 0x132d70, 0x126640, 0x12d484],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x134280, 0x13fa48, 0x13fe20, 0x133640, 0x13a4b4],
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x136288, 0x141af0, 0x141eac, 0x135640, 0x13c55c],
    ),
];
struct Source<'a, 'b> {
    raw: &'a RawPe<'b>,
    known: Option<[usize; 5]>,
    references: BTreeSet<u32>,
}
impl<'a, 'b> Source<'a, 'b> {
    fn new(raw: &'a RawPe<'b>) -> Self {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        let known = KNOWN.iter().find(|(h, _)| *h == hash).map(|(_, o)| *o);
        Self::with_known(raw, known)
    }
    fn with_known(raw: &'a RawPe<'b>, known: Option<[usize; 5]>) -> Self {
        let mut references = BTreeSet::new();
        // Known builds read their recorded offsets; only an unknown build
        // needs the whole-code reference scan to find the tables.
        if known.is_none() && raw.file_bytes().len() <= 64 * 1024 * 1024 {
            for section in raw
                .sections()
                .iter()
                .filter(|s| s.characteristics & 0x2000_0000 != 0)
            {
                if let Ok(bytes) = raw.file_at(section.raw) {
                    for bytes in bytes.windows(4) {
                        let address = word(bytes);
                        if raw.file_offset(UserVa(address), 1).is_ok() {
                            references.insert(address);
                        }
                    }
                }
            }
        }
        Self {
            raw,
            known,
            references,
        }
    }
    fn data(&self, offset: usize, len: usize) -> Option<&[u8]> {
        let end = offset.checked_add(len)?;
        if !self.raw.sections().iter().any(|s| {
            s.characteristics & 0x2000_0000 == 0
                && offset >= s.raw.offset.0
                && end <= s.raw.offset.0 + s.raw.len
        }) {
            return None;
        }
        self.raw
            .file_at(SourceSpan {
                offset: FileOffset(offset),
                len,
            })
            .ok()
    }
    fn locate<T>(
        &self,
        family: usize,
        len: usize,
        fields: &[u32],
        decode: impl Fn(&[u8]) -> Option<T>,
    ) -> Result<T, Absence> {
        if let Some(offset) = self.known.map(|v| v[family]) {
            return self
                .data(offset, len)
                .and_then(&decode)
                .ok_or(Absence::Malformed);
        }
        let mut found = None;
        for &address in &self.references {
            if !fields.iter().all(|field| {
                address
                    .checked_add(*field)
                    .is_some_and(|a| self.references.contains(&a))
            }) {
                continue;
            }
            let Ok(offset) = self.raw.file_offset(UserVa(address), len) else {
                continue;
            };
            let Some(value) = self.data(offset.0, len).and_then(&decode) else {
                continue;
            };
            if found.is_some() {
                return Err(Absence::Ambiguous);
            }
            found = Some(value);
        }
        found.ok_or(Absence::Missing)
    }
}
fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|i| word(&bytes[i * 4..]))
}
fn palette(bytes: &[u8]) -> Option<TextPalette> {
    let colors = words::<19>(bytes);
    (colors.iter().all(|v| v >> 24 != 0)
        && colors
            .iter()
            .filter(|v| **v >> 24 == u32::from(u8::MAX))
            .count()
            > colors.len() / 2)
        .then_some(TextPalette { colors })
}
fn characters(bytes: &[u8]) -> Option<CharacterStyles> {
    // The whole record shape selects the table, including the columns the
    // render items own.
    let valid = bytes.as_chunks::<40>().0.iter().take(10).all(|row| {
        word(row) >> 24 == u32::from(u8::MAX)
            && [8, 16, 28].iter().all(|&field| word(&row[field..]) < 65536)
    });
    valid.then(|| CharacterStyles {
        rows: std::array::from_fn(|i| {
            let row = &bytes[i * 40..];
            CharacterStyle {
                auction_portrait: word(&row[16..]),
                player_button: word(&row[28..]),
            }
        }),
    })
}
fn membership(bytes: &[u8]) -> Option<BlockMembership> {
    let categories = words::<8>(bytes);
    (categories.iter().all(|v| *v < 52) && categories.iter().collect::<BTreeSet<_>>().len() == 8)
        .then_some(BlockMembership { categories })
}
fn icons(bytes: &[u8]) -> Option<StrategicIcons> {
    let rows: [StrategicIcon; 17] = std::array::from_fn(|i| {
        let r = &bytes[i * 12..];
        StrategicIcon {
            texture: word(r),
            label: super::text::TextKey(word(&r[4..])),
            color: word(&r[8..]),
        }
    });
    (rows
        .iter()
        .all(|r| r.texture < 65536 && r.label.0 < 65536 && r.color >> 24 != 0)
        && rows
            .iter()
            .map(|r| r.label.0)
            .collect::<BTreeSet<_>>()
            .len()
            == 17)
        .then_some(StrategicIcons { rows })
}
fn frames(bytes: &[u8]) -> Option<AuctionFrames> {
    let characters: [[[u16; 2]; 3]; 10] = std::array::from_fn(|i| {
        std::array::from_fn(|pose| {
            std::array::from_fn(|end| word(&bytes[pose * 80 + end * 40 + i * 4..]) as u16)
        })
    });
    characters
        .iter()
        .flatten()
        .all(|r| r[0] < r[1])
        .then_some(AuctionFrames { characters })
}
fn add<T: GameItem>(
    b: &mut StoreBuilder,
    key: ItemKey<T>,
    feature: &'static str,
    value: Result<T, Absence>,
) -> Result<(), String> {
    b.declare(
        key,
        SourceId(0),
        0,
        vec![Requirement::Optional(feature)],
        vec![],
    )?;
    match value {
        Ok(v) => b.insert(key, v, false),
        Err(e) => b.unavailable(key, e),
    }
}
pub(super) fn extract(image: &PeImage<'_>, b: &mut StoreBuilder) -> Result<(), String> {
    resources::extract(image.raw(), b)?;
    rounding::extract(image.raw(), b)?;
    reports::extract(image.raw(), b)?;
    let s = Source::new(image.raw());
    add(
        b,
        TEXT_PALETTE,
        "Panel text colors",
        s.locate(0, 76, &[0, 12, 36, 56, 68, 72], palette),
    )?;
    add(
        b,
        CHARACTER_STYLES,
        "Character panel decoration",
        s.locate(1, 400, &[0, 8, 12, 16, 28], characters),
    )?;
    add(
        b,
        BLOCK_MEMBERSHIP,
        "Block report membership",
        s.locate(2, 32, &[0, 12, 16, 28], membership),
    )?;
    let labels = s.locate(3, 204, &[0, 4, 8], icons).map(|mut icons| {
        for row in &mut icons.rows {
            row.label = super::text::TextKey(image.canonical_text_id(row.label.0));
        }
        icons
    });
    add(b, STRATEGIC_ICONS, "Strategic label icons", labels)?;
    add(
        b,
        AUCTION_FRAMES,
        "Auction actor animation",
        s.locate(4, 240, &[0, 40, 80, 120, 160, 200], frames),
    )
}
#[cfg(test)]
mod tests;

//! Panel table and resource extraction. Numeric panel tables come from
//! [`crate::gameplay_values::panels`]; resource paths and timer labels are read
//! from the supplied executable.
mod reports;
mod resources;

use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use crate::{
    game_data::{Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, panels::*},
    gameplay_values,
    pe::PeImage,
};
use std::collections::BTreeSet;

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
#[cfg(test)]
fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|i| word(&bytes[i * 4..]))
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
    add(
        b,
        REPORT_ROUNDING,
        "Report rounding",
        Ok(gameplay_values::panels::REPORT_ROUNDING),
    )?;
    reports::extract(image.raw(), b)?;
    add(
        b,
        TEXT_PALETTE,
        "Panel text colors",
        Ok(gameplay_values::panels::TEXT_PALETTE),
    )?;
    add(
        b,
        CHARACTER_STYLES,
        "Character panel decoration",
        Ok(gameplay_values::panels::CHARACTER_STYLES),
    )?;
    add(
        b,
        BLOCK_MEMBERSHIP,
        "Block report membership",
        Ok(gameplay_values::panels::BLOCK_MEMBERSHIP),
    )?;
    add(
        b,
        STRATEGIC_ICONS,
        "Strategic label icons",
        Ok(gameplay_values::panels::STRATEGIC_ICONS),
    )?;
    add(
        b,
        AUCTION_FRAMES,
        "Auction actor animation",
        Ok(gameplay_values::panels::AUCTION_FRAMES),
    )
}
#[cfg(test)]
mod tests;

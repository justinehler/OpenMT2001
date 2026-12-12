//! Source-only label projection. Row ordinals and consumer strides identify
//! the two catalogues; neither names, label values nor byte signatures do.
//! Field consumers include business 0x4616d0 and commodity 0x406d00.
use super::super::{known, text::TextKey};
use crate::{
    game_data::{
        Absence, BUSINESS_LABELS, COMMODITY_LABELS, CatalogLabels, Requirement, SourceId,
        StoreBuilder,
    },
    pe::PeImage,
};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy)]
pub(super) struct Table {
    base: u32,
    count: usize,
    stride: usize,
}
pub(super) const BUSINESS: Table = Table {
    base: 0x53a960,
    count: 45,
    stride: 116,
};
pub(super) const COMMODITY: Table = Table {
    base: 0x53be98,
    count: 32,
    stride: 28,
};

pub(crate) fn extract(
    image: &PeImage<'_>,
    builder: &mut StoreBuilder,
    report: &super::super::notice::Report,
) -> Result<(), String> {
    for (key, table, feature) in [
        (BUSINESS_LABELS, BUSINESS, "Business labels"),
        (COMMODITY_LABELS, COMMODITY, "Commodity labels"),
    ] {
        builder.declare(
            key,
            SourceId(0),
            0,
            vec![Requirement::Optional(feature)],
            vec![],
        )?;
        let labels = locate(image, table).and_then(|bytes| {
            project(image, table, bytes).inspect_err(|_| {
                eprintln!(
                    "openmt2001: game files: {feature}: {}: label ID outside the source language bank or unavailable canonical identity; using neutral labels",
                    key.id()
                );
                report.record(
                    feature,
                    if feature == "Business labels" {
                        crate::content_notice::BUSINESS_LABELS
                    } else {
                        crate::content_notice::COMMODITY_LABELS
                    },
                    super::super::notice::State::Malformed,
                    crate::content_notice::LABELS_REMEDY,
                );
            })
        });
        match labels {
            Ok(labels) => builder.insert(key, labels, false)?,
            Err(reason) => builder.unavailable(key, reason)?,
        }
    }
    Ok(())
}

fn project(image: &PeImage<'_>, table: Table, bytes: &[u8]) -> Result<CatalogLabels, Absence> {
    let mut rows = Vec::with_capacity(table.count);
    for row in bytes.chunks_exact(table.stride) {
        let label = |offset| {
            image
                .checked_text_id(word(row, offset))
                .map(TextKey)
                .ok_or(Absence::Malformed)
        };
        rows.push([label(4)?, label(8)?]);
    }
    Ok(CatalogLabels { rows })
}
fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
fn ordinal_table(bytes: &[u8], table: Table) -> bool {
    bytes.len() == table.count * table.stride
        && bytes
            .chunks_exact(table.stride)
            .enumerate()
            .all(|(i, row)| word(row, 0) == i as u32)
}
fn locate<'a>(image: &'a PeImage<'_>, table: Table) -> Result<&'a [u8], Absence> {
    let len = table.count * table.stride;
    if let Some(located) = image.located_family(table.base, len) {
        let bytes = located?;
        return ordinal_table(bytes, table)
            .then_some(bytes)
            .ok_or(Absence::Malformed);
    }
    let raw = image.raw();
    let hash: [u8; 32] = Sha256::digest(raw.file_bytes()).into();
    if let Some(family) = known::find(&hash).and_then(|build| {
        build
            .families
            .iter()
            .find(|family| family.schema.span.start.0 == table.base && family.source.len == len)
    }) {
        let bytes = raw.file_at(family.source).map_err(|_| Absence::Malformed)?;
        return ordinal_table(bytes, table)
            .then_some(bytes)
            .ok_or(Absence::Malformed);
    }
    discover(image, table)
}

// Bounded scanning of initialized sections, aligned in native address space.
// A second complete ordinal run is ambiguous even if both label sets are equal
// or only one happens to fit the installed bank. No first-match preference.
pub(super) fn discover<'a>(image: &'a PeImage<'_>, table: Table) -> Result<&'a [u8], Absence> {
    let raw = image.raw();
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len));
    if total.is_none_or(|total| total > 64 * 1024 * 1024) {
        return Err(Absence::Malformed);
    }
    let mut found = None;
    let len = table.count * table.stride;
    for section in raw.sections() {
        let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        let address = u64::from(raw.base().0) + u64::from(section.rva);
        let first = ((4 - address % 4) % 4) as usize;
        for offset in (first..bytes.len().saturating_sub(len).saturating_add(1)).step_by(4) {
            let Some(candidate) = bytes.get(offset..offset + len) else {
                continue;
            };
            if word(candidate, 0) != 0
                || word(candidate, table.stride) != 1
                || !ordinal_table(candidate, table)
            {
                continue;
            }
            if found.is_some() {
                return Err(Absence::Ambiguous);
            }
            found = Some(candidate);
        }
    }
    found.ok_or(Absence::Missing)
}

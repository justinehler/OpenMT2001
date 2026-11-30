//! Target-selection and acceptance scalars. Known offsets are authenticated by
//! whole-file identities; unknown layouts use operand-free instruction shapes.
use crate::{
    executable::{
        instruction_shape::matches,
        raw_pe::RawPe,
        schema::{FileOffset, SourceSpan, UserVa},
    },
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        cards::{SELECTION_PARAMETERS, SelectionParameters},
    },
    pe::PeImage,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

// Independently checked source positions, in SelectionParameters field order.
const POSITIONS: [[usize; 6]; 4] = [
    [0x11ab8c, 0x11a178, 0x11ab94, 0x11ac90, 0x11ab64, 0x11a02c],
    [0x11bb8c, 0x11b178, 0x11bb98, 0x11bc90, 0x11bb64, 0x11b02c],
    [0x123b94, 0x123178, 0x123ba0, 0x123c98, 0x123b64, 0x12302c],
    [0x125ba4, 0x125178, 0x125bb0, 0x125ca8, 0x125b64, 0x12502c],
];
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
fn stack(code: &[u8], at: usize, opcode: u8, operation: u8) -> bool {
    matches(
        code,
        at,
        opcode,
        255,
        Some((0xff, 0x44 | operation << 3)),
        4,
    ) && code.get(at + 2) == Some(&0x24)
}
fn absolute(code: &[u8], at: usize, operation: u8) -> bool {
    matches(code, at, 0xd8, 255, Some((0xff, 5 | operation << 3)), 6)
}
fn status(code: &[u8], at: usize) -> bool {
    matches(code, at, 0xdf, 255, Some((255, 0xe0)), 2)
        && matches(code, at + 2, 0xf6, 255, Some((0xf8, 0xc0)), 3)
}
fn source_float(raw: &RawPe<'_>, address: u32) -> Result<f32, Absence> {
    let bytes = raw.at(UserVa(address), 4).map_err(|_| Absence::Malformed)?;
    let value = f32::from_bits(word(bytes, 0).ok_or(Absence::Malformed)?);
    value.is_finite().then_some(value).ok_or(Absence::Malformed)
}
fn product(values: [f32; 6]) -> SelectionParameters {
    let [
        external_threshold,
        owned_threshold,
        category_threshold,
        monopoly_floor,
        monopoly_retention,
        ownership_discount,
    ] = values;
    SelectionParameters {
        external_threshold,
        owned_threshold,
        category_threshold,
        monopoly_floor,
        monopoly_retention,
        ownership_discount,
    }
}
fn discover(raw: &RawPe<'_>) -> Result<SelectionParameters, Absence> {
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len))
        .is_none_or(|len| len > 64 * 1024 * 1024)
    {
        return Err(Absence::Malformed);
    }
    let mut locations: [BTreeSet<u32>; 6] = std::array::from_fn(|_| BTreeSet::new());
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for at in 0..code.len().saturating_sub(32) {
            let mut save = |index: usize| {
                if let Some(address) = word(code, at + 2) {
                    locations[index].insert(address);
                }
            };
            // 46f78d: external stock threshold, then compare the same score
            // with the best stack value. No immediate, flag mask or displacement
            // is a signature; these are separate instruction-form checks.
            if absolute(code, at, 3)
                && status(code, at + 6)
                && matches(code, at + 11, 0x75, 255, None, 2)
                && stack(code, at + 13, 0xd9, 0)
                && stack(code, at + 17, 0xd8, 3)
                && status(code, at + 21)
                && matches(code, at + 26, 0x75, 255, None, 2)
                && stack(code, at + 28, 0xd9, 0)
                && matches(code, at + 32, 0x8b, 255, Some((0xc7, 0x44)), 4)
                && code.get(at + 34) == Some(&0x24)
                && matches(code, at + 36, 0xd9, 255, Some((255, 0x5c)), 4)
                && code.get(at + 38).is_some_and(|sib| sib & 7 == 4)
            {
                save(0);
            }
            // 46fa79/46fcea: owned-business profit threshold, retained on the
            // x87 stack for its comparison and candidate stores.
            if absolute(code, at, 2)
                && status(code, at + 6)
                && matches(code, at + 11, 0x75, 255, None, 2)
                && stack(code, at + 13, 0xd8, 2)
            {
                save(1);
            }
            // 46f1a2: category admission followed by its category/target args.
            if absolute(code, at, 3)
                && status(code, at + 6)
                && matches(code, at + 11, 0x75, 255, None, 2)
                && matches(code, at + 13, 0x6a, 255, None, 2)
                && matches(code, at + 15, 0x50, 0xf8, None, 1)
                && matches(code, at + 16, 0xe9, 255, None, 5)
            {
                save(2);
            }
            // 47003b: clamp monopoly profit before comparing the running best.
            if absolute(code, at, 2)
                && status(code, at + 6)
                && matches(code, at + 11, 0x74, 255, None, 2)
                && matches(code, at + 13, 0xdd, 255, Some((255, 0xd8)), 2)
                && matches(code, at + 15, 0xd9, 255, Some((255, 5)), 6)
                && stack(code, at + 21, 0xd8, 2)
            {
                save(3);
            }
            // 4700e2: multiply the leading score, convert to an integer, load
            // the integer again and compare it with a candidate through r32.
            if absolute(code, at, 1)
                && at >= 4
                && stack(code, at - 4, 0xd9, 0)
                && matches(code, at + 6, 0xe8, 255, None, 5)
                && matches(code, at + 11, 0x89, 255, Some((0xc7, 0x44)), 4)
                && code[at + 13] == 0x24
                && stack(code, at + 15, 0xdb, 0)
                && matches(code, at + 19, 0xd8, 255, Some((0xf8, 0x18)), 2)
                && status(code, at + 21)
            {
                save(4);
            }
            // 46f5ac: multiply the category score, subtract from that same
            // stack cell and store it back. Register-free stack operands vary.
            if absolute(code, at, 1)
                && at >= 4
                && stack(code, at - 4, 0xd9, 0)
                && stack(code, at + 6, 0xd8, 5)
                && stack(code, at + 10, 0xd9, 3)
                && code[at - 1] == code[at + 9]
                && code[at + 9] == code[at + 13]
            {
                save(5);
            }
        }
    }
    let mut values = [0.; 6];
    for (i, candidates) in locations.into_iter().enumerate() {
        if candidates.len() > 1 {
            return Err(Absence::Ambiguous);
        }
        values[i] = source_float(raw, candidates.into_iter().next().ok_or(Absence::Missing)?)?;
    }
    Ok(product(values))
}
fn extract(raw: &RawPe<'_>, fast: bool) -> Result<SelectionParameters, Absence> {
    if fast {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        if let Some(index) = super::KNOWN.iter().position(|(id, _)| *id == hash)
            && let Some(positions) = POSITIONS.get(index)
        {
            let mut values = [0.; 6];
            for (i, offset) in positions.iter().enumerate() {
                let bytes = raw
                    .file_at(SourceSpan {
                        offset: FileOffset(*offset),
                        len: 4,
                    })
                    .map_err(|_| Absence::Malformed)?;
                let value = f32::from_bits(word(bytes, 0).ok_or(Absence::Malformed)?);
                if !value.is_finite() {
                    return Err(Absence::Malformed);
                }
                values[i] = value;
            }
            return Ok(product(values));
        }
    }
    discover(raw)
}
pub(crate) fn register(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        SELECTION_PARAMETERS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card targeting")],
        vec![],
    )?;
    match extract(image.raw(), true) {
        Ok(product) => builder.insert(SELECTION_PARAMETERS, product, false),
        Err(reason) => builder.unavailable(SELECTION_PARAMETERS, reason),
    }
}
#[cfg(test)]
mod tests;

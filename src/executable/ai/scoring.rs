//! AI strategy stage templates, read from the operands of 47a590.
//! Operands are never part of a match.
use super::{Result, code};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{Absence, ai::StrategyTemplates},
};

/// An instruction's opcode and addressing bytes, and its whole length.
type Step = (&'static [u8], usize);

/// How far past its match the routine's operands are looked for.
const WINDOW: usize = 0x400;

/// 47a590.
#[rustfmt::skip]
const STAGE_SHAPE: &[Step] = &[
    (&[0x83, 0xec], 3), (&[0x53], 1), (&[0x55], 1), (&[0x56], 1), (&[0x57], 1),
    (&[0x8b, 0x7c], 4), (&[0x83, 0xcb], 3), (&[0x89, 0x5c], 4),
];

/// `lea esi, [index * 4 + address]`.
const SCALED_ROW: &[u8] = &[0x8d, 0x34, 0x95];

fn shape_at(bytes: &[u8], mut at: usize, steps: &[Step]) -> bool {
    steps.iter().all(|(fixed, length)| {
        let matched = bytes
            .get(at..at + length)
            .is_some_and(|instruction| instruction.starts_with(fixed));
        at += length;
        matched
    })
}

pub(super) fn templates(raw: &RawPe<'_>) -> Result<StrategyTemplates> {
    let mut window: Result<&[u8]> = Err(Absence::Missing);
    for (_, bytes) in code(raw)? {
        for at in 0..bytes.len() {
            if bytes[at] != STAGE_SHAPE[0].0[0] || !shape_at(bytes, at, STAGE_SHAPE) {
                continue;
            }
            window = match window {
                Err(Absence::Missing) => Ok(&bytes[at..bytes.len().min(at.saturating_add(WINDOW))]),
                _ => Err(Absence::Ambiguous),
            };
        }
    }
    let window = window?;
    let address = window
        .windows(SCALED_ROW.len() + 4)
        .find(|instruction| instruction.starts_with(SCALED_ROW))
        .map(|instruction| {
            let mut address = [0; 4];
            address.copy_from_slice(&instruction[SCALED_ROW.len()..]);
            u32::from_le_bytes(address)
        })
        .ok_or(Absence::Missing)?;
    let bytes = raw
        .at(UserVa(address), 7 * 788)
        .map_err(|_| Absence::Malformed)?;
    let mut rows = [[0; 788]; 7];
    rows.copy_from_slice(bytes.as_chunks().0);
    Ok(StrategyTemplates { rows })
}

#[cfg(test)]
mod tests;

//! Loader state used by 455420 before the first font selection. Addresses are
//! extractor metadata only; the retained mutable selector receives named words.
use super::{Anchor, ProcessBinding, ProcessSchema, contexts::digest, reference_candidates};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{Absence, process::FontSelector},
};
use sha2::{Digest, Sha256};

const FIELDS: &[(u32, u32)] = &[(0x6aad08, 4), (0x6aad00, 4), (0x6aad0c, 4)];

// Whole-file identities are only a fast path. Every mapped loader extent is
// checked again; an unknown file uses the reference relationships below.
const KNOWN: &[(&str, [u32; 3])] = &[
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x695598, 0x695590, 0x69559c],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x69a560, 0x69a558, 0x69a564],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x6a82f8, 0x6a82f0, 0x6a82fc],
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x6aad08, 0x6aad00, 0x6aad0c],
    ),
];

// Each digest covers 192 bytes with at least 64 unmasked, nonpadding context bytes.
// Absolute operands and relative transfers are masked by the common decoder.
// The same relationships locate independently moved fields in all four inputs.
const ANCHORS: &[Anchor] = &[
    Anchor {
        root: 0,
        operand: 0x455421,
        adjust: 0,
        digest: digest("e8f3801cb62371ea85d8eb84dfdbe519c03aa5adcc37984a449ca0a6f1d92ffc"),
    },
    Anchor {
        root: 1,
        operand: 0x455391,
        adjust: 0,
        digest: digest("4c9f292996e462692100e60606d27615934cadfed7c24ce727eff3cc6d7217ac"),
    },
    Anchor {
        root: 1,
        operand: 0x4553ce,
        adjust: 0,
        digest: digest("72d54289037b7e2a81a89f8c724dc3cbfb63b6a3a33992022f1b371abe2af616"),
    },
    Anchor {
        root: 2,
        operand: 0x4553d7,
        adjust: 0,
        digest: digest("fa58f7c82db531bb9d93231318a1a92689879f37176fff80cf810c518d712dd8"),
    },
    Anchor {
        root: 2,
        operand: 0x455413,
        adjust: 0,
        digest: digest("7deeb0a1bbe393816ada99d18271a659addee57a21e7563750b3eab47ea79216"),
    },
];

pub(crate) fn extract(raw: &RawPe<'_>) -> Result<FontSelector, Absence> {
    let hash: [u8; 32] = Sha256::digest(raw.file_bytes()).into();
    for &(expected, fields) in KNOWN {
        if hash == digest(expected) {
            let bindings = FIELDS
                .iter()
                .zip(fields)
                .map(|(&(canonical, len), native)| ProcessBinding {
                    canonical,
                    native: UserVa(native),
                    len,
                })
                .collect();
            return read(raw, bindings);
        }
    }
    discover(raw, ANCHORS)
}

fn discover(raw: &RawPe<'_>, anchors: &[Anchor]) -> Result<FontSelector, Absence> {
    let candidates =
        reference_candidates(raw, FIELDS, anchors, true).map_err(|_| Absence::Malformed)?;
    // Ambiguity has precedence over absence, so no competing mapping is hidden.
    if candidates.iter().any(|fields| fields.len() > 1) {
        return Err(Absence::Ambiguous);
    }
    if candidates.iter().any(|fields| fields.is_empty()) {
        return Err(Absence::Missing);
    }
    let bindings = FIELDS
        .iter()
        .zip(candidates)
        .filter_map(|(&(canonical, len), fields)| {
            fields.first().map(|&native| ProcessBinding {
                canonical,
                native: UserVa(native),
                len,
            })
        })
        .collect();
    read(raw, bindings)
}

fn read(raw: &RawPe<'_>, bindings: Vec<ProcessBinding>) -> Result<FontSelector, Absence> {
    let cells = ProcessSchema::from_bindings(raw, bindings)
        .and_then(|schema| schema.loader_cells(raw))
        .map_err(|_| Absence::Malformed)?;
    Ok(FontSelector {
        cached: cells.word(FIELDS[0].0).map_err(|_| Absence::Malformed)?,
        pending: [
            cells.word(FIELDS[1].0).map_err(|_| Absence::Malformed)?,
            cells.word(FIELDS[2].0).map_err(|_| Absence::Malformed)?,
        ],
    })
}

#[cfg(test)]
mod tests;

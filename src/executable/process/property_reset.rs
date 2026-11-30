//! The transform a property descriptor is reset to. Only offsets and long
//! masked code fingerprints are retained.
use super::{
    Anchor,
    contexts::digest,
    font_paths::{locate, single},
};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        interface::{PROPERTY_RESET, PropertyReset},
    },
};

/// Named by its position in the 1.4 file, with its length.
const FIELDS: &[(u32, u32)] = &[(0x559730, 48)];
const KNOWN: &[(&str, [u32; 1])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x559730],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x556d18],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x543f98],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x548fd8],
    ),
];
const ANCHORS: &[Anchor] = &[
    Anchor {
        root: 0,
        operand: 0x4dfa1e,
        adjust: 0,
        digest: digest("40404450621c0f5afe61009fa5dfcb5cf6c766283fa7f9decac67af84290da83"),
    },
    Anchor {
        root: 0,
        operand: 0x4dfa36,
        adjust: 0,
        digest: digest("402bca5b16b4c2013850437cd81fce971025a1f7f5a00e59876e4b8bcc1c375a"),
    },
];

fn property_reset(
    raw: &RawPe<'_>,
    fields: &[std::collections::BTreeSet<u32>],
) -> Result<PropertyReset, Absence> {
    let start = single(fields.first().ok_or(Absence::Malformed)?)?;
    let bytes = raw
        .at(UserVa(start), FIELDS[0].1 as usize)
        .map_err(|_| Absence::Malformed)?;
    let mut transform = [0; 12];
    for (value, word) in transform.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *value = u32::from_le_bytes(*word);
        if !f32::from_bits(*value).is_finite() {
            return Err(Absence::Malformed);
        }
    }
    Ok(PropertyReset { transform })
}

pub(super) fn extract_named(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        PROPERTY_RESET,
        SourceId(0),
        0,
        vec![Requirement::Optional("Property descriptor reset")],
        vec![],
    )?;
    let fields = locate(raw, FIELDS, ANCHORS, Some(KNOWN));
    match fields.and_then(|fields| property_reset(raw, &fields)) {
        Ok(value) => builder.insert(PROPERTY_RESET, value, false),
        Err(reason) => builder.unavailable(PROPERTY_RESET, reason),
    }
}
#[cfg(test)]
mod tests;

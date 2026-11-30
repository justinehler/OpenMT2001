//! Multiplayer warning literals, located by the code that raises each warning
//! (0x481520, 0x4e6940, 0x450a30). Only long masked code fingerprints and
//! source positions are retained; the words come from the user.
use super::{
    Anchor,
    contexts::digest,
    font_paths::{locate, ntbs, single},
};
use crate::{
    executable::raw_pe::RawPe,
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        notices::{MULTIPLAYER_WARNINGS, MultiplayerWarnings},
    },
};

/// Seven comparison differences, then the title, then the late command.
const FIELDS: &[(u32, u32)] = &[
    (0x5419a4, 1),
    (0x541988, 1),
    (0x541974, 1),
    (0x541960, 1),
    (0x541948, 1),
    (0x541930, 1),
    (0x54191c, 1),
    (0x55a0c0, 1),
    (0x539efc, 1),
];
const KNOWN: &[(&str, [u32; 9])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [
            0x5419a4, 0x541988, 0x541974, 0x541960, 0x541948, 0x541930, 0x54191c, 0x55a0c0,
            0x539efc,
        ],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [
            0x53f8fc, 0x53f8e0, 0x53f8cc, 0x53f8b8, 0x53f8a0, 0x53f888, 0x53f874, 0x5576a8,
            0x537e54,
        ],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [
            0x531a34, 0x531a18, 0x531a04, 0x5319f0, 0x5319d8, 0x5319c0, 0x5319ac, 0x544928,
            0x529e04,
        ],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [
            0x5328cc, 0x5328b0, 0x53289c, 0x532888, 0x532870, 0x532858, 0x532844, 0x549968,
            0x52ae24,
        ],
    ),
];
const fn anchor(root: usize, operand: u32, hex: &str) -> Anchor {
    Anchor {
        root,
        operand,
        adjust: 0,
        digest: digest(hex),
    }
}
/// The 1.4 contexts, and the older ones where the surrounding code differs.
const ANCHORS: &[Anchor] = &[
    anchor(
        0,
        0x481565,
        "f3c305484e7d6ee334e4a279ea2c81d1894570cdd644df73778f564d681d1d08",
    ),
    anchor(
        1,
        0x481580,
        "fece219982632165a66c63fde8d67fdbf9f9b63c2075577393be2a0ebebb8ab6",
    ),
    anchor(
        2,
        0x48159b,
        "d53f306ee97f7a99f15847a583e66570ffac8b46685edd3f3d650fbf36d093af",
    ),
    anchor(
        3,
        0x4815b6,
        "893e2ed7d6a95fa62aefcdab6a61b3b7a189868515eca2a97e85ce79bab27bd3",
    ),
    anchor(
        4,
        0x4815d1,
        "41cfd4c43b92e0e30a5dadaf2e93981e4512547988ca614489bf0394b7d62531",
    ),
    anchor(
        5,
        0x4815ec,
        "3df2272a94976a0ceafe770dd66e140876578d25c761f5b0fc814948b723ad22",
    ),
    anchor(
        6,
        0x481607,
        "bd1b7da1cffa000ffc5043fb5917133c2609388219a61c5f30c99ba47bb10246",
    ),
    anchor(
        7,
        0x4e694d,
        "300e6774167d9790756f4db95e328bcbbabd4c9b7cff966f1782f025dd372ae7",
    ),
    anchor(
        8,
        0x44fc4b,
        "268c0424c5b23e489b97424829e721017ec2ec018a38509473c428aa1f1bceb0",
    ),
    anchor(
        8,
        0x45083b,
        "69fed7705e0bba46182b7ff1c6ce24ae536f2df7580f652f87769e7686abc043",
    ),
    anchor(
        8,
        0x450a9f,
        "a5ca34dbdefbe68cd9ef654ccff749b286be76f36b2625e8c5bb31ec971acb2b",
    ),
];

pub(super) fn extract_named(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        MULTIPLAYER_WARNINGS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Multiplayer warnings")],
        vec![],
    )?;
    match locate(raw, FIELDS, ANCHORS, Some(KNOWN)).and_then(|fields| read(raw, &fields)) {
        Ok(value) => builder.insert(MULTIPLAYER_WARNINGS, value, false),
        Err(reason) => builder.unavailable(MULTIPLAYER_WARNINGS, reason),
    }
}

fn read(
    raw: &RawPe<'_>,
    fields: &[std::collections::BTreeSet<u32>],
) -> Result<MultiplayerWarnings, Absence> {
    let mut texts = fields
        .iter()
        .map(|field| single(field).and_then(|address| ntbs(raw, address)))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let mut next = || texts.next().ok_or(Absence::Malformed);
    Ok(MultiplayerWarnings {
        differences: [
            next()?,
            next()?,
            next()?,
            next()?,
            next()?,
            next()?,
            next()?,
        ],
        title: next()?,
        late_command: next()?,
    })
}

#[cfg(test)]
mod tests;

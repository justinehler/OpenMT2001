//! Map transfer notices (4508e4, 450b55, 49f261) and the result fireworks'
//! opacity curves (452ca8, 4538c0). Only long masked code fingerprints and
//! source positions are retained; the contents come from the user's file.
use super::{
    Anchor,
    contexts::digest,
    font_paths::{locate, ntbs, single},
};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        interface::{MAP_TRANSFER_NOTICES, MapTransferNotices},
        presentation::{FIREWORK_FADES, FireworkFades},
    },
};

/// Downloading, overwrite, missing and write-failed lines, then both curves.
const FIELDS: &[(u32, u32)] = &[
    (0x543af0, 1),
    (0x543b10, 1),
    (0x539e00, 1),
    (0x539ed4, 1),
    (0x53a004, 256),
    (0x53a104, 256),
];
/// A curve is read from this far before its position.
const LEAD: u32 = 256;
/// Zero marks a line the version does not carry.
const KNOWN: &[(&str, [u32; 6])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x543af0, 0x543b10, 0x539e00, 0x539ed4, 0x53a004, 0x53a104],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0, 0, 0, 0, 0x537f5c, 0x53805c],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0, 0, 0, 0, 0x529f0c, 0x52a00c],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0, 0, 0, 0, 0x52af2c, 0x52b02c],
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
/// Contexts taken from 1.4.
const ANCHORS: &[Anchor] = &[
    anchor(
        0,
        0x49f2a3,
        "2d04a418707ac96ae4b7cf378b804fc89e374a7d210aec392a0bd4c6a1895a61",
    ),
    anchor(
        1,
        0x49f261,
        "2715cc4ee7c6039cba6eb4dbfe7667d0c53bfbe8a655c2f47a0410fcc06a43f5",
    ),
    anchor(
        2,
        0x4508e4,
        "0ee75015807ad6675935755729e9397fc6d0789690b9b3ac1e912005b43ae3cc",
    ),
    anchor(
        3,
        0x450b55,
        "07a817fbd8ed64dcad8b2e8f19f3e0f432fe1a99b0de458cf88c34b313b982b4",
    ),
    anchor(
        4,
        0x452ca8,
        "0c156f67f12b985b9087c490b3cf8e72c344933bfa9d77e2fca061f7c6deefe1",
    ),
    anchor(
        4,
        0x4534ab,
        "23c63fb78b593699d93bd11e1810193b777f8d86292ab727eed29e41868b999c",
    ),
    anchor(
        5,
        0x4538c0,
        "cc7ad688967effabb66b379299dcaaa198c61afb9263e9c7dbf89cfec5d77799",
    ),
    anchor(
        5,
        0x453aca,
        "99974031a38b4fc91291466e63cb6f63f355a21ee3cccdb257adb21bd383c169",
    ),
];

pub(super) fn extract_named(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        MAP_TRANSFER_NOTICES,
        SourceId(0),
        0,
        vec![Requirement::Optional("Map transfer notices")],
        vec![],
    )?;
    builder.declare(
        FIREWORK_FADES,
        SourceId(0),
        0,
        vec![Requirement::Optional("Result fireworks")],
        vec![],
    )?;
    let fields = locate(raw, FIELDS, ANCHORS, Some(KNOWN));
    let fields = fields.as_deref().map_err(|reason| *reason);
    match fields.and_then(|fields| notices(raw, fields)) {
        Ok(value) => builder.insert(MAP_TRANSFER_NOTICES, value, false)?,
        Err(reason) => builder.unavailable(MAP_TRANSFER_NOTICES, reason)?,
    }
    match fields.and_then(|fields| fades(raw, fields)) {
        Ok(value) => builder.insert(FIREWORK_FADES, value, false)?,
        Err(reason) => builder.unavailable(FIREWORK_FADES, reason)?,
    }
    Ok(())
}
type Candidates = [std::collections::BTreeSet<u32>];
fn position(fields: &Candidates, index: usize) -> Result<u32, Absence> {
    single(fields.get(index).ok_or(Absence::Malformed)?)
}
fn notices(raw: &RawPe<'_>, fields: &Candidates) -> Result<MapTransferNotices, Absence> {
    let line = |index| ntbs(raw, position(fields, index)?);
    Ok(MapTransferNotices {
        downloading: line(0)?,
        overwrite: line(1)?,
        missing: line(2)?,
        write_failed: line(3)?,
    })
}
fn fades(raw: &RawPe<'_>, fields: &Candidates) -> Result<FireworkFades, Absence> {
    let curve = |index| -> Result<[u8; 512], Absence> {
        let start = position(fields, index)?
            .checked_sub(LEAD)
            .ok_or(Absence::Malformed)?;
        raw.at(UserVa(start), 512)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(Absence::Malformed)
    };
    Ok(FireworkFades {
        tables: [curve(4)?, curve(5)?],
    })
}
#[cfg(test)]
mod tests;

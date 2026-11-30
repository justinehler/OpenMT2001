//! Front-end inputs. Panel colours, setup options, the strategic camera offset
//! and the load notices are located by the code that refers to them; resource
//! names by their spelling. Only long masked code fingerprints and source
//! positions are retained.
use std::collections::BTreeSet;

use super::{
    Anchor,
    contexts::digest,
    font_paths::{locate, ntbs, single},
};
use crate::{
    executable::{character_names, raw_pe::RawPe, schema::UserVa, text::TextKey},
    game_data::{Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, front_end::*},
    pe::PeImage,
    skirmish::Rule,
};

mod names;

const PALETTE: usize = 0;
const OPTIONS: usize = 1;
const CAMERA: usize = 2;
const MISSING_TITLE: usize = 3;
const MISSING_BODY: usize = 4;
const INCOMPATIBLE_TITLE: usize = 5;
const INCOMPATIBLE_BODY: usize = 6;
/// Six rows of 24 bytes are common to every version; a seventh is optional.
const OPTION_ROW: usize = 24;
const OPTION_ROWS: usize = 6;
const FIELDS: &[(u32, u32)] = &[
    (0x536288, 72),
    (0x544340, (OPTION_ROWS * OPTION_ROW) as u32),
    (0x52508c, 4),
    (0x55a0c0, 1),
    (0x541e54, 1),
    (0x545ed8, 1),
    (0x545e7c, 1),
];
/// Zero marks a notice the version does not carry.
const KNOWN: &[(&str, [u32; 7])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [
            0x536288, 0x544340, 0x52508c, 0x55a0c0, 0x541e54, 0x545ed8, 0x545e7c,
        ],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [
            0x534280, 0x542208, 0x52308c, 0x5576a8, 0x53fdc8, 0x543ce4, 0x543c88,
        ],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [
            0x526240, 0x534198, 0x51a08c, 0x544928, 0, 0x535c64, 0x535c08,
        ],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [
            0x527250, 0x5350b0, 0x51b08c, 0x549968, 0, 0x536b40, 0x536ae4,
        ],
    ),
];
const fn anchor(root: usize, operand: u32, adjust: i32, hex: &str) -> Anchor {
    Anchor {
        root,
        operand,
        adjust,
        digest: digest(hex),
    }
}
/// Contexts taken from 1.4, and from older builds where those changed.
const ANCHORS: &[Anchor] = &[
    anchor(
        PALETTE,
        0x40c622,
        -56,
        "5cd08f9a9c5da70d08c10abe52bf8194a7bf7b897bbdac9a820f297c2b3984b6",
    ),
    anchor(
        PALETTE,
        0x40dbd4,
        -68,
        "e084eda31c9c25f011ef5b83e9ccfce93518cdd0c8cdab31f6542c4d47061bc2",
    ),
    anchor(
        OPTIONS,
        0x4a41bc,
        -8,
        "095de35456655dec7a386b5ca66364660d49c49739d4acb38fa6c68b17f4ea07",
    ),
    anchor(
        OPTIONS,
        0x4a41cc,
        -12,
        "97c03e4cf7c855df475c957e7f4995fa62f37e6314790123aa85f967129a9eeb",
    ),
    anchor(
        OPTIONS,
        0x49fcf1,
        -4,
        "590216a8e368ab7c6934880b99ef8f9dfcb16bbd9e59e0d605d04765aa62a0fb",
    ),
    anchor(
        OPTIONS,
        0x49fd0b,
        -20,
        "a6a4c8ef12f97c1baffa7ea201147e372348b2f6cdeae20db6760d7f4999f2d4",
    ),
    anchor(
        CAMERA,
        0x40cb83,
        0,
        "f7bbdd8b5c32b951c8bf8f655e7466d87bdb6b909ecd74bec7531d54495b4e0f",
    ),
    anchor(
        CAMERA,
        0x40cb96,
        0,
        "7e6adfaf93837d2b1ab199fef9976b97cd3f5ce21874f130906ca886cb152121",
    ),
    anchor(
        MISSING_TITLE,
        0x4e694d,
        0,
        "300e6774167d9790756f4db95e328bcbbabd4c9b7cff966f1782f025dd372ae7",
    ),
    anchor(
        MISSING_BODY,
        0x48d9bc,
        0,
        "a12ea7789fdb5a3c7636d1f0668c9447f8245821fca93ff0a7a3995fe7620d14",
    ),
    anchor(
        MISSING_BODY,
        0x48d3f8,
        0,
        "9391f2439e4a83a5fe2c82187a3acb662586d53dfda22a6849eda230781b7bff",
    ),
    anchor(
        INCOMPATIBLE_TITLE,
        0x4bc607,
        0,
        "c99c5e7384c564ef090d8ba67cb7bbb2f650dc474ea021fb27cf37377ca8ddf9",
    ),
    anchor(
        INCOMPATIBLE_TITLE,
        0x4b72c4,
        0,
        "d7b6249486bda9f6f6a69f7ec70bcd1f432aeb6c9accb9935de5bce1ca3ed1fc",
    ),
    anchor(
        INCOMPATIBLE_TITLE,
        0x4b8afb,
        0,
        "49731d1d009330af387f6992662d9aa935eb00fff415b51e0022d5ef18c15f35",
    ),
    anchor(
        INCOMPATIBLE_BODY,
        0x4bc618,
        0,
        "63da294345078e6913d8a8935657b87f5f00a15a7bf2816d1a44d7b9ef12555c",
    ),
    anchor(
        INCOMPATIBLE_BODY,
        0x4b72d5,
        0,
        "9d51cc71434d9f36aa52d0624e58de7bd3323feec3bedfa85d64bb0121ee7859",
    ),
    anchor(
        INCOMPATIBLE_BODY,
        0x4b8b0c,
        0,
        "92953f173558dce192854fabf6992d4f1cb1b6d63a3f266363e50b5cb00807a2",
    ),
];

type Candidates = [BTreeSet<u32>];

pub(super) fn extract_named(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let raw = image.raw();
    let fields = locate(raw, FIELDS, ANCHORS, Some(KNOWN));
    let fields = fields.as_deref().map_err(|reason| *reason);
    let at = |index: usize| {
        fields.and_then(|fields: &Candidates| single(fields.get(index).ok_or(Absence::Malformed)?))
    };
    add(
        builder,
        PANEL_COLORS,
        "Interface panel colors",
        at(PALETTE).and_then(|address| panel_colors(raw, address)),
    )?;
    add(
        builder,
        OBJECTIVE_OPTIONS,
        "Skirmish objective settings",
        at(OPTIONS).and_then(|address| objective_options(raw, address, &text_key(image))),
    )?;
    add(
        builder,
        STRATEGIC_CAMERA,
        "Strategic view",
        at(CAMERA).and_then(|address| camera(raw, address)),
    )?;
    add(
        builder,
        INCOMPATIBLE_SAVE_NOTICE,
        "Incompatible saved game notice",
        notice(raw, at(INCOMPATIBLE_TITLE), at(INCOMPATIBLE_BODY)),
    )?;
    add(
        builder,
        MISSING_LEVEL_NOTICE,
        "Missing saved level notice",
        notice(raw, at(MISSING_TITLE), at(MISSING_BODY)),
    )?;
    add(
        builder,
        CHARACTER_RECORDS,
        "Character portraits and colors",
        character_records(raw, &text_key(image)),
    )?;
    names::extract_named(raw, builder)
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

/// A table's native language row as the canonical key; zero is never a label.
fn text_key<'a>(image: &'a PeImage<'_>) -> impl Fn(u32) -> Result<u32, Absence> + 'a {
    |native| {
        (native != 0)
            .then(|| image.canonical_text_id(native))
            .filter(|&key| key < i32::MAX as u32)
            .ok_or(Absence::Malformed)
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn read<'a>(raw: &'a RawPe<'_>, address: u32, len: usize) -> Result<&'a [u8], Absence> {
    raw.at(UserVa(address), len).map_err(|_| Absence::Malformed)
}

fn panel_colors(raw: &RawPe<'_>, address: u32) -> Result<PanelColors, Absence> {
    let bytes = read(raw, address, 72)?;
    Ok(PanelColors {
        colors: std::array::from_fn(|i| word(bytes, i * 4)),
    })
}

fn objective_options(
    raw: &RawPe<'_>,
    address: u32,
    label: &dyn Fn(u32) -> Result<u32, Absence>,
) -> Result<ObjectiveOptions, Absence> {
    let row = |index: usize| -> Result<Rule, Absence> {
        let address = address
            .checked_add((index * OPTION_ROW) as u32)
            .ok_or(Absence::Malformed)?;
        let bytes = read(raw, address, OPTION_ROW)?;
        let rule = Rule {
            kind: word(bytes, 0) as i32,
            label: label(word(bytes, 4))?,
            minimum: word(bytes, 8),
            maximum: word(bytes, 12),
            step: word(bytes, 16),
            initial: word(bytes, 20),
        };
        (rule.minimum <= rule.maximum)
            .then_some(rule)
            .ok_or(Absence::Malformed)
    };
    let mut rows = (0..OPTION_ROWS).map(row).collect::<Result<Vec<_>, _>>()?;
    let kinds: BTreeSet<_> = rows.iter().map(|rule| rule.kind).collect();
    if kinds.len() != OPTION_ROWS || kinds.contains(&0) {
        return Err(Absence::Malformed);
    }
    // The following record belongs to the table only if it is the row for the
    // kind without a modifier; otherwise it is unrelated data.
    rows.extend(row(OPTION_ROWS).ok().filter(|rule| rule.kind == 0));
    Ok(ObjectiveOptions { rows })
}

fn camera(raw: &RawPe<'_>, address: u32) -> Result<StrategicCamera, Absence> {
    let eye_offset = f32::from_bits(word(read(raw, address, 4)?, 0));
    eye_offset
        .is_finite()
        .then_some(StrategicCamera { eye_offset })
        .ok_or(Absence::Malformed)
}

fn notice(
    raw: &RawPe<'_>,
    title: Result<u32, Absence>,
    body: Result<u32, Absence>,
) -> Result<Notice, Absence> {
    // A notice may span lines, so the shared single-line reader is only used
    // for the title.
    let body = body?;
    let mut text = Vec::new();
    for offset in 0..1024 {
        let byte = read(raw, body.checked_add(offset).ok_or(Absence::Malformed)?, 1)?[0];
        if byte == 0 {
            if text.is_empty() {
                return Err(Absence::Malformed);
            }
            return Ok(Notice {
                title: ntbs(raw, title?)?,
                body: text,
            });
        }
        text.push(byte);
    }
    Err(Absence::Malformed)
}

fn character_records(
    raw: &RawPe<'_>,
    label: &dyn Fn(u32) -> Result<u32, Absence>,
) -> Result<CharacterRecords, Absence> {
    let table = character_names::table(raw).map_err(|error| {
        if error.contains("ambiguous") {
            Absence::Ambiguous
        } else {
            Absence::Missing
        }
    })?;
    let rows = table
        .as_chunks::<40>()
        .0
        .iter()
        .map(|row| {
            Ok(CharacterRecord {
                name: TextKey(label(word(row, 0))?),
                description: TextKey(label(word(row, 4))?),
                color: word(row, 8),
                token: word(row, 16),
                portrait: word(row, 20),
                buttons: [word(row, 24), word(row, 28), word(row, 32)],
            })
        })
        .collect::<Result<Vec<_>, Absence>>()?;
    Ok(CharacterRecords {
        rows: rows.try_into().map_err(|_| Absence::Malformed)?,
    })
}

#[cfg(test)]
mod tests;

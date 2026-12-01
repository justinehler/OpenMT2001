//! Interface text literals and image collection name at 40a821, 4017d2,
//! 409ea5 and 4c0ef0. Only long masked code fingerprints and source positions
//! are retained; the strings and colours come from the user's file.
use super::{
    Anchor,
    contexts::digest,
    font_paths::{locate, ntbs, single},
};
use crate::{
    executable::raw_pe::RawPe,
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        interface::{IMAGE_COLLECTION, ImageCollection, TEXT_LITERALS, TextLiterals},
    },
};

/// Version format, separator, four colour words, image collection name.
const FIELDS: &[(u32, u32)] = &[(0x5333ac, 1), (0x533278, 1), (0x534ce8, 16), (0x54c8f8, 1)];
const KNOWN: &[(&str, [u32; 4])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x5333ac, 0x533278, 0x534ce8, 0x54c8f8],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x5313ac, 0x531278, 0x532ce8, 0x54a704],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x5233c8, 0x523288, 0x524d08, 0x53c534],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x5243ac, 0x524278, 0x525ce8, 0x53d410],
    ),
];
const ANCHORS: &[Anchor] = &[
    Anchor {
        root: 0,
        operand: 0x40a821,
        adjust: 0,
        digest: digest("55bb0555c6ebade6ad063e1e25d96167f903fbae37e13dbb0fba09fdac6a3e5c"),
    },
    Anchor {
        root: 0,
        operand: 0x40a821,
        adjust: 0,
        digest: digest("de39725913070821a2a3450d010a51d173aa7233c909a78a48b9c6e928286dc7"),
    },
    Anchor {
        root: 0,
        operand: 0x40a771,
        adjust: 0,
        digest: digest("465e14cf2a9081bdff351bc8ea0f2a5f7e80f0546e8f09bc046d5b8e5458fe85"),
    },
    Anchor {
        root: 0,
        operand: 0x40a701,
        adjust: 0,
        digest: digest("c0d63cc0f0b398bc335ed10959f79461bdb0225ef90071511b336f2c77ee30bf"),
    },
    Anchor {
        root: 1,
        operand: 0x4017d2,
        adjust: 0,
        digest: digest("8a79f88e1e0920e0a34760ccb5649b48456db476f9b14272f6ea6b62c6d9e77c"),
    },
    Anchor {
        root: 1,
        operand: 0x4017d2,
        adjust: 0,
        digest: digest("be32c2997f97c771516c261c2e6b197be3d32460a935a299244649387a848bb6"),
    },
    Anchor {
        root: 2,
        operand: 0x409ea5,
        adjust: 0,
        digest: digest("51d44876b76cd6428dedb94d1aade1aaacf4033b840321fec968e76762f8fb69"),
    },
    Anchor {
        root: 2,
        operand: 0x409d05,
        adjust: 0,
        digest: digest("7df16e327278877aad31156b31a40b9ffb794cdd4f8f2fc371855942fc301d58"),
    },
    Anchor {
        root: 3,
        operand: 0x4c0ef0,
        adjust: 0,
        digest: digest("b79343e85373dedd3039e69d688abae520ce23f7f0429bd1ac6ea3be1fed1f1f"),
    },
    Anchor {
        root: 3,
        operand: 0x4c0f89,
        adjust: 0,
        digest: digest("37ca3a24551d06d4dca118de90458ec4950d2d7ec48929aed90b1b7e0adda08a"),
    },
];

pub(super) fn extract_named(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        TEXT_LITERALS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Interface text literals")],
        vec![],
    )?;
    builder.declare(
        IMAGE_COLLECTION,
        SourceId(0),
        0,
        vec![Requirement::Optional("Interface image collection")],
        vec![],
    )?;
    let fields = locate(raw, FIELDS, ANCHORS, Some(KNOWN));
    match fields
        .as_ref()
        .map_err(|reason| *reason)
        .and_then(|fields| text_literals(raw, fields))
    {
        Ok(value) => builder.insert(TEXT_LITERALS, value, false)?,
        Err(reason) => builder.unavailable(TEXT_LITERALS, reason)?,
    }
    match fields
        .as_ref()
        .map_err(|reason| *reason)
        .and_then(|fields| image_collection(raw, fields))
    {
        Ok(value) => builder.insert(IMAGE_COLLECTION, value, false)?,
        Err(reason) => builder.unavailable(IMAGE_COLLECTION, reason)?,
    }
    Ok(())
}
type Candidates = [std::collections::BTreeSet<u32>];
fn position(fields: &Candidates, index: usize) -> Result<u32, Absence> {
    single(fields.get(index).ok_or(Absence::Malformed)?)
}
fn text_literals(raw: &RawPe<'_>, fields: &Candidates) -> Result<TextLiterals, Absence> {
    let words = raw
        .at(crate::executable::schema::UserVa(position(fields, 2)?), 16)
        .map_err(|_| Absence::Malformed)?;
    Ok(TextLiterals {
        // An unreadable label does not take the rest of the item with it; the
        // front end words an empty one itself.
        version: position(fields, 0)
            .and_then(|at| ntbs(raw, at))
            .unwrap_or_default(),
        space: ntbs(raw, position(fields, 1)?)?,
        colors: std::array::from_fn(|i| {
            u32::from_le_bytes(words[i * 4..i * 4 + 4].try_into().unwrap())
        }),
    })
}
fn image_collection(raw: &RawPe<'_>, fields: &Candidates) -> Result<ImageCollection, Absence> {
    Ok(ImageCollection {
        path: ntbs(raw, position(fields, 3)?)?,
    })
}
#[cfg(test)]
mod tests;

//! Font resource references at 4bd550/4c1380/4922e0. Only long masked
//! code fingerprints and source positions are retained; names come from the user.
use super::{Anchor, Evidence, Storage, contexts::digest, reference_fields};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        process::{BOARD_FONT_PATH, BoardFontPath, FONT_PATHS, FontPaths},
    },
};
use sha2::{Digest, Sha256};

const FIELDS: &[(u32, u32)] = &[
    (0x547430, 1),
    (0x547450, 1),
    (0x547470, 1),
    (0x54cb20, 1),
    (0x54cb08, 1),
    (0x54cae4, 1),
    (0x54cac4, 1),
    (0x54caa0, 1),
    (0x54ca84, 1),
    (0x54ca60, 1),
    (0x542324, 1),
];
const KNOWN: &[(&str, [u32; 11])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [
            0x547430, 0x547450, 0x547470, 0x54cb20, 0x54cb08, 0x54cae4, 0x54cac4, 0x54caa0,
            0x54ca84, 0x54ca60, 0x542324,
        ],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [
            0x54523c, 0x54525c, 0x54527c, 0x54a92c, 0x54a914, 0x54a8f0, 0x54a8d0, 0x54a8ac,
            0x54a890, 0x54a86c, 0x540234,
        ],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [
            0x53706c, 0x53708c, 0x5370ac, 0x53c75c, 0x53c744, 0x53c720, 0x53c700, 0x53c6dc,
            0x53c6c0, 0x53c69c, 0x5322a0,
        ],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [
            0x537f48, 0x537f68, 0x537f88, 0x53d638, 0x53d620, 0x53d5fc, 0x53d5dc, 0x53d5b8,
            0x53d59c, 0x53d578, 0x53319c,
        ],
    ),
];
// Whole initialized code sections also preserve the fast path when only
// headers or relocation directories were stripped. No short content digests.
const CODE_LAYOUTS: &[(usize, u32, usize, &str)] = &[
    (
        0,
        0x401000,
        1196032,
        "27c835cb2e59a8a13543619be3bec38df4ce257a4785de0f1e9faea8f1caaead",
    ),
    (
        1,
        0x401000,
        1187840,
        "ea04eb7860bec4fab2c3a5230835a2ba5c086cecc9afc6b85d27c6bb0fa475c8",
    ),
    (
        2,
        0x401000,
        1150976,
        "1c4c4beedb5cb36ef19684c00dc682bed4b9a937078b4e8e4312c3d8b071507c",
    ),
    (
        3,
        0x401000,
        1155072,
        "780c7f65b57b011e889e4e04790f7c96bac8cdbac4dd2df0204d0d013338d672",
    ),
];
// Alternative compiler contexts contribute all candidates. A second native
// target is ambiguity, even if its terminated string happens to agree.
const ANCHORS: &[Anchor] = &[
    Anchor {
        root: 0,
        operand: 0x4bd5cf,
        adjust: 0,
        digest: digest("b3b368165b195dc841ee462c91c9bfb1e4afac8171706ee226676d6dbe3f9aba"),
    },
    Anchor {
        root: 0,
        operand: 0x4bd634,
        adjust: 0,
        digest: digest("7e55fa43c0505ca75f528a6cb1b2ad9271d612f2863699582c70f3d8a59db676"),
    },
    Anchor {
        root: 1,
        operand: 0x4bd5b5,
        adjust: 0,
        digest: digest("68582b7b6166f0a62267d459907bf02b5daeba614b142ac5c92b2446e89f9570"),
    },
    Anchor {
        root: 1,
        operand: 0x4bd622,
        adjust: 0,
        digest: digest("6bd80b748a41f7ad839740aec74dda85bdf3738156bda1b8ec151e28d7d3f32e"),
    },
    Anchor {
        root: 2,
        operand: 0x4bd59b,
        adjust: 0,
        digest: digest("777ce7447562d50796bbf86c2b2c14bbeefaf59ae2ac0a5357f6fa9c4a1c2ed5"),
    },
    Anchor {
        root: 2,
        operand: 0x4bd610,
        adjust: 0,
        digest: digest("eb5be54d50129a7645569f0450777eb1f27a24f33bded95547285a9bb1e22500"),
    },
    Anchor {
        root: 3,
        operand: 0x4c1390,
        adjust: 0,
        digest: digest("3f14eecd21248cd6a3bf4ecc7ffeaa5fe5cc958f43e38fd9a334fca5e8984eea"),
    },
    Anchor {
        root: 4,
        operand: 0x4c13cb,
        adjust: 0,
        digest: digest("f028ae1f00c5ba12bf08d5f07ffd8d757969d86af28747dfaca4ada4b8064299"),
    },
    Anchor {
        root: 5,
        operand: 0x4c13ea,
        adjust: 0,
        digest: digest("7d248a4f29ca6de40972c5837c38af5fca595f21dd6149922dc46c5a6c581d36"),
    },
    Anchor {
        root: 6,
        operand: 0x4c1409,
        adjust: 0,
        digest: digest("58ac504eb299f4b9b887201919d23a17adbffbab9b082f3eca884a11310fd263"),
    },
    Anchor {
        root: 7,
        operand: 0x4c1428,
        adjust: 0,
        digest: digest("88f31dd06ee2aee73fe44472dd018a33b8b5eab805fda892cef25fbe303a4cbb"),
    },
    Anchor {
        root: 8,
        operand: 0x4c1447,
        adjust: 0,
        digest: digest("8e52593e19334b5da95453348e3cae2affa4c81c4696aa3082878765a27045a9"),
    },
    Anchor {
        root: 9,
        operand: 0x4c1466,
        adjust: 0,
        digest: digest("5d6b07c81a8b87f0af2e1bf4042251717b6ccc7d0c2db19b8986929448076fb9"),
    },
    Anchor {
        root: 10,
        operand: 0x4922f4,
        adjust: 0,
        digest: digest("653d618ff8dbd8142f4bb5291873a2a3eeb8be2f3953031fef2ac5a4386ecd73"),
    },
    Anchor {
        root: 10,
        operand: 0x49262c,
        adjust: 0,
        digest: digest("20ce004c8557a93d2e34de9f7cdc9e0c289047798087a6d18119807d860c45b5"),
    },
    Anchor {
        root: 10,
        operand: 0x48ff74,
        adjust: 0,
        digest: digest("27b1f826fa5616789cf2d7a88e49692c03cf701006ad2873079875443ff3bb04"),
    },
    Anchor {
        root: 10,
        operand: 0x4902a5,
        adjust: 0,
        digest: digest("ac9c32d0ff8817b775b8361f29dc4014436c8263a1084650f1bb351650a78a08"),
    },
    Anchor {
        root: 10,
        operand: 0x490964,
        adjust: 0,
        digest: digest("d21adfa9964e9802d0c825686964f56cc12b47a9ba7a737fae2b8702dd1ef285"),
    },
    Anchor {
        root: 10,
        operand: 0x490c95,
        adjust: 0,
        digest: digest("7bcfb5fe0acfe56857189b28a173d3ecd3c0a0caffae3c0f4b4246ebf249072a"),
    },
    Anchor {
        root: 5,
        operand: 0x4c024a,
        adjust: 0,
        digest: digest("72a69772b2cbe910e29abed3ac31fed39f54123d3a042f9f72bc86e55969b596"),
    },
    Anchor {
        root: 5,
        operand: 0x4bc01a,
        adjust: 0,
        digest: digest("d447e8fec327d7916e7b1fe7636523f371d6dd50a059717b4c1997cc28391feb"),
    },
    Anchor {
        root: 7,
        operand: 0x4bc058,
        adjust: 0,
        digest: digest("7b949a29172ae192ab3c71ccb68b2cab2f2d9e0d2c6b86cea9f8a7a819fd3485"),
    },
    Anchor {
        root: 8,
        operand: 0x4bc077,
        adjust: 0,
        digest: digest("2af2d178a083b78870958973fe05daf1d18abc258068f33b44953ac4ba610a55"),
    },
    Anchor {
        root: 9,
        operand: 0x4bc096,
        adjust: 0,
        digest: digest("0921349937f2e3bcd8af39dde8b3625b55687064178f21a328b9ef453e4d982f"),
    },
    Anchor {
        root: 5,
        operand: 0x4bd88a,
        adjust: 0,
        digest: digest("66ec16e8759599b1ef6f36b52337806b78b857d60a6e795fb603494f34ade4a9"),
    },
    Anchor {
        root: 7,
        operand: 0x4bd8c8,
        adjust: 0,
        digest: digest("33424f73665a44b570226503d2598104b9e0a7812327b27f5c9220debbfa9ac7"),
    },
    Anchor {
        root: 8,
        operand: 0x4bd8e7,
        adjust: 0,
        digest: digest("731dc143de7fa061ec28381685160184250a0280758623f1bb5072f701039262"),
    },
    Anchor {
        root: 9,
        operand: 0x4bd906,
        adjust: 0,
        digest: digest("dcdcd6823bb163e407c05575b6b2527c56583876b621f6ac0b5e3aacf5945984"),
    },
];
pub(super) fn extract_named(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        FONT_PATHS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Font resource paths")],
        vec![],
    )?;
    builder.declare(
        BOARD_FONT_PATH,
        SourceId(0),
        0,
        vec![Requirement::Optional("Board font resource path")],
        vec![],
    )?;
    let fields = locate(raw, FIELDS, ANCHORS, Some(KNOWN));
    match fields
        .as_ref()
        .map_err(|reason| *reason)
        .and_then(|fields| project(raw, fields))
    {
        Ok(value) => builder.insert(FONT_PATHS, value, false)?,
        Err(reason) => builder.unavailable(FONT_PATHS, reason)?,
    }
    match fields
        .as_ref()
        .map_err(|reason| *reason)
        .and_then(|fields| single(&fields[10]))
        .and_then(|address| ntbs(raw, address))
    {
        Ok(format) => builder.insert(BOARD_FONT_PATH, BoardFontPath { format }, false)?,
        Err(reason) => builder.unavailable(BOARD_FONT_PATH, reason)?,
    }
    Ok(())
}
/// Candidate positions for each of `references`: the reviewed positions for a
/// known file or code layout, otherwise those the code contexts point at.
/// `known` rows follow the build order of `CODE_LAYOUTS`; zero means the
/// position is left to the code contexts.
pub(super) fn locate<const N: usize>(
    raw: &RawPe<'_>,
    references: &[(u32, u32)],
    anchors: &[Anchor],
    known: Option<&[(&str, [u32; N])]>,
) -> Result<Vec<std::collections::BTreeSet<u32>>, Absence> {
    if let Some(known) = known {
        let hash: [u8; 32] = Sha256::digest(raw.file_bytes()).into();
        let mut positions = known
            .iter()
            .find(|(expected, _)| hash == digest(expected))
            .map(|(_, fields)| *fields);
        if positions.is_none() {
            for section in raw
                .sections()
                .iter()
                .filter(|section| section.characteristics & 0x2000_0000 != 0)
            {
                for &(index, start, len, expected) in CODE_LAYOUTS {
                    if section.raw.len == len
                        && raw.base().0.checked_add(section.rva) == Some(start)
                        && <[u8; 32]>::from(Sha256::digest(
                            raw.file_at(section.raw).map_err(|_| Absence::Malformed)?,
                        )) == digest(expected)
                    {
                        positions = Some(known[index].1);
                    }
                }
            }
        }
        if let Some(positions) = positions {
            let mut fields: Vec<std::collections::BTreeSet<u32>> = positions
                .into_iter()
                .map(|address| {
                    if address == 0 {
                        Default::default()
                    } else {
                        [address].into()
                    }
                })
                .collect();
            if fields.iter().any(|field| field.is_empty()) {
                let discovered = reference_fields(
                    raw,
                    references,
                    anchors,
                    Storage::Text,
                    Evidence::Alternatives,
                )
                .map_err(|_| Absence::Malformed)?;
                for (field, extra) in fields.iter_mut().zip(discovered) {
                    if field.is_empty() {
                        *field = extra;
                    }
                }
            }
            return Ok(fields);
        }
    }
    reference_fields(
        raw,
        references,
        anchors,
        Storage::Text,
        Evidence::Alternatives,
    )
    .map_err(|_| Absence::Malformed)
}
#[cfg(test)]
fn extract(raw: &RawPe<'_>) -> Result<FontPaths, Absence> {
    project(raw, &locate(raw, FIELDS, ANCHORS, Some(KNOWN))?)
}
#[cfg(test)]
fn discover(raw: &RawPe<'_>, anchors: &[Anchor]) -> Result<FontPaths, Absence> {
    project(raw, &locate::<11>(raw, FIELDS, anchors, None)?)
}
pub(super) fn single(field: &std::collections::BTreeSet<u32>) -> Result<u32, Absence> {
    if field.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    field.first().copied().ok_or(Absence::Missing)
}
fn project(
    raw: &RawPe<'_>,
    fields: &[std::collections::BTreeSet<u32>],
) -> Result<FontPaths, Absence> {
    let fields = fields.get(..10).ok_or(Absence::Malformed)?;
    if fields.iter().any(|field| field.len() > 1) {
        return Err(Absence::Ambiguous);
    }
    let addresses = fields.iter().map(single).collect::<Result<Vec<_>, _>>()?;
    read(raw, &addresses)
}
fn read(raw: &RawPe<'_>, addresses: &[u32]) -> Result<FontPaths, Absence> {
    let addresses = addresses.get(..10).ok_or(Absence::Malformed)?;
    let mut strings = addresses
        .iter()
        .map(|&at| ntbs(raw, at))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let mut next = || strings.next().ok_or(Absence::Malformed);
    Ok(FontPaths {
        collections: [next()?, next()?, next()?],
        language_format: next()?,
        table_stems: [next()?, next()?, next()?, next()?, next()?, next()?],
    })
}
pub(super) fn ntbs(raw: &RawPe<'_>, address: u32) -> Result<Vec<u8>, Absence> {
    // Stop at the real terminator and the containing initialized section. Never
    // retain a fixed read window's trailing strings or pointer neighbors.
    let rva = address
        .checked_sub(raw.base().0)
        .ok_or(Absence::Malformed)?;
    for section in raw.sections() {
        if section.characteristics & 0x2000_0000 != 0 {
            continue;
        }
        if let Some(offset) = rva.checked_sub(section.rva)
            && (offset as usize) < section.raw.len
        {
            let max = (section.raw.len - offset as usize).min(260);
            let bytes = raw
                .at(UserVa(address), max)
                .map_err(|_| Absence::Malformed)?;
            let end = bytes
                .iter()
                .position(|&b| b == 0)
                .ok_or(Absence::Malformed)?;
            if end == 0 || bytes[..end].iter().any(|b| b.is_ascii_control()) {
                return Err(Absence::Malformed);
            }
            return Ok(bytes[..end].to_vec());
        }
    }
    Err(Absence::Malformed)
}
#[cfg(test)]
mod tests;

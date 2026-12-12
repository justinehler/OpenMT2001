//! Verified raw families for a supplied executable. Only metadata lives here:
//! addresses, extents and schemas, never reference payloads or region digests.
//!
//! This is a fast path, not a list of admitted executables. `resolve` returns
//! `None` for other hashes so the caller can continue structural discovery.
//! It does not map registrations, native pointers, vtables or process sections.

use sha2::{Digest, Sha256};

use super::{
    raw_pe::RawPe,
    resolver::{Binding, BindingSource, Resolution, ResolveError},
    schema::*,
};

/// One independently checked, pointer-free raw region. Overlapping reads of
/// compatible data share a region; different table families retain boundaries.
#[derive(Clone, Copy, Debug)]
pub struct RawFamily {
    pub schema: Schema,
    pub source: SourceSpan,
}

#[derive(Debug)]
pub struct KnownBuild {
    pub sha256: [u8; 32],
    pub source_length: usize,
    pub schema_version: u16,
    pub families: &'static [RawFamily],
}

pub const V13: KnownBuild = KnownBuild {
    sha256: digest("91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928"),
    source_length: 1_568_810,
    schema_version: SCHEMA_VERSION,
    families: V13_FAMILIES,
};

pub const V10: KnownBuild = KnownBuild {
    sha256: digest("3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95"),
    source_length: 1_486_890,
    schema_version: SCHEMA_VERSION,
    families: &[],
};

pub fn find(sha256: &[u8; 32]) -> Option<&'static KnownBuild> {
    [&V13, &V10]
        .into_iter()
        .find(|build| build.sha256 == *sha256)
}

/// Scoped compatibility for legacy PeImage readers until their shared owner
/// is installed. Hashes identify whole files only; operands validate the value.
pub(crate) fn auction_retry(
    raw: &RawPe<'_>,
    bytes: &[u8],
) -> Result<Option<Binding>, ResolveError> {
    if bytes.len() != V10.source_length || raw.sha256() != V10.sha256 {
        return Ok(None);
    }
    super::derived::disc_auction_retry(raw).map(Some)
}

/// Select by the whole-file digest, then revalidate each source extent
/// and absence of loader pointer fields. Unknown hashes remain discoverable;
/// there is no fall-through to guessed section deltas or native-address reads.
pub fn resolve(bytes: &[u8]) -> Result<Option<Resolution>, ResolveError> {
    let hash: [u8; 32] = Sha256::digest(bytes).into();
    let Some(build) = find(&hash) else {
        return Ok(None);
    };
    if build.schema_version != SCHEMA_VERSION || build.source_length != bytes.len() {
        return Err(ResolveError::Malformed(
            "known metadata version or length".into(),
        ));
    }
    let raw = RawPe::parse(bytes).map_err(ResolveError::Malformed)?;
    if build.sha256 == V10.sha256 {
        return Resolution::new(vec![super::derived::disc_auction_retry(&raw)?], vec![]).map(Some);
    }
    resolve_families(&raw, build.families).map(Some)
}

pub(crate) fn resolve_raw(raw: &RawPe<'_>) -> Result<Option<Resolution>, ResolveError> {
    let hash = raw.sha256();
    let Some(build) = find(&hash) else {
        return Ok(None);
    };
    if build.schema_version != SCHEMA_VERSION || build.source_length != raw.file_bytes().len() {
        return Err(ResolveError::Malformed(
            "known metadata version or length".into(),
        ));
    }
    if build.sha256 == V10.sha256 {
        return Resolution::new(vec![super::derived::disc_auction_retry(raw)?], vec![]).map(Some);
    }
    resolve_families(raw, build.families).map(Some)
}

fn resolve_families(raw: &RawPe<'_>, families: &[RawFamily]) -> Result<Resolution, ResolveError> {
    let mut bindings = Vec::with_capacity(families.len());
    for family in families {
        if !raw.contains_source(family.source) {
            return Err(ResolveError::Malformed(
                "known family outside initialized section".into(),
            ));
        }
        let section = raw
            .sections()
            .iter()
            .find(|section| {
                family.source.offset.0 >= section.raw.offset.0
                    && family.source.offset.0 - section.raw.offset.0 < section.raw.len
            })
            .ok_or_else(|| ResolveError::Malformed("known family has no section".into()))?;
        let start = u64::from(raw.base().0)
            + u64::from(section.rva)
            + (family.source.offset.0 - section.raw.offset.0) as u64;
        let end = start + family.source.len as u64;
        if raw.relocations().iter().any(|relocation| {
            u64::from(relocation.address.0) < end && start < u64::from(relocation.address.0) + 4
        }) {
            return Err(ResolveError::Malformed(
                "raw family contains a native pointer field".into(),
            ));
        }
        bindings.push(Binding {
            schema: family.schema,
            source: BindingSource::Raw(family.source),
        });
    }
    let resolution = Resolution::new(bindings, vec![])?;
    resolution.validate_sources(raw)?;
    Ok(resolution)
}

const fn digest(hex: &str) -> [u8; 32] {
    const fn nibble(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("invalid metadata digest"),
        }
    }
    assert!(hex.len() == 64);
    let mut result = [0; 32];
    let mut i = 0;
    while i < 32 {
        result[i] = nibble(hex.as_bytes()[2 * i]) * 16 + nibble(hex.as_bytes()[2 * i + 1]);
        i += 1;
    }
    result
}

const fn family(id: u16, canonical: u32, len: u32, offset: usize, kind: SchemaKind) -> RawFamily {
    RawFamily {
        schema: Schema {
            id: SchemaId(id),
            span: CanonicalSpan {
                start: CanonicalVa(canonical),
                len,
            },
            kind,
        },
        source: SourceSpan {
            offset: FileOffset(offset),
            len: len as usize,
        },
    }
}

// The whole-file digest authenticates this fast-path metadata. Per-region
// digests are deliberately absent: short, low-variety inputs can be recovered
// from their digests. Original-backed tests compare user files directly.
//
// Schema IDs 0x1300..0x13ff belong to these raw families. Locations were checked
// independently in both files using whole-region equality and unique matching
// contexts with loader relocation slots masked. No report target offsets were
// used to locate them. Short equal cells alone were never identity anchors.
// The Locator palette is distinguished from its duplicate by eight references
// to each of its four fields (410657..41067a and 4121c1..4121e4 are two paths).
//
// Table dimensions come from their consumers. AI selection's last row contains
// the 53edb8 default; the last 53f0d0 strategy contains the 53fa18 default.
// Both aliases intentionally use subspans of the same compatible region.
//
// Excluded: registration instructions/immediates, pointer-bearing windows,
// whole-section copies, two unproved UI preimages (5608e8/560930), and four
// unavailable optional map-selector strings. These need their typed adapters.
const V13_FAMILIES: &[RawFamily] = &[
    // day commodity classes.
    family(
        0x1300,
        0x4739a4,
        31,
        0x073574,
        SchemaKind::Table {
            count: 31,
            stride: 1,
        },
    ),
    // night commodity classes.
    family(
        0x1301,
        0x4739cc,
        31,
        0x07359c,
        SchemaKind::Table {
            count: 31,
            stride: 1,
        },
    ),
    family(0x1302, 0x52501c, 248, 0x12301c, SchemaKind::Bytes),
    family(0x1303, 0x525150, 12, 0x123150, SchemaKind::Bytes),
    family(0x1304, 0x52516c, 4, 0x12316c, SchemaKind::Bytes),
    family(0x1305, 0x525178, 4, 0x123178, SchemaKind::Bytes),
    family(0x1306, 0x5251b8, 12, 0x1231b8, SchemaKind::Bytes),
    family(0x1307, 0x5251dc, 4, 0x1231dc, SchemaKind::Bytes),
    family(0x1308, 0x5251e8, 4, 0x1231e8, SchemaKind::Bytes),
    family(0x1309, 0x525210, 8, 0x123210, SchemaKind::Bytes),
    family(0x130a, 0x525248, 12, 0x123248, SchemaKind::Bytes),
    family(0x130b, 0x525958, 4, 0x123958, SchemaKind::Bytes),
    family(0x130c, 0x525af4, 4, 0x123af4, SchemaKind::Bytes),
    family(0x130d, 0x525b00, 20, 0x123b00, SchemaKind::Bytes),
    family(0x130e, 0x525b1c, 8, 0x123b1c, SchemaKind::Bytes),
    family(0x130f, 0x525b2c, 24, 0x123b2c, SchemaKind::Bytes),
    family(0x1310, 0x525b5c, 28, 0x123b5c, SchemaKind::Bytes),
    family(0x1311, 0x525ba4, 4, 0x123b94, SchemaKind::Bytes),
    family(0x1312, 0x525bac, 8, 0x123b9c, SchemaKind::Bytes),
    family(0x1313, 0x525bd0, 4, 0x123bc0, SchemaKind::Bytes),
    family(0x1314, 0x525bd8, 4, 0x123bc8, SchemaKind::Bytes),
    family(0x1315, 0x525c30, 4, 0x123c20, SchemaKind::Bytes),
    family(0x1316, 0x525c38, 16, 0x123c28, SchemaKind::Bytes),
    family(0x1317, 0x525c50, 8, 0x123c40, SchemaKind::Bytes),
    family(0x1318, 0x525c78, 4, 0x123c68, SchemaKind::Bytes),
    family(0x1319, 0x525c94, 4, 0x123c84, SchemaKind::Bytes),
    family(0x131a, 0x525ca0, 4, 0x123c90, SchemaKind::Bytes),
    family(0x131b, 0x525ca8, 4, 0x123c98, SchemaKind::Bytes),
    family(0x131c, 0x525cb0, 8, 0x123ca0, SchemaKind::Bytes),
    family(0x131d, 0x525cc0, 60, 0x123cb0, SchemaKind::Bytes),
    family(0x131e, 0x525d10, 20, 0x123d00, SchemaKind::Bytes),
    family(0x131f, 0x525d70, 4, 0x123d60, SchemaKind::Bytes),
    family(0x1320, 0x5265fc, 8, 0x1245e4, SchemaKind::Bytes),
    family(0x1321, 0x5267e0, 8, 0x1247c8, SchemaKind::Bytes),
    family(0x1322, 0x52aef0, 4, 0x128ed8, SchemaKind::Bytes),
    family(0x1323, 0x53322c, 332, 0x13122c, SchemaKind::Bytes),
    family(0x1324, 0x5333ac, 64, 0x1313ac, SchemaKind::Bytes),
    // people palette.
    family(
        0x1325,
        0x5336b0,
        12,
        0x1316b0,
        SchemaKind::Table {
            count: 3,
            stride: 4,
        },
    ),
    family(0x1326, 0x533848, 48, 0x131848, SchemaKind::Bytes),
    family(0x1327, 0x533a5c, 77, 0x131a5c, SchemaKind::Bytes),
    family(0x1328, 0x534200, 4, 0x132200, SchemaKind::Bytes),
    // event cards.
    family(
        0x1329,
        0x534208,
        1660,
        0x132208,
        SchemaKind::Table {
            count: 83,
            stride: 20,
        },
    ),
    family(0x132a, 0x5348e4, 18, 0x1328e4, SchemaKind::Bytes),
    family(0x132b, 0x5348f8, 18, 0x1328f8, SchemaKind::Bytes),
    family(0x132c, 0x5349ec, 26, 0x1329ec, SchemaKind::Bytes),
    family(0x132d, 0x534c50, 32, 0x132c50, SchemaKind::Bytes),
    family(0x132e, 0x534ce8, 16, 0x132ce8, SchemaKind::Bytes),
    family(0x132f, 0x534d70, 20, 0x132d70, SchemaKind::Bytes),
    family(0x1330, 0x535640, 204, 0x133640, SchemaKind::Bytes),
    family(0x1331, 0x535870, 27, 0x133870, SchemaKind::Bytes),
    // locator colors.
    family(
        0x1332,
        0x535920,
        16,
        0x133920,
        SchemaKind::Table {
            count: 4,
            stride: 4,
        },
    ),
    family(0x1333, 0x536288, 1024, 0x134280, SchemaKind::Bytes),
    // topology.
    family(
        0x1334,
        0x5366b8,
        7910,
        0x1346b0,
        SchemaKind::Table {
            count: 70,
            stride: 113,
        },
    ),
    // categories.
    family(
        0x1335,
        0x5385a0,
        4576,
        0x136598,
        SchemaKind::Table {
            count: 52,
            stride: 88,
        },
    ),
    // districts.
    family(
        0x1336,
        0x539780,
        720,
        0x137778,
        SchemaKind::Table {
            count: 12,
            stride: 60,
        },
    ),
    family(0x1337, 0x539a58, 80, 0x137a50, SchemaKind::Bytes),
    family(0x1338, 0x539b7c, 36, 0x137b74, SchemaKind::Bytes),
    family(0x1339, 0x539ba4, 32, 0x137b9c, SchemaKind::Bytes),
    family(0x133a, 0x539bc8, 388, 0x137bc0, SchemaKind::Bytes),
    family(0x133b, 0x53a004, 636, 0x137f5c, SchemaKind::Bytes),
    family(0x133c, 0x53a54c, 4, 0x1384a8, SchemaKind::Bytes),
    // movement defaults.
    family(
        0x133d,
        0x53a5c0,
        24,
        0x138518,
        SchemaKind::Table {
            count: 6,
            stride: 4,
        },
    ),
    family(0x133e, 0x53a5f4, 248, 0x13854c, SchemaKind::Bytes),
    family(0x133f, 0x53a70c, 52, 0x138664, SchemaKind::Bytes),
    family(0x1340, 0x53a760, 52, 0x1386b8, SchemaKind::Bytes),
    family(0x1341, 0x53a814, 4, 0x13876c, SchemaKind::Bytes),
    family(0x1342, 0x53a848, 256, 0x1387a0, SchemaKind::Bytes),
    // businesses.
    family(
        0x1343,
        0x53a960,
        5220,
        0x1388b8,
        SchemaKind::Table {
            count: 45,
            stride: 116,
        },
    ),
    family(0x1344, 0x53bdc4, 184, 0x139d1c, SchemaKind::Bytes),
    family(0x1345, 0x53be8c, 1, 0x139de4, SchemaKind::Bytes),
    // commodities.
    family(
        0x1346,
        0x53be98,
        896,
        0x139df0,
        SchemaKind::Table {
            count: 32,
            stride: 28,
        },
    ),
    family(0x1347, 0x53c218, 128, 0x13a170, SchemaKind::Bytes),
    family(0x1348, 0x53c310, 548, 0x13a268, SchemaKind::Bytes),
    family(0x1349, 0x53c55c, 2, 0x13a4b4, SchemaKind::Bytes),
    family(0x134a, 0x53c560, 2, 0x13a4b8, SchemaKind::Bytes),
    family(0x134b, 0x53c564, 2, 0x13a4bc, SchemaKind::Bytes),
    family(0x134c, 0x53c568, 2, 0x13a4c0, SchemaKind::Bytes),
    family(0x134d, 0x53c56c, 2, 0x13a4c4, SchemaKind::Bytes),
    family(0x134e, 0x53c570, 2, 0x13a4c8, SchemaKind::Bytes),
    family(0x134f, 0x53c574, 2, 0x13a4cc, SchemaKind::Bytes),
    family(0x1350, 0x53c578, 2, 0x13a4d0, SchemaKind::Bytes),
    family(0x1351, 0x53c57c, 2, 0x13a4d4, SchemaKind::Bytes),
    family(0x1352, 0x53c580, 2, 0x13a4d8, SchemaKind::Bytes),
    family(0x1353, 0x53c584, 2, 0x13a4dc, SchemaKind::Bytes),
    family(0x1354, 0x53c588, 2, 0x13a4e0, SchemaKind::Bytes),
    family(0x1355, 0x53c58c, 2, 0x13a4e4, SchemaKind::Bytes),
    family(0x1356, 0x53c590, 2, 0x13a4e8, SchemaKind::Bytes),
    family(0x1357, 0x53c594, 2, 0x13a4ec, SchemaKind::Bytes),
    family(0x1358, 0x53c598, 2, 0x13a4f0, SchemaKind::Bytes),
    family(0x1359, 0x53c59c, 2, 0x13a4f4, SchemaKind::Bytes),
    family(0x135a, 0x53c5a0, 2, 0x13a4f8, SchemaKind::Bytes),
    family(0x135b, 0x53c5a4, 2, 0x13a4fc, SchemaKind::Bytes),
    family(0x135c, 0x53c5a8, 2, 0x13a500, SchemaKind::Bytes),
    family(0x135d, 0x53c5ac, 2, 0x13a504, SchemaKind::Bytes),
    family(0x135e, 0x53c5b0, 2, 0x13a508, SchemaKind::Bytes),
    family(0x135f, 0x53c5b4, 2, 0x13a50c, SchemaKind::Bytes),
    family(0x1360, 0x53c5b8, 2, 0x13a510, SchemaKind::Bytes),
    family(0x1361, 0x53c5bc, 2, 0x13a514, SchemaKind::Bytes),
    family(0x1362, 0x53c5c0, 2, 0x13a518, SchemaKind::Bytes),
    family(0x1363, 0x53c5c4, 2, 0x13a51c, SchemaKind::Bytes),
    family(0x1364, 0x53c5c8, 2, 0x13a520, SchemaKind::Bytes),
    family(0x1365, 0x53c5cc, 2, 0x13a524, SchemaKind::Bytes),
    family(0x1366, 0x53c5d0, 2, 0x13a528, SchemaKind::Bytes),
    family(0x1367, 0x53c5d4, 2, 0x13a52c, SchemaKind::Bytes),
    family(0x1368, 0x53c5d8, 2, 0x13a530, SchemaKind::Bytes),
    family(0x1369, 0x53c5dc, 2, 0x13a534, SchemaKind::Bytes),
    family(0x136a, 0x53c5e0, 2, 0x13a538, SchemaKind::Bytes),
    family(0x136b, 0x53c5e4, 2, 0x13a53c, SchemaKind::Bytes),
    family(0x136c, 0x53c5e8, 2, 0x13a540, SchemaKind::Bytes),
    family(0x136d, 0x53c5ec, 2, 0x13a544, SchemaKind::Bytes),
    family(0x136e, 0x53c5f0, 2, 0x13a548, SchemaKind::Bytes),
    family(0x136f, 0x53c5f4, 2, 0x13a54c, SchemaKind::Bytes),
    family(0x1370, 0x53c5f8, 2, 0x13a550, SchemaKind::Bytes),
    family(0x1371, 0x53c5fc, 2, 0x13a554, SchemaKind::Bytes),
    family(0x1372, 0x53c600, 2, 0x13a558, SchemaKind::Bytes),
    family(0x1373, 0x53c604, 2, 0x13a55c, SchemaKind::Bytes),
    family(0x1374, 0x53c608, 2, 0x13a560, SchemaKind::Bytes),
    family(0x1375, 0x53c60c, 2, 0x13a564, SchemaKind::Bytes),
    family(0x1376, 0x53c610, 2, 0x13a568, SchemaKind::Bytes),
    family(0x1377, 0x53c614, 2, 0x13a56c, SchemaKind::Bytes),
    family(0x1378, 0x53c618, 2, 0x13a570, SchemaKind::Bytes),
    family(0x1379, 0x53c61c, 2, 0x13a574, SchemaKind::Bytes),
    family(0x137a, 0x53c620, 2, 0x13a578, SchemaKind::Bytes),
    family(0x137b, 0x53c624, 2, 0x13a57c, SchemaKind::Bytes),
    family(0x137c, 0x53c628, 2, 0x13a580, SchemaKind::Bytes),
    family(0x137d, 0x53c62c, 2, 0x13a584, SchemaKind::Bytes),
    family(0x137e, 0x53c630, 2, 0x13a588, SchemaKind::Bytes),
    family(0x137f, 0x53c634, 2, 0x13a58c, SchemaKind::Bytes),
    family(0x1380, 0x53c638, 2, 0x13a590, SchemaKind::Bytes),
    family(0x1381, 0x53c63c, 2, 0x13a594, SchemaKind::Bytes),
    family(0x1382, 0x53c640, 2, 0x13a598, SchemaKind::Bytes),
    family(0x1383, 0x53c644, 2, 0x13a59c, SchemaKind::Bytes),
    family(0x1384, 0x53c648, 2, 0x13a5a0, SchemaKind::Bytes),
    family(0x1385, 0x53c6ec, 34, 0x13a644, SchemaKind::Bytes),
    family(0x1386, 0x53c9dc, 24, 0x13a934, SchemaKind::Bytes),
    // script callback.
    family(0x1387, 0x53ca4c, 12, 0x13a9a4, SchemaKind::Bytes),
    // script callback.
    family(0x1388, 0x53ca58, 21, 0x13a9b0, SchemaKind::Bytes),
    // script callback.
    family(0x1389, 0x53ca70, 19, 0x13a9c8, SchemaKind::Bytes),
    family(0x138a, 0x53d224, 616, 0x13b17c, SchemaKind::Bytes),
    // ai selection.
    family(
        0x138b,
        0x53db40,
        5516,
        0x13ba98,
        SchemaKind::Table {
            count: 7,
            stride: 788,
        },
    ),
    // ai strategy.
    family(
        0x138c,
        0x53f0d0,
        2640,
        0x13d028,
        SchemaKind::Table {
            count: 10,
            stride: 264,
        },
    ),
    family(0x138d, 0x53fb20, 264, 0x13da78, SchemaKind::Bytes),
    // ai strategy business.
    family(
        0x138e,
        0x53fc28,
        1584,
        0x13db80,
        SchemaKind::Table {
            count: 6,
            stride: 264,
        },
    ),
    family(0x138f, 0x540258, 528, 0x13e1b0, SchemaKind::Bytes),
    // ai default finance.
    family(
        0x1390,
        0x540570,
        264,
        0x13e4c8,
        SchemaKind::Table {
            count: 66,
            stride: 4,
        },
    ),
    family(0x1391, 0x5414e4, 56, 0x13f43c, SchemaKind::Bytes),
    family(0x1392, 0x54188c, 112, 0x13f7e4, SchemaKind::Bytes),
    family(0x1393, 0x5419bc, 17, 0x13f914, SchemaKind::Bytes),
    family(0x1394, 0x541ae8, 28, 0x13fa40, SchemaKind::Bytes),
    family(0x1395, 0x541b08, 36, 0x13fa60, SchemaKind::Bytes),
    family(0x1396, 0x541b34, 32, 0x13fa8c, SchemaKind::Bytes),
    family(0x1397, 0x541b5c, 32, 0x13fab4, SchemaKind::Bytes),
    family(0x1398, 0x541b84, 32, 0x13fadc, SchemaKind::Bytes),
    family(0x1399, 0x541bac, 32, 0x13fb04, SchemaKind::Bytes),
    family(0x139a, 0x541bd4, 32, 0x13fb2c, SchemaKind::Bytes),
    family(0x139b, 0x541bfc, 32, 0x13fb54, SchemaKind::Bytes),
    family(0x139c, 0x541c24, 32, 0x13fb7c, SchemaKind::Bytes),
    family(0x139d, 0x541c4c, 32, 0x13fba4, SchemaKind::Bytes),
    family(0x139e, 0x541c74, 44, 0x13fbcc, SchemaKind::Bytes),
    family(0x139f, 0x541cb4, 17, 0x13fc0c, SchemaKind::Bytes),
    family(0x13a0, 0x541cc8, 18, 0x13fc20, SchemaKind::Bytes),
    family(0x13a1, 0x541cdc, 16, 0x13fc34, SchemaKind::Bytes),
    family(0x13a2, 0x541d0c, 17, 0x13fc64, SchemaKind::Bytes),
    family(0x13a3, 0x541e54, 71, 0x13fdc8, SchemaKind::Bytes),
    family(0x13a4, 0x541eac, 32, 0x13fe20, SchemaKind::Bytes),
    family(0x13a5, 0x542c20, 30, 0x140b30, SchemaKind::Bytes),
    family(0x13a6, 0x542c40, 14, 0x140b50, SchemaKind::Bytes),
    family(0x13a7, 0x542c50, 14, 0x140b60, SchemaKind::Bytes),
    family(0x13a8, 0x542c60, 14, 0x140b70, SchemaKind::Bytes),
    family(0x13a9, 0x542c70, 14, 0x140b80, SchemaKind::Bytes),
    family(0x13aa, 0x542c80, 14, 0x140b90, SchemaKind::Bytes),
    family(0x13ab, 0x542c90, 14, 0x140ba0, SchemaKind::Bytes),
    // objectives.
    family(
        0x13ac,
        0x544340,
        168,
        0x142208,
        SchemaKind::Table {
            count: 7,
            stride: 24,
        },
    ),
    family(0x13ad, 0x544ff8, 30, 0x142e08, SchemaKind::Bytes),
    family(0x13ae, 0x545018, 23, 0x142e28, SchemaKind::Bytes),
    family(0x13af, 0x545030, 63, 0x142e40, SchemaKind::Bytes),
    family(0x13b0, 0x545070, 26, 0x142e80, SchemaKind::Bytes),
    family(0x13b1, 0x54508c, 30, 0x142e9c, SchemaKind::Bytes),
    family(0x13b2, 0x5450d0, 27, 0x142ee0, SchemaKind::Bytes),
    family(0x13b3, 0x5450ec, 11, 0x142efc, SchemaKind::Bytes),
    family(0x13b4, 0x5450f8, 101, 0x142f08, SchemaKind::Bytes),
    family(0x13b5, 0x545160, 14, 0x142f70, SchemaKind::Bytes),
    family(0x13b6, 0x545170, 14, 0x142f80, SchemaKind::Bytes),
    family(0x13b7, 0x545180, 13, 0x142f90, SchemaKind::Bytes),
    family(0x13b8, 0x545190, 15, 0x142fa0, SchemaKind::Bytes),
    family(0x13b9, 0x5451a0, 15, 0x142fb0, SchemaKind::Bytes),
    family(0x13ba, 0x5451b0, 14, 0x142fc0, SchemaKind::Bytes),
    family(0x13bb, 0x5451dc, 13, 0x142fec, SchemaKind::Bytes),
    family(0x13bc, 0x5451ec, 13, 0x142ffc, SchemaKind::Bytes),
    family(0x13bd, 0x5451fc, 34, 0x14300c, SchemaKind::Bytes),
    family(0x13be, 0x545220, 58, 0x143030, SchemaKind::Bytes),
    family(0x13bf, 0x5452a0, 228, 0x1430b0, SchemaKind::Bytes),
    family(0x13c0, 0x545568, 16, 0x143378, SchemaKind::Bytes),
    family(0x13c1, 0x545588, 96, 0x143398, SchemaKind::Bytes),
    family(0x13c2, 0x5455f0, 100, 0x143400, SchemaKind::Bytes),
    family(0x13c3, 0x545d1c, 40, 0x143b28, SchemaKind::Bytes),
    family(0x13c4, 0x545e7c, 89, 0x143c88, SchemaKind::Bytes),
    family(0x13c5, 0x545ed8, 18, 0x143ce4, SchemaKind::Bytes),
    // material mask.
    family(
        0x13c6,
        0x54605c,
        45,
        0x143e68,
        SchemaKind::Table {
            count: 45,
            stride: 1,
        },
    ),
    family(0x13c7, 0x5461e4, 26516, 0x143ff0, SchemaKind::Bytes),
    family(0x13c8, 0x54c9c4, 384, 0x14a7d0, SchemaKind::Bytes),
    // stars.
    family(
        0x13c9,
        0x54cda8,
        9344,
        0x14abb0,
        SchemaKind::Table {
            count: 584,
            stride: 16,
        },
    ),
    family(0x13ca, 0x5513bc, 888, 0x14f1d8, SchemaKind::Bytes),
    family(0x13cb, 0x5519a0, 656, 0x14f7bc, SchemaKind::Bytes),
    family(0x13cc, 0x552374, 2560, 0x150194, SchemaKind::Bytes),
    // reset transform.
    family(
        0x13cd,
        0x559730,
        48,
        0x156d18,
        SchemaKind::Table {
            count: 12,
            stride: 4,
        },
    ),
    family(0x13ce, 0x55a0c0, 9, 0x1576a8, SchemaKind::Bytes),
];

#[cfg(test)]
mod tests;

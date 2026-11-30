//! Named N1 products extracted from the player's file. The N0 store can retain
//! these products directly; this module owns no cache or parallel data store.
use super::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan},
};
use crate::pe::PeImage;
use sha2::{Digest, Sha256};

pub mod map_names;
pub mod topology;

pub const CATEGORY_CATALOG: &str = "world.category_catalog";
pub const DISTRICT_CATALOG: &str = "world.district_catalog";
pub const BOARD_STYLES: &str = "world.board_styles";

pub use super::text::NativeTextRow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub label: NativeTextRow,
    pub district: u8,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryCatalog {
    pub rows: [Category; 52],
    pub sentinel_is_utility: Option<bool>,
    // Preserve the initial-condition fields exactly until that family's typed
    // migration. These bytes never become an address-keyed game-facing API.
    encoded: Vec<u8>,
}
impl CategoryCatalog {
    pub(crate) fn encoded(&self) -> &[u8] {
        &self.encoded
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct District {
    pub name: String,
    pub pavement: u32,
    pub text: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DistrictCatalog {
    pub rows: [District; 12],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardStyles {
    pub names: [String; 12],
    pub category_districts: [u8; 52],
    pub pavement: [u32; 12],
    pub text: [u32; 12],
}

impl PeImage<'_> {
    pub fn world_topology(&self) -> Result<topology::Topology, String> {
        topology::extract(self.raw())
    }
    pub fn world_map_names(&self) -> Result<&map_names::MapNames, String> {
        self.map_names
            .get_or_init(|| map_names::MapNames::extract(self.raw()))
            .as_ref()
            .map_err(Clone::clone)
    }
    pub fn world_category_catalog(&self) -> Result<CategoryCatalog, String> {
        category_catalog(self.raw())
    }
    pub fn world_district_catalog(&self) -> Result<DistrictCatalog, String> {
        district_catalog(self.raw())
    }
    pub fn world_board_styles(&self) -> Result<BoardStyles, String> {
        board_styles(self.raw())
    }
}

/// Original 449bd9 uses 52 88-byte descriptors; 436ba0/436e70 use
/// twelve 60-byte district rows. Counts, encodings and relationships identify
/// whole families, never a copied name, short signature or guessed delta.
pub fn category_catalog(raw: &RawPe<'_>) -> Result<CategoryCatalog, String> {
    let mut catalog = locate(raw, CATEGORY_CATALOG, 52 * 88, 0, decode_categories, true)?;
    catalog.sentinel_is_utility = sentinel_is_utility(raw, &catalog).ok();
    Ok(catalog)
}
pub fn district_catalog(raw: &RawPe<'_>) -> Result<DistrictCatalog, String> {
    locate(raw, DISTRICT_CATALOG, 12 * 60, 1, decode_districts, true)
}
pub fn board_styles(raw: &RawPe<'_>) -> Result<BoardStyles, String> {
    let categories = category_catalog(raw)?;
    let districts = district_catalog(raw)?;
    Ok(BoardStyles {
        names: std::array::from_fn(|i| districts.rows[i].name.clone()),
        category_districts: categories.rows.map(|row| row.district),
        pavement: districts.rows.each_ref().map(|row| row.pavement),
        text: districts.rows.map(|row| row.text),
    })
}

/// Four signed category identities at +0x2c in each district record.
pub(crate) fn group_membership(
    raw: &RawPe<'_>,
) -> Result<crate::game_data::world::GroupMembership, String> {
    fn decode(bytes: &[u8]) -> Option<crate::game_data::world::GroupMembership> {
        decode_districts(bytes)?;
        let categories = std::array::from_fn(|i| {
            std::array::from_fn(|j| word(&bytes[i * 60 + 0x2c + j * 4..]) as i32)
        });
        categories
            .iter()
            .flatten()
            .all(|id| (-1..52).contains(id))
            .then_some(crate::game_data::world::GroupMembership { categories })
    }
    locate(raw, "world.group_membership", 12 * 60, 1, decode, true)
}

/// The -1 query aliases the byte before the first category. Retain that
/// source-backed predicate too, without exposing a native address to AI.
pub(crate) fn sentinel_is_utility(
    raw: &RawPe<'_>,
    catalog: &CategoryCatalog,
) -> Result<bool, String> {
    let mut found = None;
    for section in raw.sections() {
        let bytes = raw.file_at(section.raw)?;
        for (offset, row) in bytes.windows(catalog.encoded().len()).enumerate() {
            if row == catalog.encoded() {
                if found.is_some() {
                    return Err("world.category_sentinel: ambiguous".into());
                }
                let value = *bytes
                    .get(
                        offset
                            .checked_sub(84)
                            .ok_or("world.category_sentinel: missing")?,
                    )
                    .ok_or("world.category_sentinel: missing")?;
                found = Some(matches!(value, 10 | 11));
            }
        }
    }
    found.ok_or_else(|| "world.category_sentinel: missing".into())
}

// Whole-file identities and source offsets are metadata, not payload signatures.
// All four offsets are independently checked by the private source oracle.
const KNOWN: [(&str, [usize; 2]); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x128548, 0x129728],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x129568, 0x12a748],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x136598, 0x137778],
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x1385a0, 0x139780],
    ),
];

fn locate<T>(
    raw: &RawPe<'_>,
    name: &str,
    len: usize,
    family: usize,
    decode: fn(&[u8]) -> Option<T>,
    fast: bool,
) -> Result<T, String> {
    if fast {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        if let Some((_, offsets)) = KNOWN.iter().find(|(known, _)| *known == hash) {
            let source = SourceSpan {
                offset: FileOffset(offsets[family]),
                len,
            };
            if raw.contains_source(source)
                && let Ok(bytes) = raw.file_at(source)
                && let Some(product) = decode(bytes)
            {
                return Ok(product);
            }
            // Invalid metadata falls through to the same bounded discovery.
        }
    }
    discovery_bound(raw, name)?;
    let mut found = None;
    for section in raw.sections() {
        let bytes = raw.file_at(section.raw)?;
        for candidate in bytes.windows(len) {
            if let Some(product) = decode(candidate) {
                if found.is_some() {
                    return Err(format!("city dependency {name}: ambiguous"));
                }
                found = Some(product);
            }
        }
    }
    found.ok_or_else(|| format!("city dependency {name}: missing or malformed"))
}

fn discovery_bound(raw: &RawPe<'_>, name: &str) -> Result<(), String> {
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |n, section| n.checked_add(section.raw.len))
        .is_none_or(|len| len > 64 * 1024 * 1024)
    {
        return Err(format!(
            "city dependency {name}: discovery size bound exceeded"
        ));
    }
    Ok(())
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
fn identifier(bytes: &[u8]) -> Option<&str> {
    let end = bytes.iter().position(|&byte| byte == 0)?;
    let name = bytes.get(..end)?;
    if name.is_empty()
        || !name
            .iter()
            .all(|byte| byte.is_ascii_graphic() || *byte == b' ')
    {
        return None;
    }
    std::str::from_utf8(name).ok()
}
fn decode_categories(bytes: &[u8]) -> Option<CategoryCatalog> {
    if bytes.len() != 52 * 88 {
        return None;
    }
    // The name occupies +5..+0x28; following fields are mutable initial data.
    for row in bytes.as_chunks::<88>().0 {
        if word(row) == 0 || row[4] >= 12 {
            return None;
        }
        identifier(&row[5..0x28])?;
        if row[0x2c..]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|field| !f32::from_bits(word(field)).is_finite())
        {
            return None;
        }
    }
    let rows: [Category; 52] = bytes
        .as_chunks::<88>()
        .0
        .iter()
        .map(|row| {
            Some(Category {
                label: NativeTextRow(word(row)),
                district: row[4],
                name: identifier(&row[5..0x28])?.to_owned(),
            })
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    // An empty/filler run cannot establish a catalogue identity.
    if rows.iter().all(|row| row.district == rows[0].district) {
        return None;
    }
    if rows.iter().all(|row| row.name == rows[0].name) {
        return None;
    }
    Some(CategoryCatalog {
        sentinel_is_utility: None,
        rows,
        encoded: bytes.to_vec(),
    })
}
fn decode_districts(bytes: &[u8]) -> Option<DistrictCatalog> {
    if bytes.len() != 12 * 60 {
        return None;
    }
    for row in bytes.as_chunks::<60>().0 {
        // Both fields are packed ARGB words, not pointers. Names terminate
        // before the trailing group metadata at +0x28.
        if row[3] != 0xff || row[7] != 0xff {
            return None;
        }
        identifier(&row[8..0x28])?;
    }
    let rows: [District; 12] = bytes
        .as_chunks::<60>()
        .0
        .iter()
        .map(|row| {
            Some(District {
                name: identifier(&row[8..0x28])?.to_owned(),
                pavement: word(row),
                text: word(&row[4..]),
            })
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    for (i, row) in rows.iter().enumerate() {
        if rows[..i].iter().any(|other| other.name == row.name) {
            return None;
        }
    }
    Some(DistrictCatalog { rows })
}

#[cfg(any(test, feature = "test-support"))]
pub mod testing;

#[cfg(test)]
mod tests;

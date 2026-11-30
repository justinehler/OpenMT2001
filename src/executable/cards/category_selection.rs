//! 4768f0 admission predicate. Match individual instruction forms, follow the
//! input's branches, and evaluate its operands against the discovered catalog.
use crate::{
    executable::{
        instruction_shape::matches, raw_pe::RawPe, schema::UserVa, world::CategoryCatalog,
    },
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        cards::{CATEGORY_SELECTION, CategorySelection},
        world::CATEGORY_CATALOG,
    },
    pe::PeImage,
};
use sha2::{Digest, Sha256};

const POSITIONS: [usize; 4] = [0x75b7c, 0x75c3c, 0x764cc, 0x768fc];

fn branch(code: &[u8], at: usize) -> Option<usize> {
    let displacement = i8::from_le_bytes([*code.get(at + 1)?]);
    at.checked_add(2)?
        .checked_add_signed(isize::from(displacement))
}

fn candidate(
    raw: &RawPe<'_>,
    code: &[u8],
    at: usize,
    catalog: &CategoryCatalog,
) -> Option<CategorySelection> {
    // MOV r8,[index*scale+disp32]; TEST r32,r32; JE; CMP r32,imm8;
    // JLE; CMP r32,imm8; JLE. Every immediate and address is source data.
    if !matches(code, at, 0x8a, 255, Some((0xc7, 4)), 7)
        || code.get(at + 2)? & 7 != 5
        || !matches(code, at + 7, 0x85, 255, Some((0xc0, 0xc0)), 2)
        || !matches(code, at + 9, 0x74, 255, None, 2)
        || !matches(code, at + 11, 0x83, 255, Some((0xf8, 0xf8)), 3)
        || !matches(code, at + 14, 0x7e, 255, None, 2)
        || !matches(code, at + 16, 0x83, 255, Some((0xf8, 0xf8)), 3)
        || !matches(code, at + 19, 0x7e, 255, None, 2)
    {
        return None;
    }
    let register = (code[at + 1] >> 3) & 7;
    // Low byte registers only; the same zero-extended register is tested and
    // compared. Its zeroing XOR immediately precedes the byte load.
    if register >= 4
        || at < 2
        || !matches(code, at - 2, 0x33, 255, Some((0xc0, 0xc0)), 2)
        || code[at - 1] != 0xc0 | (register * 9)
        || code[at + 8] != 0xc0 | (register * 9)
        || code[at + 12] & 7 != register
        || code[at + 17] & 7 != register
    {
        return None;
    }
    let no = branch(code, at + 14)?;
    let yes = branch(code, at + 9)?;
    if no != at + 21
        || branch(code, at + 19)? != yes
        || !matches(code, no, 0x32, 255, Some((0xc0, 0xc0)), 2)
        || code[no + 1] != 0xc0 | (register * 9)
        || !matches(code, no + 2, 0xc3, 255, None, 1)
        || yes != no + 3
        || !matches(code, yes, 0xb0, 0xf8, None, 2)
        || code[yes] & 7 != register
        || !matches(code, yes + 2, 0xc3, 255, None, 1)
    {
        return None;
    }
    let address = u32::from_le_bytes(code[at + 3..at + 7].try_into().ok()?);
    // The source operand must name the district field of this exact catalog.
    let table = address.checked_sub(4)?;
    if raw.at(UserVa(table), 52 * 88).ok()? != catalog.encoded() {
        return None;
    }
    let lower = i32::from(code[at + 13] as i8);
    let upper = i32::from(code[at + 18] as i8);
    let result = code[yes + 1] != 0;
    Some(CategorySelection {
        blocked: catalog.rows.each_ref().map(|category| {
            let district = i32::from(category.district);
            (district == 0 || (district > lower && district <= upper)) && result
        }),
    })
}

pub(super) fn discover(
    raw: &RawPe<'_>,
    catalog: &CategoryCatalog,
    fast: bool,
) -> Result<(CategorySelection, usize), Absence> {
    if fast {
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        if let Some(index) = super::KNOWN.iter().position(|(id, _)| *id == hash) {
            let offset = POSITIONS[index];
            if let Some(section) = raw
                .sections()
                .iter()
                .find(|s| offset >= s.raw.offset.0 && offset < s.raw.offset.0 + s.raw.len)
            {
                let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
                if let Some(product) = candidate(raw, code, offset - section.raw.offset.0, catalog)
                {
                    return Ok((product, offset));
                }
            }
        }
    }
    if raw
        .sections()
        .iter()
        .try_fold(0usize, |size, section| size.checked_add(section.raw.len))
        .is_none_or(|size| size > 64 * 1024 * 1024)
    {
        return Err(Absence::Malformed);
    }
    let mut found = None;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for at in 2..code.len() {
            if let Some(product) = candidate(raw, code, at, catalog) {
                if found.is_some() {
                    return Err(Absence::Ambiguous);
                }
                found = Some((product, section.raw.offset.0 + at));
            }
        }
    }
    found.ok_or(Absence::Missing)
}

pub(crate) fn register(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        CATEGORY_SELECTION,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card targeting")],
        vec![CATEGORY_CATALOG.id()],
    )?;
    let product = super::super::world::category_catalog(image.raw())
        .map_err(|_| Absence::DependencyMissing)
        .and_then(|catalog| discover(image.raw(), &catalog, true).map(|(product, _)| product));
    match product {
        Ok(product) => builder.insert(CATEGORY_SELECTION, product, true),
        Err(reason) => builder.unavailable(CATEGORY_SELECTION, reason),
    }
}

#[cfg(test)]
pub(super) mod tests;

//! Language symbols and commodity names recovered from supplied code/data roles.
use std::{collections::BTreeSet, sync::OnceLock};

use super::*;

/// A supplied script symbol and its row in that executable's language bank.
/// The symbol is the semantic key: native_id must not index a canonical bank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageBinding {
    pub name: Vec<u8>,
    pub native_id: u32,
}

/// Families resolve independently: optional language symbols cannot prevent a
/// commodity client (or the block/business decoder) from loading.
#[derive(Default)]
pub struct Names {
    pub(crate) callbacks: OnceLock<Result<crate::executable::script_names::Bindings, String>>,
    languages: OnceLock<Result<Vec<LanguageBinding>, String>>,
    demand: OnceLock<Result<Vec<Vec<u8>>, String>>,
}

impl Names {
    pub fn languages(&self, raw: &RawPe<'_>) -> Result<&[LanguageBinding], String> {
        self.languages
            .get_or_init(|| discover_languages(raw))
            .as_ref()
            .map(Vec::as_slice)
            .map_err(Clone::clone)
    }

    /// Index is the commodity role; the final entry is the residential demand
    /// role, as consumed by 0x471760. Names remain owned by the supplied file.
    pub fn demand(&self, raw: &RawPe<'_>) -> Result<&[Vec<u8>], String> {
        self.demand
            .get_or_init(|| discover_demand(raw))
            .as_ref()
            .map(Vec::as_slice)
            .map_err(Clone::clone)
    }
}

fn bounded_sections(raw: &RawPe<'_>) -> Result<(), String> {
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |n, section| n.checked_add(section.raw.len));
    if total.is_none_or(|total| total > MAX_CODE * 2) {
        return Err("name discovery section bound exceeded".into());
    }
    Ok(())
}

pub fn discover_languages(raw: &RawPe<'_>) -> Result<Vec<LanguageBinding>, String> {
    bounded_sections(raw)?;
    let mut found = None;
    // 0x4dc6f5..0x4dce89 in 1.4: a complete numeric family, immediately
    // following a different (function) binder. Split by graph, never by a
    // native address, name contents, numeric row range or whole-file digest.
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        let bytes = raw.file_at(section.raw)?;
        let start = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or("code address overflow")?;
        let mut offset = 0;
        let mut calls = Vec::new();
        while offset < bytes.len() {
            let call = numeric_call(&bytes[offset..], UserVa(start + offset as u32));
            if let Some((call, len)) = call {
                if calls
                    .last()
                    .is_some_and(|previous: &Call| previous.graph != call.graph)
                {
                    language_run(raw, &calls, &mut found)?;
                    calls.clear();
                }
                calls.push(call);
                if calls.len() > MAX_RECORDS {
                    return Err("language registration run bound exceeded".into());
                }
                offset += len;
            } else {
                if bytes[offset] != 0x90 {
                    language_run(raw, &calls, &mut found)?;
                    calls.clear();
                }
                offset += 1;
            }
        }
        language_run(raw, &calls, &mut found)?;
    }
    found.ok_or_else(|| "missing language registration family".into())
}

fn language_run(
    raw: &RawPe<'_>,
    calls: &[Call],
    found: &mut Option<Vec<LanguageBinding>>,
) -> Result<(), String> {
    if calls.len() != 97 {
        return Ok(());
    }
    let Some(candidate) = validate_window(
        raw,
        calls,
        NumericSpec {
            count: 97,
            values: NumericValues::Integers,
        },
    )?
    else {
        return Ok(());
    };
    if found.is_some() {
        return Err("ambiguous language registration family".into());
    }
    *found = Some(
        candidate
            .entries
            .into_iter()
            .map(|entry| LanguageBinding {
                name: entry.name.to_vec(),
                native_id: entry.value,
            })
            .collect(),
    );
    Ok(())
}

pub fn discover_demand(raw: &RawPe<'_>) -> Result<Vec<Vec<u8>>, String> {
    bounded_sections(raw)?;
    let mut found = None;
    // 1.4's 0x4706e0 table is the unique complete 33-role array of pointers
    // to name-return stubs. The first 32 roles are also used by residents.
    for section in raw.sections() {
        let bytes = raw.file_at(section.raw)?;
        let start = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or("table address overflow")?;
        let mut offset = (4 - start % 4) as usize % 4;
        while offset + 33 * 4 <= bytes.len() {
            let table = UserVa(start + offset as u32);
            let Ok(names) = name_table(raw, table, 33) else {
                offset += 4;
                continue;
            };
            // An interior slice of a longer family is not this role array.
            if (offset >= 4 && name_table(raw, UserVa(table.0 - 4), 1).is_ok())
                || (offset + 34 * 4 <= bytes.len()
                    && name_table(raw, UserVa(table.0 + 33 * 4), 1).is_ok())
            {
                offset += 4;
                continue;
            }
            if names.iter().copied().collect::<BTreeSet<_>>().len() != names.len() {
                return Err("conflicting commodity name roles".into());
            }
            if found.is_some() {
                return Err("ambiguous commodity name family".into());
            }
            found = Some(names.into_iter().map(<[u8]>::to_vec).collect());
            offset += 33 * 4;
        }
    }
    found.ok_or_else(|| "missing commodity name family".into())
}

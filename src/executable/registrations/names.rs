//! Language symbols and commodity names recovered from supplied code/data roles.
use std::{collections::BTreeSet, sync::OnceLock};

use super::*;

mod language_locations;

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
    if let Some((start, count)) = language_locations::known(raw) {
        return language_at(raw, start, count);
    }
    discover_languages_structural(raw)
}

pub(super) fn discover_languages_structural(
    raw: &RawPe<'_>,
) -> Result<Vec<LanguageBinding>, String> {
    let mut found = None;
    // The final startup family follows a function registration on the same
    // receiver, switches to the numeric binder and ends at RET. Reference
    // starts: 1.0 0x4d6935, 1.2 0x4d84d5, 1.3 0x4db555, 1.4 0x4dc6f5.
    // Counts differ; neither symbol contents nor native row values identify it.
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
        let mut calls: Vec<Call> = Vec::new();
        let mut predecessor = None;
        while offset < bytes.len() {
            let call = numeric_call(&bytes[offset..], UserVa(start + offset as u32));
            if let Some((call, len)) = call {
                if let Some(previous) = calls.last()
                    && previous.graph != call.graph
                {
                    predecessor = Some(*previous);
                    calls.clear();
                }
                calls.push(call);
                if calls.len() > MAX_RECORDS {
                    return Err("language registration run bound exceeded".into());
                }
                offset += len;
            } else {
                if bytes[offset] != 0x90 {
                    if bytes[offset] == 0xc3 {
                        language_run(raw, &calls, predecessor, &mut found)?;
                    }
                    calls.clear();
                    predecessor = None;
                }
                offset += 1;
            }
        }
    }
    found.ok_or_else(|| "missing language registration family".into())
}

fn language_run(
    raw: &RawPe<'_>,
    calls: &[Call],
    predecessor: Option<Call>,
    found: &mut Option<Vec<LanguageBinding>>,
) -> Result<(), String> {
    let Some(first) = calls.first() else {
        return Ok(());
    };
    let Some(previous) = predecessor else {
        return Ok(());
    };
    if previous.graph.receiver != first.graph.receiver
        || previous.graph.binder == first.graph.binder
        || !section_has(raw, previous.graph.binder, EXECUTE)
        || raw.at(previous.graph.binder, 1).is_err()
        || !section_has(raw, UserVa(previous.bits), EXECUTE)
        || raw.at(UserVa(previous.bits), 1).is_err()
    {
        return Ok(());
    }
    let Some(candidate) = validate_window(
        raw,
        calls,
        NumericSpec {
            count: calls.len(),
            values: NumericValues::Integers,
        },
    )?
    else {
        return Ok(());
    };
    // This catalogue binds distinct symbols to distinct text rows. Other
    // terminal startup constants reuse numeric values and are not text rows.
    if candidate
        .entries
        .iter()
        .map(|entry| entry.value)
        .collect::<BTreeSet<_>>()
        .len()
        != candidate.entries.len()
    {
        return Ok(());
    }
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

// Authenticated whole-file metadata is only a shortcut. Still validate the
// predecessor, every numeric call/name, binder roles and terminal boundary.
fn language_at(
    raw: &RawPe<'_>,
    start: UserVa,
    count: usize,
) -> Result<Vec<LanguageBinding>, String> {
    let before = start.0.checked_sub(20).ok_or("language start underflow")?;
    let (previous, len) = numeric_call(raw.at(UserVa(before), 20)?, UserVa(before))
        .ok_or("missing language predecessor")?;
    if len != 20 {
        return Err("incorrect language predecessor extent".into());
    }
    let mut calls = Vec::with_capacity(count);
    let mut address = start;
    for _ in 0..count {
        let (call, len) = numeric_call(raw.at(address, 20)?, address)
            .ok_or("malformed known language registration")?;
        calls.push(call);
        address = UserVa(
            address
                .0
                .checked_add(len as u32)
                .ok_or("language address overflow")?,
        );
    }
    if raw.at(address, 1)? != [0xc3] {
        return Err("missing known language terminal boundary".into());
    }
    let mut found = None;
    language_run(raw, &calls, Some(previous), &mut found)?;
    found.ok_or_else(|| "invalid known language family".into())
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

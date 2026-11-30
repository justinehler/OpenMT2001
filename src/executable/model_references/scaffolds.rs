//! The construction scaffold models (4bdc10): twelve loads of one call into
//! consecutive handles. Positions and names come from the player's file, so
//! every copy is searched the same way.
use super::{EXECUTE, RawPe, WRITE, is_section, resource_name, word};
use crate::game_data::{
    Absence, Requirement, SourceId, StoreBuilder,
    presentation::{SCAFFOLD_MODELS, ScaffoldModels},
};

const SLOTS: usize = 12;
const HANDLE: u32 = 16;
/// Shapes that share a model: the first and seventh, the fifth and eleventh.
const SHARED: [(usize, usize); 2] = [(0, 6), (4, 10)];

pub(in crate::executable) fn extract(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
) -> Result<(), String> {
    builder.declare(
        SCAFFOLD_MODELS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Construction scaffolds")],
        vec![],
    )?;
    match find(raw) {
        Ok(paths) => builder.insert(SCAFFOLD_MODELS, ScaffoldModels { paths }, false),
        Err(reason) => builder.unavailable(SCAFFOLD_MODELS, reason),
    }
}

/// One `PUSH flag; PUSH handle; PUSH name; [store]; CALL loader` at `at`.
struct Load {
    handle: u32,
    name: u32,
    loader: u32,
    end: usize,
}

fn load(code: &[u8], base: u32, mut at: usize) -> Option<Load> {
    // The caller may drop earlier arguments between two loads.
    if code.get(at..at + 2) == Some(&[0x83, 0xc4]) {
        at += 3;
    }
    // The first argument is a flag, either clear or set.
    if *code.get(at)? != 0x6a
        || *code.get(at + 1)? > 1
        || *code.get(at + 2)? != 0x68
        || *code.get(at + 7)? != 0x68
    {
        return None;
    }
    let handle = word(code, at + 3)?;
    let name = word(code, at + 8)?;
    at += 12;
    // A store of a constant through a register may precede the first call.
    if *code.get(at)? == 0xc7 && code.get(at + 1)? & 0xf8 == 0x80 {
        at += 10;
    }
    if *code.get(at)? != 0xe8 {
        return None;
    }
    let end = at + 5;
    let loader = base
        .checked_add(u32::try_from(end).ok()?)?
        .wrapping_add(word(code, at + 1)?);
    Some(Load {
        handle,
        name,
        loader,
        end,
    })
}

fn run(raw: &RawPe<'_>, code: &[u8], base: u32, start: usize) -> Option<[String; SLOTS]> {
    let first = load(code, base, start)?;
    if !is_section(raw, first.loader, 1, EXECUTE)
        || !is_section(raw, first.handle, HANDLE * SLOTS as u32, WRITE)
    {
        return None;
    }
    let mut paths = Vec::with_capacity(SLOTS);
    let mut at = start;
    for slot in 0..SLOTS as u32 {
        let next = load(code, base, at)?;
        if next.loader != first.loader || next.handle != first.handle.checked_add(slot * HANDLE)? {
            return None;
        }
        paths.push(resource_name(raw, next.name)?);
        at = next.end;
    }
    // A longer run of handles is some other family.
    if load(code, base, at)
        .is_some_and(|next| first.handle.checked_add(SLOTS as u32 * HANDLE) == Some(next.handle))
    {
        return None;
    }
    let repeated = |a: usize, b: usize| paths[a] == paths[b];
    let distinct: std::collections::BTreeSet<_> = paths.iter().collect();
    if !SHARED.iter().all(|&(a, b)| repeated(a, b)) || distinct.len() != SLOTS - SHARED.len() {
        return None;
    }
    paths.try_into().ok()
}

fn find(raw: &RawPe<'_>) -> Result<[String; SLOTS], Absence> {
    let mut found = None;
    let mut total = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|section| section.characteristics & EXECUTE != 0)
    {
        total = total.saturating_add(section.raw.len);
        if total > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        let base = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or(Absence::Malformed)?;
        for start in 0..code.len() {
            // A run begins with a load itself, not with the argument cleanup.
            if code[start] != 0x6a {
                continue;
            }
            if let Some(paths) = run(raw, code, base, start)
                && found.replace(paths).is_some()
            {
                return Err(Absence::Ambiguous);
            }
        }
    }
    found.ok_or(Absence::Missing)
}

#[cfg(test)]
mod tests;

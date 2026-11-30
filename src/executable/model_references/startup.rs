//! Startup scene registrations, in the order that decides texture cache hits and
//! atlas placement. Names are read from the supplied executable; code is only
//! matched by instruction shape and registration relationships.
use super::{
    EXECUTE, RawPe, auction, header, is_section, resource_name, routine, static_models, word,
};
use crate::executable::instruction_shape::matches;
use crate::game_data::{
    Absence, Requirement, SourceId, StoreBuilder,
    presentation::{FACADE_FALLBACK, FacadeFallback, STARTUP_SCENE, StartupScene},
};
use std::collections::BTreeSet;

pub(in crate::executable) fn extract(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
) -> Result<(), String> {
    builder.declare(
        STARTUP_SCENE,
        SourceId(0),
        0,
        vec![Requirement::Optional("Scene textures")],
        vec![],
    )?;
    match scene(raw) {
        Ok(value) => builder.insert(STARTUP_SCENE, value, false)?,
        Err(reason) => builder.unavailable(STARTUP_SCENE, reason)?,
    }
    builder.declare(
        FACADE_FALLBACK,
        SourceId(0),
        0,
        vec![Requirement::Optional("Fallback building facades")],
        vec![],
    )?;
    match fallback(raw) {
        Ok(value) => builder.insert(FACADE_FALLBACK, value, false),
        Err(reason) => builder.unavailable(FACADE_FALLBACK, reason),
    }
}

/// Executable sections with the user address of their first byte.
fn code<'a>(raw: &'a RawPe<'_>) -> Result<Vec<(u32, &'a [u8])>, Absence> {
    let mut total = 0usize;
    let mut sections = Vec::new();
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        total = total
            .checked_add(section.raw.len)
            .ok_or(Absence::Malformed)?;
        if total > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
        let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        sections.push((raw.base().0 + section.rva, bytes));
    }
    Ok(sections)
}

fn only<T: Ord>(values: BTreeSet<T>) -> Result<T, Absence> {
    if values.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    values.into_iter().next().ok_or(Absence::Missing)
}

fn names<const N: usize>(
    raw: &RawPe<'_>,
    sources: impl IntoIterator<Item = u32>,
) -> Result<[String; N], Absence> {
    sources
        .into_iter()
        .map(|source| resource_name(raw, source).ok_or(Absence::Malformed))
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| Absence::Malformed)
}

fn scene(raw: &RawPe<'_>) -> Result<StartupScene, Absence> {
    let [details, industrial, landscape] = static_models::groups(raw)?;
    let (furniture, players) = auction::locate(raw)?;
    let map = static_models::strategic_models(raw)?.map;
    let industrial: [String; 8] = names(raw, industrial.iter().map(|r| r.source))?;
    let tutor = tutor(raw, details[0].target)?;
    let tree_trunk = tree_trunk(raw, details[0].target, &industrial)?;
    let buildings = buildings(raw, details[0].target, &map)?;
    Ok(StartupScene {
        furniture,
        players,
        details: names(raw, details.iter().map(|r| r.source))?,
        map,
        landscape: names(raw, landscape.iter().map(|r| r.source))?,
        tutor,
        industrial,
        buildings,
        tree_trunk,
        collections: collections(raw)?,
    })
}

/// The tutor's three models have a registration routine of their own.
fn tutor(raw: &RawPe<'_>, loader: u32) -> Result<[String; 3], Absence> {
    let mut candidates = BTreeSet::new();
    for (start, bytes) in code(raw)? {
        for (offset, window) in bytes.windows(39).enumerate() {
            if header(window).is_none() {
                continue;
            }
            let Some(found) = routine(raw, start + offset as u32) else {
                continue;
            };
            if found.transfers.is_empty()
                && found.records.len() == 3
                && found.records.iter().enumerate().all(|(i, r)| {
                    r.target == loader
                        && r.flag == 0
                        && Some(r.handle) == found.records[0].handle.checked_add(i as u32 * 16)
                })
            {
                candidates.insert(
                    found
                        .records
                        .into_iter()
                        .map(|r| r.path)
                        .collect::<Vec<_>>(),
                );
            }
        }
    }
    only(candidates)?.try_into().map_err(|_| Absence::Malformed)
}

/// The startup routine registers one model after its industrial group without
/// returning in between: the tree trunk.
fn tree_trunk(raw: &RawPe<'_>, loader: u32, industrial: &[String]) -> Result<String, Absence> {
    let calls = loader_calls(raw, loader)?;
    let sections = code(raw)?;
    let returns = |from: u32, to: u32| {
        sections.iter().any(|&(start, bytes)| {
            let range = from.wrapping_sub(start) as usize..to.wrapping_sub(start) as usize;
            bytes
                .get(range)
                .is_some_and(|gap| gap.windows(2).any(|w| w == [0xc3, 0x90]))
        })
    };
    let mut candidates = BTreeSet::new();
    for run in calls.windows(industrial.len() + 1) {
        let (group, next) = run.split_at(industrial.len());
        let (last, trunk) = (&group[group.len() - 1], &next[0]);
        if group.iter().map(|call| &call.1).eq(industrial)
            && trunk.0 - last.0 < 128
            && !returns(last.0, trunk.0)
        {
            candidates.insert(trunk.1.clone());
        }
    }
    only(candidates)
}

/// Calls of the model loader, each with the resource name pushed before it.
fn loader_calls(raw: &RawPe<'_>, loader: u32) -> Result<Vec<(u32, String)>, Absence> {
    let mut calls = Vec::new();
    for (start, bytes) in code(raw)? {
        let mut previous = 0;
        for offset in 0..bytes.len().saturating_sub(4) {
            if bytes[offset] != 0xe8
                || word(bytes, offset + 1).map(|d| (start + offset as u32 + 5).wrapping_add(d))
                    != Some(loader)
            {
                continue;
            }
            let name = (previous.max(offset.saturating_sub(96))..offset.saturating_sub(4))
                .rev()
                .filter(|&at| bytes[at] == 0x68)
                .find_map(|at| resource_name(raw, word(bytes, at + 1)?));
            if let Some(name) = name {
                calls.push((start + offset as u32, name));
            }
            previous = offset + 5;
        }
    }
    Ok(calls)
}

/// Building meshes register through computed handles, so they are the run of
/// loader calls that follows the last registration of the city map.
fn buildings(raw: &RawPe<'_>, loader: u32, map: &str) -> Result<Vec<String>, Absence> {
    let calls = loader_calls(raw, loader)?;
    let last = calls
        .iter()
        .rposition(|(_, name)| name == map)
        .ok_or(Absence::Missing)?;
    let mut previous = calls[last].0;
    let run: Vec<_> = calls[last + 1..]
        .iter()
        .take_while(|(at, _)| {
            let near = at - previous < 384;
            previous = *at;
            near
        })
        .map(|(_, name)| name.clone())
        .collect();
    if run.is_empty() || run.len() > 256 {
        return Err(Absence::Malformed);
    }
    Ok(run)
}

/// The world texture routine loads six distinct collections; the building,
/// water and facade collections are its first three.
fn collections(raw: &RawPe<'_>) -> Result<[String; 3], Absence> {
    let mut candidates = BTreeSet::new();
    for (start, bytes) in code(raw)? {
        // Collection loads grouped by routine: (loader, call distance, name).
        let mut routines: Vec<Vec<(u32, usize, u32)>> = vec![Vec::new()];
        let mut previous = 0;
        for offset in 0..bytes.len().saturating_sub(24) {
            if bytes[offset] != 0x68 {
                continue;
            }
            // Look for the call first: reading a name is the slower test.
            let Some(call) = (offset + 5..offset + 16).find(|&at| bytes[at] == 0xe8) else {
                continue;
            };
            let (Some(source), Some(displacement)) =
                (word(bytes, offset + 1), word(bytes, call + 1))
            else {
                continue;
            };
            let target = (start + call as u32 + 5).wrapping_add(displacement);
            if !is_section(raw, target, 1, EXECUTE)
                || !resource_name(raw, source)
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".gtd"))
            {
                continue;
            }
            // A return followed by padding ends the preceding routine.
            if bytes[previous..offset]
                .windows(3)
                .any(|w| w == [0xc3, 0x90, 0x90])
            {
                routines.push(Vec::new());
            }
            previous = offset;
            if let Some(routine) = routines.last_mut() {
                routine.push((target, call - offset, source));
            }
        }
        for routine in routines {
            if routine.len() == 6
                && routine
                    .iter()
                    .all(|r| (r.0, r.1) == (routine[0].0, routine[0].1))
                && routine.iter().map(|r| r.2).collect::<BTreeSet<_>>().len() == 6
            {
                candidates.insert([routine[0].2, routine[1].2, routine[2].2]);
            }
        }
    }
    names(raw, only(candidates)?)
}

/// The facade cache fill substitutes one literal handle for an empty slot.
fn fallback(raw: &RawPe<'_>) -> Result<FacadeFallback, Absence> {
    let mut candidates = BTreeSet::new();
    for (_, bytes) in code(raw)? {
        for offset in 64..bytes.len() {
            if let Some(register) = substitution(&bytes[offset..])
                && let Some(handle) = (offset - 64..offset - 4)
                    .rev()
                    .find(|&at| bytes[at] == 0xb8 + register)
                    .and_then(|at| word(bytes, at + 1))
            {
                candidates.insert(handle);
            }
        }
    }
    Ok(FacadeFallback {
        handle: only(candidates)?,
    })
}

/// Load a cached handle, keep it if set, else store a held register in both the
/// cache and the output. Returns that register.
fn substitution(c: &[u8]) -> Option<u8> {
    // MOV r,[index*4+table]; TEST r,r; MOV [out],r; JNE; MOV [index*4+table],f;
    // MOV [out],f.
    if !matches(c, 0, 0x8b, 0xff, Some((0xc7, 0x04)), 7)
        || !matches(c, 7, 0x85, 0xff, Some((0xc0, 0xc0)), 2)
        || !matches(c, 9, 0x89, 0xff, Some((0xc0, 0x00)), 2)
        || !matches(c, 11, 0x75, 0xff, None, 2)
        || !matches(c, 13, 0x89, 0xff, Some((0xc7, 0x04)), 7)
        || !matches(c, 20, 0x89, 0xff, Some((0xc0, 0x00)), 2)
    {
        return None;
    }
    let loaded = c[1] >> 3 & 7;
    let held = c[14] >> 3 & 7;
    (c[2] & 0xc7 == 0x85
        && c[2] == c[15]
        && word(c, 3)? == word(c, 16)?
        && c[8] == 0xc0 | loaded << 3 | loaded
        && c[10] >> 3 & 7 == loaded
        && c[21] >> 3 & 7 == held
        && c[21] & 7 == c[10] & 7
        && held != loaded)
        .then_some(held)
}

#[cfg(test)]
mod tests;

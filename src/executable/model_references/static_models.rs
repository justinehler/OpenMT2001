//! Static model roles are identified by registration order and handle aliases.
//! Operands and resource names are always read from the supplied executable.
use super::{EXECUTE, RawPe, WRITE, is_section, resource_name, word};
use crate::game_data::{
    Absence, Requirement, SourceId, StoreBuilder,
    presentation::{STATIC_MODELS, STRATEGIC_MODELS, StaticModels, StrategicModels},
};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Registration {
    pub(super) handle: u32,
    pub(super) source: u32,
    pub(super) target: u32,
}

pub(in crate::executable) fn extract(
    raw: &RawPe<'_>,
    builder: &mut StoreBuilder,
) -> Result<(), String> {
    builder.declare(
        STATIC_MODELS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Static city details")],
        vec![],
    )?;
    match locate(raw) {
        Ok(models) => builder.insert(STATIC_MODELS, models, false)?,
        Err(reason) => builder.unavailable(STATIC_MODELS, reason)?,
    }
    builder.declare(
        STRATEGIC_MODELS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Strategic map")],
        vec![],
    )?;
    match strategic_models(raw) {
        Ok(models) => builder.insert(STRATEGIC_MODELS, models, false),
        Err(reason) => builder.unavailable(STRATEGIC_MODELS, reason),
    }
}

pub(super) fn groups(raw: &RawPe<'_>) -> Result<[Vec<Registration>; 3], Absence> {
    let mut groups: [BTreeSet<Vec<Registration>>; 3] = std::array::from_fn(|_| BTreeSet::new());
    let mut total = 0usize;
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
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for offset in 0..code.len() {
            let Some((rows, _)) = registrations(
                raw,
                &code[offset..],
                raw.base().0 + section.rva + offset as u32,
            ) else {
                continue;
            };
            let Some(family) = classify(&rows) else {
                continue;
            };
            if rows.iter().any(|r| resource_name(raw, r.source).is_none()) {
                continue;
            }
            // Landscape registrations occur both inline and out of line. Only
            // references to the same source objects are equivalent evidence.
            groups[family].insert(rows);
        }
    }
    if groups.iter().any(|g| g.len() > 1) {
        return Err(Absence::Ambiguous);
    }
    if groups.iter().any(|g| g.is_empty()) {
        return Err(Absence::Missing);
    }
    let mut selected = Vec::new();
    for group in groups {
        selected.push(group.into_iter().next().ok_or(Absence::Missing)?);
    }
    selected.try_into().map_err(|_| Absence::Malformed)
}
fn locate(raw: &RawPe<'_>) -> Result<StaticModels, Absence> {
    let [mixed, industrial, landscape] = groups(raw)?.map(|rows| {
        rows.into_iter()
            .map(|r| resource_name(raw, r.source).ok_or(Absence::Malformed))
            .collect::<Result<Vec<_>, _>>()
    });
    let (mixed, industrial, landscape) = (mixed?, industrial?, landscape?);
    let mut paths = vec![mixed[15].clone(), mixed[16].clone()];
    paths.extend([0, 1, 4, 5, 6, 2, 3].map(|row| industrial[row].clone()));
    paths.extend(landscape);
    Ok(StaticModels {
        paths: paths.try_into().map_err(|_| Absence::Malformed)?,
    })
}

pub(super) fn strategic_models(raw: &RawPe<'_>) -> Result<StrategicModels, Absence> {
    let [mixed, _, landscape] = groups(raw)?;
    let pavement = resource_name(raw, mixed[20].source).ok_or(Absence::Malformed)?;
    let mut maps = BTreeSet::new();
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for offset in 0..code.len() {
            let start = raw.base().0 + section.rva + offset as u32;
            let Some((rows, end)) = registrations(raw, &code[offset..], start) else {
                continue;
            };
            if rows.len() != 1 || rows[0].target != landscape[0].target {
                continue;
            }
            // The map is registered just before the inline landscape group.
            for next in end..(end + 128).min(code.len() - offset) {
                let Some((following, _)) =
                    registrations(raw, &code[offset + next..], start + next as u32)
                else {
                    continue;
                };
                if following == landscape && resource_name(raw, rows[0].source).is_some() {
                    maps.insert(rows[0].source);
                }
            }
        }
    }
    if maps.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let map = resource_name(raw, maps.into_iter().next().ok_or(Absence::Missing)?)
        .ok_or(Absence::Malformed)?;
    Ok(StrategicModels { map, pavement })
}

fn classify(rows: &[Registration]) -> Option<usize> {
    if rows.is_empty() || rows.iter().any(|r| r.target != rows[0].target) {
        return None;
    }
    let stride =
        |a: usize, b: usize, distance| rows[a].handle.checked_add(distance) == Some(rows[b].handle);
    match rows.len() {
        // 4bdc10: twelve scenery rows, subway LOD aliases and two separate
        // street-light slots, then the pavement/underground/road registrations.
        24 if (1..12).all(|i| stride(0, i, i as u32 * 16))
            && rows[0].source == rows[6].source
            && rows[4].source == rows[10].source
            && rows[13].handle == rows[14].handle
            && rows[21].handle == rows[22].handle
            && (1..4).all(|i| stride(15, 15 + i, i as u32 * 16)) =>
        {
            Some(0)
        }
        // Seven industrial handles followed by the separate smoke registration.
        8 if (1..7).all(|i| stride(0, i, i as u32 * 16)) && !stride(0, 7, 7 * 16) => Some(1),
        // The first landscape slot is separated from the remaining seven.
        8 if stride(0, 1, 80) && (2..8).all(|i| stride(1, i, (i - 1) as u32 * 16)) => Some(2),
        _ => None,
    }
}

/// Decode one straight-line registration block. No immediate or displacement
/// is a signature. Register-pushed flags are unused by this product.
pub(super) fn registrations(
    raw: &RawPe<'_>,
    code: &[u8],
    start: u32,
) -> Option<(Vec<Registration>, usize)> {
    use crate::executable::instruction_shape::matches;
    if !matches!(code.first()?, 0x50..=0x57 | 0x68 | 0x6a) {
        return None;
    }
    let code = &code[..code.len().min(4096)];
    let mut at = 0;
    let mut args = Vec::new();
    let mut rows = Vec::new();
    let mut stack = 0u32;
    let mut complete = None;
    while at < code.len() {
        let mut len = 0;
        match code[at] {
            0x50..=0x57 if args.is_empty() => {
                args.push(0);
                stack += 4;
                len = 1;
            }
            0x6a => {
                args.push(i32::from(*code.get(at + 1)? as i8) as u32);
                stack += 4;
                len = 2;
            }
            0x68 => {
                args.push(word(code, at + 1)?);
                stack += 4;
                len = 5;
            }
            0xe8 if args.len() == 3 => {
                let target = start
                    .checked_add(at as u32)?
                    .checked_add(5)?
                    .wrapping_add(word(code, at + 1)?);
                if !is_section(raw, args[1], 16, WRITE) || !is_section(raw, target, 1, EXECUTE) {
                    return None;
                }
                rows.push(Registration {
                    handle: args[1],
                    source: args[2],
                    target,
                });
                args.clear();
                len = 5;
            }
            0xa1 if is_section(raw, word(code, at + 1)?, 4, WRITE) => {
                len = 5;
            }
            0x8b if matches(code, at, 0x8b, 0xff, Some((0xc7, 0x05)), 6)
                && is_section(raw, word(code, at + 2)?, 4, WRITE) =>
            {
                len = 6;
            }
            0xc7 if matches(code, at, 0xc7, 0xff, Some((0xf8, 0x80)), 10) => {
                len = 10;
            }
            0x83 if matches(code, at, 0x83, 0xff, Some((0xff, 0xc4)), 3) && args.is_empty() => {
                stack = stack.checked_sub(u32::from(code[at + 2]))?;
                len = 3;
                if stack == 0 {
                    complete = Some((rows.clone(), at + 3));
                }
            }
            _ => {}
        }
        if len == 0 {
            break;
        }
        at += len;
        if args.len() > 3 || rows.len() > 24 {
            break;
        }
    }
    complete
}

#[cfg(test)]
mod tests;

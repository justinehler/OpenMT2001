use super::*;
use crate::game_data::Absence;
use static_models::{Registration, registrations};

/// The four room furniture models and the thirty player models: ten seated at
/// the auction, then the twenty shown with results.
pub(super) fn locate(raw: &RawPe<'_>) -> Result<([String; 4], [String; 30]), Absence> {
    let map_error = |error: String| {
        if error.contains("ambiguous") {
            Absence::Ambiguous
        } else {
            Absence::Missing
        }
    };
    let players = select(raw, Family::Players).map_err(map_error)?;
    let mut candidates = BTreeSet::<Vec<Registration>>::new();
    let mut size = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        size = size
            .checked_add(section.raw.len)
            .ok_or(Absence::Malformed)?;
        if size > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for offset in 0..code.len() {
            let start = raw.base().0 + section.rva + offset as u32;
            let Some((rows, end)) = registrations(raw, &code[offset..], start) else {
                continue;
            };
            if rows.len() != 4
                || !rows.iter().enumerate().all(|(i, r)| {
                    r.target == players[0].target
                        && Some(r.handle) == rows[0].handle.checked_add(i as u32 * 16)
                })
            {
                continue;
            }
            let Some(next) = code.get(offset + end..) else {
                continue;
            };
            if next.first() != Some(&0xe8) {
                continue;
            }
            let Some(displacement) = word(next, 1) else {
                continue;
            };
            let target = start
                .wrapping_add(end as u32)
                .wrapping_add(5)
                .wrapping_add(displacement);
            // Furniture registration immediately calls the player catalogue.
            let Some(callee) = routine(raw, target) else {
                continue;
            };
            if !matches_family(&callee, Family::Players)
                || callee
                    .records
                    .iter()
                    .zip(&players)
                    .any(|(a, b)| a.handle != b.handle || a.path != b.path)
            {
                continue;
            }
            if rows.iter().all(|r| resource_name(raw, r.source).is_some()) {
                candidates.insert(rows);
            }
        }
    }
    if candidates.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let furniture = candidates.into_iter().next().ok_or(Absence::Missing)?;
    let furniture = furniture
        .iter()
        .map(|r| resource_name(raw, r.source).ok_or(Absence::Malformed))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        furniture.try_into().map_err(|_| Absence::Malformed)?,
        players
            .iter()
            .map(|r| r.path.clone())
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| Absence::Malformed)?,
    ))
}

#[cfg(test)]
mod tests;

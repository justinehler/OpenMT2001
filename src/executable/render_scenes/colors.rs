use super::*;
use crate::game_data::presentation::{CharacterArt, MarkerColors, OwnerColors};

fn unique(values: BTreeSet<u32>) -> Result<u32, Absence> {
    if values.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    values.into_iter().next().ok_or(Absence::Missing)
}
pub(super) fn owners(raw: &RawPe<'_>) -> Result<OwnerColors, Absence> {
    decode_owners(raw, owner_table(raw)?)
}
/// The badge, portrait and outcome portrait indices follow each record's colour.
pub(super) fn art(raw: &RawPe<'_>) -> Result<CharacterArt, Absence> {
    let primary = owner_table(raw)?;
    let base = primary.checked_sub(8).ok_or(Absence::Malformed)?;
    let bytes = raw.at(UserVa(base), 400).map_err(|_| Absence::Malformed)?;
    let mut art = CharacterArt {
        badges: [0; 10],
        portraits: [0; 10],
        outcome_portraits: [0; 14],
    };
    for row in 0..10 {
        art.badges[row] = word(bytes, row * 40 + 12).ok_or(Absence::Malformed)?;
        art.portraits[row] = word(bytes, row * 40 + 16).ok_or(Absence::Malformed)?;
    }
    for (row, portrait) in art.outcome_portraits.iter_mut().enumerate() {
        let at = base + row as u32 * 40 + 20;
        let bytes = raw.at(UserVa(at), 4).map_err(|_| Absence::Malformed)?;
        *portrait = word(bytes, 0).ok_or(Absence::Malformed)?;
    }
    Ok(art)
}
fn owner_table(raw: &RawPe<'_>) -> Result<u32, Absence> {
    let mut candidates = BTreeSet::new();
    let mut total = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        total = total
            .checked_add(section.raw.len)
            .ok_or(Absence::Malformed)?;
        if total > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for c in code.windows(10) {
            // LEA index,[character+character*scale]; MOV colour,[index*scale+table].
            // The effective table stride must agree with the descriptor layout.
            if !matches(c, 0, 0x8d, 0xff, Some((0xc7, 0x04)), 3)
                || c[2] & 7 == 5
                || c[2] >> 3 & 7 == 4
                || c[2] & 7 != c[2] >> 3 & 7
                || !matches(c, 3, 0x8b, 0xff, Some((0xc7, 0x04)), 7)
                || c[5] & 7 != 5
                || c[5] >> 3 & 7 == 4
                || c[1] >> 3 & 7 != c[5] >> 3 & 7
                || (1 + (1u32 << (c[2] >> 6))) * (1u32 << (c[5] >> 6)) != 40
            {
                continue;
            }
            let primary = word(c, 6).ok_or(Absence::Malformed)?;
            if decode_owners(raw, primary).is_ok() {
                candidates.insert(primary);
            }
        }
    }
    unique(candidates)
}
fn decode_owners(raw: &RawPe<'_>, primary: u32) -> Result<OwnerColors, Absence> {
    let base = primary.checked_sub(8).ok_or(Absence::Malformed)?;
    let bytes = raw.at(UserVa(base), 400).map_err(|_| Absence::Malformed)?;
    let mut names = BTreeSet::new();
    let mut colors = [0; 10];
    for (row, color) in colors.iter_mut().enumerate() {
        let name = word(bytes, row * 40).ok_or(Absence::Malformed)?;
        *color = word(bytes, row * 40 + 8).ok_or(Absence::Malformed)?;
        if name == 0 || name >= 65536 || !names.insert(name) || *color >> 24 != u32::from(u8::MAX) {
            return Err(Absence::Malformed);
        }
    }
    Ok(OwnerColors { primary: colors })
}
pub(super) fn markers(raw: &RawPe<'_>) -> Result<MarkerColors, Absence> {
    let mut candidates = BTreeSet::new();
    let mut total = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        total = total
            .checked_add(section.raw.len)
            .ok_or(Absence::Malformed)?;
        if total > 32 * 1024 * 1024 {
            return Err(Absence::Malformed);
        }
        let code = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        let mut refs = Vec::new();
        for offset in 0..code.len() {
            let c = &code[offset..];
            // MOV register,[absolute colour]; MOV [destination],register.
            let (address, reg, len) = if matches(c, 0, 0xa1, 0xff, None, 5) {
                (word(c, 1).ok_or(Absence::Malformed)?, 0, 5)
            } else if matches(c, 0, 0x8b, 0xff, Some((0xc7, 0x05)), 6) {
                (word(c, 2).ok_or(Absence::Malformed)?, (c[1] >> 3) & 7, 6)
            } else {
                continue;
            };
            if matches(c, len, 0x89, 0xff, Some((0xc0, 0)), 2)
                && c[len + 1] & 7 != 4
                && c[len + 1] & 7 != 5
                && c[len + 1] >> 3 & 7 == reg
            {
                refs.push((offset, address));
            }
        }
        for &(position, base) in &refs {
            let Some(end) = base.checked_add(8) else {
                continue;
            };
            let first = refs.partition_point(|&(at, _)| at < position.saturating_sub(255));
            let last = refs.partition_point(|&(at, _)| at < position.saturating_add(256));
            let nearby = refs[first..last]
                .iter()
                .filter(|&&(_, address)| {
                    (base..=end).contains(&address) && (address - base) % 4 == 0
                })
                .collect::<Vec<_>>();
            if nearby.len() < 7
                || !(0..3).all(|i| nearby.iter().any(|&&(_, address)| address == base + i * 4))
            {
                continue;
            }
            if raw.at(UserVa(base), 12).is_ok() {
                candidates.insert(base);
            }
        }
    }
    let base = unique(candidates)?;
    let bytes = raw.at(UserVa(base), 12).map_err(|_| Absence::Malformed)?;
    let mut states = [0; 3];
    for (i, state) in states.iter_mut().enumerate() {
        *state = word(bytes, i * 4).ok_or(Absence::Malformed)?;
    }
    Ok(MarkerColors { states })
}

use super::*;
use crate::game_data::presentation::CharacterArt;

fn unique(values: BTreeSet<u32>) -> Result<u32, Absence> {
    if values.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    values.into_iter().next().ok_or(Absence::Missing)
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
            if check_owners(raw, primary).is_ok() {
                candidates.insert(primary);
            }
        }
    }
    unique(candidates)
}
/// Ten records whose names differ and whose colours are opaque.
fn check_owners(raw: &RawPe<'_>, primary: u32) -> Result<(), Absence> {
    let base = primary.checked_sub(8).ok_or(Absence::Malformed)?;
    let bytes = raw.at(UserVa(base), 400).map_err(|_| Absence::Malformed)?;
    let mut names = BTreeSet::new();
    for row in 0..10 {
        let name = word(bytes, row * 40).ok_or(Absence::Malformed)?;
        let color = word(bytes, row * 40 + 8).ok_or(Absence::Malformed)?;
        if name == 0 || name >= 65536 || !names.insert(name) || color >> 24 != u32::from(u8::MAX) {
            return Err(Absence::Malformed);
        }
    }
    Ok(())
}

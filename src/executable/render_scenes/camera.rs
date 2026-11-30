//! The scripted camera's two initial curves, found through their setters.
use super::*;
use crate::game_data::presentation::CameraPaths;

/// A setter points a register at its curve and fills twelve floats through it.
fn filled_array(c: &[u8]) -> Option<u32> {
    if !matches(c, 0, 0xb8, 0xf8, None, 5) {
        return None;
    }
    let pointer = c[0] & 7;
    let store = (5..32).find(|&at| matches(c, at, 0xd9, 0xff, Some((0xff, 0x18 | pointer)), 2))?;
    let step = (store + 2..store + 16).find(|&at| {
        matches(c, at, 0x83, 0xff, Some((0xff, 0xc0 | pointer)), 3) && c[at + 2] == 4
    })?;
    (matches(c, step + 3, 0x83, 0xff, Some((0xf8, 0xf8)), 3)
        && c[step + 5] == 12
        && matches(c, step + 6, 0x7c, 0xff, None, 2))
    .then(|| word(c, 1))
    .flatten()
}

pub(super) fn paths(raw: &RawPe<'_>) -> Result<CameraPaths, Absence> {
    let mut arrays = BTreeSet::new();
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
        for offset in 0..code.len() {
            if let Some(array) = filled_array(&code[offset..]) {
                arrays.insert(array);
            }
        }
    }
    // The look-at curve is stored directly after the position curve.
    let mut pairs = arrays.iter().filter(|&&first| {
        first
            .checked_add(48)
            .is_some_and(|next| arrays.contains(&next))
    });
    let first = *pairs.next().ok_or(Absence::Missing)?;
    if pairs.next().is_some() {
        return Err(Absence::Ambiguous);
    }
    let bytes = raw.at(UserVa(first), 96).map_err(|_| Absence::Malformed)?;
    let mut paths = CameraPaths {
        position: [0; 12],
        lookat: [0; 12],
    };
    for (i, value) in paths
        .position
        .iter_mut()
        .chain(&mut paths.lookat)
        .enumerate()
    {
        *value = word(bytes, i * 4).ok_or(Absence::Malformed)?;
    }
    Ok(paths)
}

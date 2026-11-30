use super::*;
use crate::game_data::presentation::StrategicSelectors;

pub(super) fn locate(raw: &RawPe<'_>) -> Result<StrategicSelectors, Absence> {
    let (business_order, business_count) = order::<45>(raw)?;
    let (commodity_order, commodity_count) = order::<32>(raw)?;
    Ok(StrategicSelectors {
        business_order,
        commodity_order,
        business_count,
        commodity_count,
        default_colors: palette(raw)?,
    })
}
fn load(c: &[u8]) -> Option<(u32, u8, usize)> {
    if matches(c, 0, 0xa1, 0xff, None, 5) {
        Some((word(c, 1)?, 0, 5))
    } else if matches(c, 0, 0x8b, 0xff, Some((0xc7, 0x05)), 6) {
        Some((word(c, 2)?, c[1] >> 3 & 7, 6))
    } else {
        None
    }
}
fn order<const N: usize>(raw: &RawPe<'_>) -> Result<([u32; N], u32), Absence> {
    let mut candidates = BTreeMap::new();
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
            let c = &code[offset..];
            if !matches(c, 0, 0xb8, 0xf8, None, 5) {
                continue;
            }
            let Some(table) = word(c, 1) else {
                continue;
            };
            let pointer = c[0] & 7;
            let Ok(bytes) = raw.at(UserVa(table), N * 4) else {
                continue;
            };
            let mut rows = [0; N];
            let mut seen = BTreeSet::new();
            for (row, value) in rows.iter_mut().enumerate() {
                *value = word(bytes, row * 4).ok_or(Absence::Malformed)?;
                seen.insert(*value);
            }
            if seen.len() != N || rows.iter().any(|v| *v >= N as u32) {
                continue;
            }
            let end = c.len().min(512);
            for at in 5..end {
                // A new initializer ends this pointer's ownership of a loop.
                if matches(c, at, 0xb8 | pointer, 0xff, None, 5)
                    && word(c, at + 1).is_some_and(|address| raw.at(UserVa(address), N * 4).is_ok())
                {
                    break;
                }
                let Some((count, count_reg, len)) = load(&c[at..end]) else {
                    continue;
                };
                let b = &c[at + len..end];
                // Count load, counter increment, pointer stride, comparison,
                // unsigned backward branch: all register operands are variable.
                if !matches(b, 0, 0x40, 0xf8, None, 1)
                    || !matches(b, 1, 0x83, 0xff, Some((0xf8, 0xc0)), 3)
                    || b[2] & 7 != pointer
                    || b[3] != 4
                    || !matches(b, 4, 0x3b, 0xff, Some((0xc0, 0xc0)), 2)
                    || b[5] >> 3 & 7 != b[0] & 7
                    || b[5] & 7 != count_reg
                {
                    continue;
                }
                let branch = at + len + 6;
                let target = if matches(b, 6, 0x72, 0xff, None, 2) {
                    (branch + 2) as i64 + i64::from(b[7] as i8)
                } else if matches(b, 6, 0x0f, 0xff, Some((0xff, 0x82)), 6) {
                    (branch + 6) as i64 + i64::from(word(b, 8).ok_or(Absence::Malformed)? as i32)
                } else {
                    continue;
                };
                if target < 5 || target >= at as i64 {
                    continue;
                }
                let Ok(bytes) = raw.at(UserVa(count), 4) else {
                    continue;
                };
                let extent = word(bytes, 0).ok_or(Absence::Malformed)?;
                if extent <= N as u32 {
                    candidates.insert((table, count), (rows, extent));
                }
            }
        }
    }
    if candidates.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    candidates.into_values().next().ok_or(Absence::Missing)
}
fn palette(raw: &RawPe<'_>) -> Result<[u32; 4], Absence> {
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
        for offset in 0..code.len() {
            if let Some(base) = palette_copy(&code[offset..])
                && raw.at(UserVa(base), 16).is_ok()
            {
                candidates.insert(base);
            }
        }
    }
    if candidates.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let base = candidates.into_iter().next().ok_or(Absence::Missing)?;
    let bytes = raw.at(UserVa(base), 16).map_err(|_| Absence::Malformed)?;
    let mut result = [0; 4];
    for (i, value) in result.iter_mut().enumerate() {
        *value = word(bytes, i * 4).ok_or(Absence::Malformed)?;
    }
    Ok(result)
}
fn palette_copy(c: &[u8]) -> Option<u32> {
    let mut at = 0;
    let mut base = None;
    let mut destination: Option<(u32, u8)> = None;
    for row in 0..4 {
        let (source, reg, len) = load(c.get(at..)?)?;
        at += len;
        if row == 0 {
            base = Some(source);
        } else if base?.checked_add(row * 4) != Some(source) {
            return None;
        }
        // The final colour load may set the member-function receiver first.
        if matches(c, at, 0x8b, 0xff, Some((0xc0, 0xc0)), 2) {
            at += 2;
        }
        if !matches(c, at, 0x89, 0xff, Some((0xc0, 0x80)), 6)
            || c[at + 1] & 7 == 4
            || c[at + 1] >> 3 & 7 != reg
        {
            return None;
        }
        let field = word(c, at + 2)?;
        let object = c[at + 1] & 7;
        if let Some((first, receiver)) = destination {
            if receiver != object || first.checked_add(row * 4) != Some(field) {
                return None;
            }
        } else {
            destination = Some((field, object));
        }
        at += 6;
    }
    base
}

#[cfg(test)]
mod tests;

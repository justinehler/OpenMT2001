use super::*;
use crate::game_data::presentation::StrategicGeometry;

fn float(raw: &RawPe<'_>, address: u32) -> Result<f32, Absence> {
    let bytes = raw.at(UserVa(address), 4).map_err(|_| Absence::Malformed)?;
    let value = f32::from_bits(word(bytes, 0).ok_or(Absence::Malformed)?);
    if !value.is_finite() {
        return Err(Absence::Malformed);
    }
    Ok(value)
}
pub(super) fn geometry(raw: &RawPe<'_>) -> Result<StrategicGeometry, Absence> {
    let mut quads = BTreeSet::new();
    let mut transforms = BTreeSet::new();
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
            // Model creation: four pointer arguments, including the shared UV
            // channel twice, followed by the point and part extents and CALL.
            if (0..4).all(|i| matches(c, i * 5, 0x68, 0xff, None, 5))
                && matches(c, 20, 0x6a, 0xff, None, 2)
                && matches(c, 22, 0x6a, 0xff, None, 2)
                && matches(c, 24, 0xe8, 0xff, None, 5)
            {
                let (Some(tail), Some(uv), Some(uv2), Some(points)) =
                    (word(c, 1), word(c, 6), word(c, 11), word(c, 16))
                else {
                    continue;
                };
                if uv == uv2
                    && points.checked_add(48) == Some(uv)
                    && uv.checked_add(32) == Some(tail)
                    && c[21] == 4
                    && ground_registration(c)
                    && raw.at(UserVa(points), 80).is_ok()
                {
                    quads.insert(points);
                }
            }
            if let Some(transform) = transform(c)
                && transform.into_iter().all(|a| float(raw, a).is_ok())
            {
                transforms.insert(transform);
            }
        }
    }
    if quads.len() > 1 || transforms.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let quad = quads.into_iter().next().ok_or(Absence::Missing)?;
    let [scale, x, z] = transforms.into_iter().next().ok_or(Absence::Missing)?;
    let mut positions = [[0.; 3]; 4];
    let mut uvs = [[0.; 2]; 4];
    // Four XYZ points followed by their four UV pairs.
    for (i, value) in positions.iter_mut().flatten().enumerate() {
        *value = float(raw, quad + i as u32 * 4)?;
    }
    for (i, value) in uvs.iter_mut().flatten().enumerate() {
        *value = float(raw, quad + 48 + i as u32 * 4)?;
    }
    Ok(StrategicGeometry {
        positions,
        uvs,
        scale: float(raw, scale)?,
        translation: [float(raw, x)?, float(raw, z)?],
    })
}
// The ground constructor publishes its model reference and flag, then returns.
// The neighbouring marker constructor instead installs its own scene object.
fn ground_registration(c: &[u8]) -> bool {
    (29..128).any(|at| {
        if !matches(c, at, 0x89, 0xff, Some((0xc7, 0x05)), 6)
            || !matches(c, at + 6, 0xc7, 0xff, Some((0xff, 0x05)), 10)
            || !matches(c, at + 16, 0x58, 0xf8, None, 1)
            || !matches(c, at + 17, 0xc3, 0xff, None, 1)
        {
            return false;
        }
        word(c, at + 2).and_then(|address| address.checked_add(12)) == word(c, at + 8)
    })
}
fn absolute(c: &[u8], at: usize, opcode: u8, extension: u8) -> Option<u32> {
    matches(c, at, opcode, 0xff, Some((0xff, extension)), 6)
        .then(|| word(c, at + 2))
        .flatten()
}
fn transform(c: &[u8]) -> Option<[u32; 3]> {
    // Three source multiplications, then X/Z translations on the same scene
    // descriptor. Every source address and instruction operand is wildcarded.
    let state = absolute(c, 0, 0xd9, 0x05)?;
    let scale = absolute(c, 6, 0xd8, 0x0d)?;
    if !matches(c, 12, 0x68, 0xff, None, 5)
        || !matches(c, 17, 0xb8, 0xf8, None, 5)
        || word(c, 18)?.checked_add(28) != Some(state)
        || absolute(c, 22, 0xd9, 0x1d)? != state
    {
        return None;
    }
    for (at, delta) in [(28, 4), (46, 8)] {
        let target = state.checked_add(delta)?;
        if absolute(c, at, 0xd9, 0x05)? != target
            || absolute(c, at + 6, 0xd8, 0x0d)? != scale
            || absolute(c, at + 12, 0xd9, 0x1d)? != target
        {
            return None;
        }
    }
    let xstate = state.checked_sub(24)?;
    let zstate = state.checked_sub(16)?;
    if absolute(c, 64, 0xd9, 0x05)? != xstate
        || absolute(c, 76, 0xd9, 0x1d)? != xstate
        || absolute(c, 82, 0xd9, 0x05)? != zstate
        || absolute(c, 94, 0xd9, 0x1d)? != zstate
    {
        return None;
    }
    Some([
        scale,
        absolute(c, 70, 0xd8, 0x25)?,
        absolute(c, 88, 0xd8, 0x25)?,
    ])
}

#[cfg(test)]
mod tests;

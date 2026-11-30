//! The corner order of each face of a picking box, located through the face
//! loop of the projected-box test.
use super::*;
use crate::game_data::presentation::PickingBoxFaces;

/// The loop starts by pointing a register at the table, clearing its face
/// counter and turning the first corner index into a sixteen-byte vertex
/// offset. It ends by stepping one four-index row and counting six faces.
/// Which registers hold these is left to the build.
fn face_loop(c: &[u8]) -> bool {
    if !matches(c, 0, 0xb8, 0xf8, None, 5) {
        return false;
    }
    let table = c[0] & 7;
    // mov index, [table]; shl index, 4; add index, vertices
    if !matches(c, 5, 0xc7, 0xff, Some((0xff, 0x45)), 7)
        || word(c, 8) != Some(0)
        || !matches(c, 12, 0x8b, 0xff, Some((0xc7, table)), 2)
    {
        return false;
    }
    let index = (c[13] >> 3) & 7;
    if !matches(c, 14, 0xc1, 0xff, Some((0xff, 0xe0 | index)), 3)
        || c.get(16) != Some(&4)
        || !matches(c, 17, 0x03, 0xff, Some((0xf8, 0xc0 | index << 3)), 2)
    {
        return false;
    }
    // add table, 16; inc counter; cmp counter, 6
    (19..0x400).any(|at| {
        matches(c, at, 0x83, 0xff, Some((0xff, 0xc0 | table)), 3)
            && c.get(at + 2) == Some(&16)
            && matches(c, at + 3, 0x40, 0xf8, None, 1)
            && matches(c, at + 4, 0x83, 0xff, Some((0xff, 0xf8 | c[at + 3] & 7)), 3)
            && c.get(at + 6) == Some(&6)
    })
}

pub(super) fn locate(raw: &RawPe<'_>) -> Result<PickingBoxFaces, Absence> {
    let mut tables = BTreeSet::new();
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
            if face_loop(c)
                && let Some(table) = word(c, 1)
            {
                tables.insert(table);
            }
        }
    }
    if tables.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let table = tables.into_iter().next().ok_or(Absence::Missing)?;
    let bytes = raw
        .at(UserVa(table), 6 * 4 * 4)
        .map_err(|_| Absence::Malformed)?;
    let mut faces = [[0; 4]; 6];
    for (i, corner) in faces.iter_mut().flatten().enumerate() {
        *corner = word(bytes, i * 4).ok_or(Absence::Malformed)? as usize;
    }
    PickingBoxFaces::new(faces).ok_or(Absence::Malformed)
}

#[cfg(test)]
mod tests;

//! Source-owned city map and its coordinate frame (original 449360).
use super::{KNOWN, word};
use crate::executable::instruction_shape::matches as shape;
use crate::executable::{
    raw_pe::RawPe,
    schema::{FileOffset, SourceSpan, UserVa},
};
use sha2::{Digest, Sha256};

pub const TOPOLOGY: &str = "world.topology";
#[derive(Clone, Debug, PartialEq)]
pub struct Topology {
    pub cells: Vec<u8>,
    pub origin: [f32; 2],
    pub shift: [f32; 2],
}
// File offsets of the whole map and the four coordinate words, in KNOWN order.
const OFFSETS: [[usize; 2]; 4] = [
    [0x126660, 0x11ab2c],
    [0x127680, 0x11bb2c],
    [0x1346b0, 0x123b2c],
    [0x1366b8, 0x125b2c],
];
fn map(bytes: &[u8]) -> bool {
    bytes.len() == 70 * 113
        && bytes.as_chunks::<113>().0.iter().all(|row| {
            let Some(end) = row.iter().position(|b| *b == 0) else {
                return false;
            };
            end > 0
                && row[end..].iter().all(|b| *b == 0)
                && row[..end]
                    .iter()
                    .all(|b| b.is_ascii_digit() || b" .*+HINESW".contains(b))
        })
        && b".+*".iter().all(|b| bytes.contains(b))
}
fn frame(bytes: &[u8]) -> Option<([f32; 2], [f32; 2])> {
    let values: [f32; 4] = std::array::from_fn(|i| f32::from_bits(word(&bytes[i * 4..])));
    values
        .iter()
        .all(|v| v.is_finite())
        .then_some(([values[3], values[2]], [values[1], values[0]]))
}
fn at<'a>(raw: &'a RawPe<'_>, offset: usize, len: usize) -> Result<&'a [u8], String> {
    raw.file_at(SourceSpan {
        offset: FileOffset(offset),
        len,
    })
}
pub fn extract(raw: &RawPe<'_>) -> Result<Topology, String> {
    let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
    if let Some(i) = KNOWN.iter().position(|(known, _)| *known == hash) {
        let [cells, coordinates] = OFFSETS[i];
        if let (Ok(cells), Ok(coordinates)) = (at(raw, cells, 7910), at(raw, coordinates, 16))
            && map(cells)
            && let Some((origin, shift)) = frame(coordinates)
        {
            return Ok(Topology {
                cells: cells.to_vec(),
                origin,
                shift,
            });
        }
    }
    discover(raw)
}
fn unique<T>(values: &mut Option<T>, value: T) -> Result<(), String> {
    if values.is_some() {
        return Err(format!("city dependency {TOPOLOGY}: ambiguous"));
    }
    *values = Some(value);
    Ok(())
}
fn discover(raw: &RawPe<'_>) -> Result<Topology, String> {
    super::discovery_bound(raw, TOPOLOGY)?;
    let mut found = None;
    // The initializer loads the map, computes a row-relative address, and then
    // constructs the roads. Find that instruction relationship, not map text.
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x20000000 != 0)
    {
        let bytes = raw.file_at(section.raw)?;
        for code in bytes.windows(0x1000) {
            if !shape(code, 0, 0xb8, 0xf8, None, 5)
                || !shape(code, 5, 0xb8, 0xf8, None, 5)
                || !shape(code, 10, 0x33, 0xff, Some((0xc0, 0xc0)), 2)
                || !shape(code, 12, 0x2b, 0xff, Some((0xc0, 0xc0)), 2)
                || code[13] & 7 != code[0] & 7
                || code[13] >> 3 & 7 != code[5] & 7
                || code[11] & 7 != code[11] >> 3 & 7
            {
                continue;
            }
            let Ok(cells) = raw.at(UserVa(word(&code[1..])), 7910) else {
                continue;
            };
            if !map(cells) {
                continue;
            }
            // Original 449722..449754: two road dimensions, same multiplier,
            // opposite subtraction directions, adjacent origin words.
            let mut origin = None;
            for c in code.windows(50) {
                if shape(c, 0, 0xd9, 0xff, Some((0xff, 0x05)), 6)
                    && shape(c, 6, 0xd8, 0xff, Some((0xff, 0x0d)), 6)
                    && shape(c, 12, 0x6a, 0xff, None, 2)
                    && shape(c, 14, 0xd8, 0xff, Some((0xff, 0x25)), 6)
                    && shape(c, 20, 0xd9, 0xff, Some((0xff, 0x1d)), 6)
                    && shape(c, 26, 0xd9, 0xff, Some((0xff, 0x05)), 6)
                    && shape(c, 32, 0xd8, 0xff, Some((0xff, 0x0d)), 6)
                    && shape(c, 38, 0xd8, 0xff, Some((0xff, 0x2d)), 6)
                    && shape(c, 44, 0xd9, 0xff, Some((0xff, 0x1d)), 6)
                    && word(&c[2..]).checked_add(4) == Some(word(&c[28..]))
                    && c[8..12] == c[34..38]
                    && word(&c[40..]).checked_add(4) == Some(word(&c[16..]))
                {
                    unique(&mut origin, [word(&c[16..]), word(&c[40..])])?;
                }
            }
            // Original 449c67..449c85: shift both road axes in the same loop.
            let mut shift = None;
            for c in code.windows(30) {
                if shape(c, 0, 0xd9, 0xff, Some((0xf8, 0x40)), 3)
                    && c[1] & 7 != 4 // the short form has no SIB byte
                    && shape(c, 3, 0xd8, 0xff, Some((0xff, 0x25)), 6)
                    && shape(c, 9, 0x83, 0xff, Some((0xf8, 0xc0)), 3)
                    && shape(c, 12, 0x48, 0xf8, None, 1)
                    && shape(c, 13, 0xd9, 0xff, Some((0xf8, 0x58)), 3)
                    && shape(c, 16, 0xd9, 0xff, Some((0xf8, 0x40)), 3)
                    && shape(c, 19, 0xd8, 0xff, Some((0xff, 0x25)), 6)
                    && shape(c, 25, 0xd9, 0xff, Some((0xf8, 0x58)), 3)
                    && shape(c, 28, 0x75, 0xff, None, 2)
                    && word(&c[21..]).checked_add(4) == Some(word(&c[5..]))
                {
                    unique(&mut shift, [word(&c[5..]), word(&c[21..])])?;
                }
            }
            let (Some(origin), Some(shift)) = (origin, shift) else {
                continue;
            };
            if shift[0].checked_add(4) != Some(origin[1]) {
                continue;
            }
            let Ok(coordinates) = raw.at(UserVa(shift[1]), 16) else {
                continue;
            };
            let Some((origin, shift)) = frame(coordinates) else {
                continue;
            };
            unique(
                &mut found,
                Topology {
                    cells: cells.to_vec(),
                    origin,
                    shift,
                },
            )?;
        }
    }
    found.ok_or_else(|| format!("city dependency {TOPOLOGY}: missing or malformed"))
}
#[cfg(test)]
pub(crate) mod tests;

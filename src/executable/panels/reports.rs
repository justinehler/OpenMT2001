//! Read-only report operands and literal timer labels, selected by instruction roles.
use super::*;
use crate::executable::instruction_shape::matches;
#[derive(Clone, Copy)]
struct Projection {
    at: usize,
    address: u32,
    format: u32,
}
fn projection(b: &[u8], at: usize, start: u32) -> Option<Projection> {
    let load = at.checked_sub(4)?;
    if !matches(b, load, 0xd9, 0xff, Some((0xff, 0x44)), 4)
        || !matches(b, at, 0xd8, 0xff, Some((0xff, 0x0d)), 6)
        || !matches(b, at + 6, 0x83, 0xff, Some((0xff, 0xc4)), 3)
        || !matches(b, at + 9, 0xd9, 0xff, Some((0xff, 0x1c)), 3)
        || !matches(b, at + 12, 0xe8, 0xff, None, 5)
    {
        return None;
    }
    Some(Projection {
        at,
        address: word(&b[at + 2..]),
        format: start
            .wrapping_add(at as u32)
            .wrapping_add(17)
            .wrapping_add(word(&b[at + 13..])),
    })
}
fn profit(b: &[u8], at: usize) -> Option<u32> {
    if !matches(b, at, 0xd9, 0xff, Some((0xff, 0x05)), 6)
        || !matches(b, at + 6, 0x8d, 0xff, Some((0xc0, 0x40)), 3)
        || b[at + 7] & 7 == 4
        || !matches(b, at + 9, 0xb8, 0xf8, None, 5)
        || !matches(b, at + 14, 0xd8, 0xff, Some((0xf8, 0x00)), 2)
        || !matches(b, at + 16, 0x83, 0xff, Some((0xf8, 0xc0)), 3)
        || !matches(b, at + 19, 0x48, 0xf8, None, 1)
        || !matches(b, at + 20, 0x75, 0xff, None, 2)
        || !matches(b, at + 22, 0xc3, 0xff, None, 1)
    {
        return None;
    }
    // 462350 sums thirteen f32 fields at record+0x24. These are layout
    // offsets, an extent and a stride; the source initializer stays wildcarded.
    if b[at + 8] != 0x24 || word(&b[at + 10..]) != 13 || b[at + 18] != 4 {
        return None;
    }
    let pointer = (b[at + 7] >> 3) & 7;
    if b[at + 15] & 7 != pointer || b[at + 17] & 7 != pointer || b[at + 19] & 7 != b[at + 9] & 7 {
        return None;
    }
    Some(word(&b[at + 2..]))
}
fn timer(b: &[u8], at: usize, start: u32) -> Option<[u32; 2]> {
    if !matches(b, at, 0x81, 0xff, Some((0xf8, 0xc0)), 6)
        || !matches(b, at + 6, 0x68, 0xff, None, 5)
        || !matches(b, at + 11, 0x50, 0xf8, None, 1)
        || !matches(b, at + 12, 0xe8, 0xff, None, 5)
        || !matches(b, at + 17, 0x83, 0xff, Some((0xff, 0xc4)), 3)
        || !matches(b, at + 20, 0x58, 0xf8, None, 1)
        || !matches(b, at + 21, 0xc2, 0xff, None, 3)
        || !matches(b, at + 24, 0x81, 0xff, Some((0xff, b[at + 1])), 6)
        || word(&b[at + 2..]) != word(&b[at + 26..])
        || !matches(b, at + 30, 0x68, 0xff, None, 5)
        || !matches(b, at + 35, b[at + 11], 0xff, None, 1)
        || !matches(b, at + 36, 0xe8, 0xff, None, 5)
    {
        return None;
    }
    let first = start
        .wrapping_add(at as u32)
        .wrapping_add(17)
        .wrapping_add(word(&b[at + 13..]));
    let second = start
        .wrapping_add(at as u32)
        .wrapping_add(41)
        .wrapping_add(word(&b[at + 37..]));
    (first == second).then(|| [word(&b[at + 31..]), word(&b[at + 7..])])
}
fn one<T: Copy + Ord>(values: &BTreeSet<T>) -> Result<T, Absence> {
    match values.len() {
        0 => Err(Absence::Missing),
        1 => values.first().copied().ok_or(Absence::Missing),
        _ => Err(Absence::Ambiguous),
    }
}
fn data<'a>(raw: &'a RawPe<'_>, address: u32, len: usize) -> Result<&'a [u8], Absence> {
    let offset = raw
        .file_offset(UserVa(address), len)
        .map_err(|_| Absence::Malformed)?
        .0;
    if !raw.sections().iter().any(|s| {
        s.characteristics & 0x2000_0000 == 0
            && offset >= s.raw.offset.0
            && offset + len <= s.raw.offset.0 + s.raw.len
    }) {
        return Err(Absence::Malformed);
    }
    raw.at(UserVa(address), len).map_err(|_| Absence::Malformed)
}
fn scalar(raw: &RawPe<'_>, address: u32) -> Result<f32, Absence> {
    let value = f32::from_bits(word(data(raw, address, 4)?));
    if !value.is_finite() {
        return Err(Absence::Malformed);
    }
    Ok(value)
}
fn label(raw: &RawPe<'_>, address: u32) -> Result<Vec<u8>, Absence> {
    let offset = raw
        .file_offset(UserVa(address), 1)
        .map_err(|_| Absence::Malformed)?
        .0;
    let section = raw
        .sections()
        .iter()
        .find(|s| {
            s.characteristics & 0x2000_0000 == 0
                && offset >= s.raw.offset.0
                && offset < s.raw.offset.0 + s.raw.len
        })
        .ok_or(Absence::Malformed)?;
    let bytes = data(
        raw,
        address,
        24.min(section.raw.offset.0 + section.raw.len - offset),
    )?;
    let end = bytes
        .iter()
        .position(|b| *b == 0)
        .ok_or(Absence::Malformed)?;
    if end == 0 || !bytes[..end].iter().all(|b| (b' '..=b'~').contains(b)) {
        return Err(Absence::Malformed);
    }
    Ok(bytes[..end].to_vec())
}
pub(super) fn extract(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let mut projections = BTreeSet::new();
    let mut profits = BTreeSet::new();
    let mut labels = BTreeSet::new();
    if raw.file_bytes().len() <= 64 * 1024 * 1024 {
        for section in raw
            .sections()
            .iter()
            .filter(|s| s.characteristics & 0x2000_0000 != 0)
        {
            let Ok(bytes) = raw.file_at(section.raw) else {
                continue;
            };
            let Some(start) = raw.base().0.checked_add(section.rva) else {
                continue;
            };
            let mut p = Vec::new();
            for at in 0..bytes.len() {
                if let Some(v) = projection(bytes, at, start) {
                    p.push(v);
                }
                if let Some(v) = profit(bytes, at) {
                    profits.insert(v);
                }
                if let Some(v) = timer(bytes, at, start) {
                    labels.insert(v);
                }
            }
            for rows in p.windows(3) {
                let [a, b, c] = rows else {
                    continue;
                };
                if c.at - a.at < 160
                    && a.format == b.format
                    && a.format == c.format
                    && [a.address, b.address, c.address]
                        .iter()
                        .collect::<BTreeSet<_>>()
                        .len()
                        == 3
                {
                    projections.insert([a.address, b.address, c.address]);
                }
            }
        }
    }

    let projection_values = (|| {
        let addresses = one(&projections)?;
        Ok(UtilityProjections {
            factors: [
                scalar(raw, addresses[0])?,
                scalar(raw, addresses[1])?,
                scalar(raw, addresses[2])?,
            ],
        })
    })();
    add(
        builder,
        UTILITY_PROJECTIONS,
        "Utility report projections",
        projection_values,
    )?;
    add(
        builder,
        PROPERTY_REPORT,
        "Property business reports",
        one(&profits)
            .and_then(|address| scalar(raw, address))
            .map(|initial| PropertyReport { initial }),
    )?;
    let timer_values = (|| {
        let addresses = one(&labels)?;
        Ok(AuctionTimerLabels {
            labels: [label(raw, addresses[0])?, label(raw, addresses[1])?],
        })
    })();
    add(
        builder,
        AUCTION_TIMER_LABELS,
        "Auction timer labels",
        timer_values,
    )
}

//! Literal timer labels selected by instruction roles; numeric report operands
//! live in [`crate::gameplay_values::panels`].
use super::*;
use crate::executable::instruction_shape::matches;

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
            for at in 0..bytes.len() {
                if let Some(v) = timer(bytes, at, start) {
                    labels.insert(v);
                }
            }
        }
    }

    add(
        builder,
        UTILITY_PROJECTIONS,
        "Utility report projections",
        Ok(gameplay_values::panels::UTILITY_PROJECTIONS),
    )?;
    add(
        builder,
        PROPERTY_REPORT,
        "Property business reports",
        Ok(gameplay_values::panels::PROPERTY_REPORT),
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

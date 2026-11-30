//! The bounded report rounding/clamp grammar identifies its floating operand.
use super::*;
use crate::executable::instruction_shape::matches;
fn operand(bytes: &[u8], at: usize) -> Option<u32> {
    let load = at.checked_sub(7)?;
    // Indexed FLD; absolute FADD; call conversion; register move; compare;
    // conditional branch; register immediate. All source operands are wildcarded.
    if !matches(bytes, load, 0xd9, 0xff, Some((0xff, 0x04)), 7)
        || !matches(bytes, at, 0xdc, 0xff, Some((0xff, 0x05)), 6)
        || !matches(bytes, at + 6, 0xe8, 0xff, None, 5)
        || !matches(bytes, at + 11, 0x8b, 0xff, Some((0xc7, 0xc0)), 2)
        || !matches(bytes, at + 13, 0x83, 0xff, Some((0xf8, 0xf8)), 3)
        || !matches(bytes, at + 16, 0x70, 0xf0, None, 2)
        || !matches(bytes, at + 18, 0xb8, 0xf8, None, 5)
    {
        return None;
    }
    Some(word(&bytes[at + 2..]))
}
fn discover(raw: &RawPe<'_>) -> Result<ReportRounding, Absence> {
    if raw.file_bytes().len() > 64 * 1024 * 1024 {
        return Err(Absence::Malformed);
    }
    let mut candidates = BTreeSet::new();
    for s in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
    {
        let bytes = raw.file_at(s.raw).map_err(|_| Absence::Malformed)?;
        for at in 0..bytes.len() {
            if let Some(a) = operand(bytes, at) {
                candidates.insert(a);
            }
        }
    }
    if candidates.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    let address = *candidates.first().ok_or(Absence::Missing)?;
    let offset = raw
        .file_offset(UserVa(address), 8)
        .map_err(|_| Absence::Malformed)?
        .0;
    if !raw.sections().iter().any(|s| {
        s.characteristics & 0x2000_0000 == 0
            && offset >= s.raw.offset.0
            && offset + 8 <= s.raw.offset.0 + s.raw.len
    }) {
        return Err(Absence::Malformed);
    }
    let bias = f64::from_le_bytes(
        raw.at(UserVa(address), 8)
            .map_err(|_| Absence::Malformed)?
            .try_into()
            .map_err(|_| Absence::Malformed)?,
    );
    if !bias.is_finite() {
        return Err(Absence::Malformed);
    }
    Ok(ReportRounding { bias })
}
pub(super) fn extract(raw: &RawPe<'_>, b: &mut StoreBuilder) -> Result<(), String> {
    add(b, REPORT_ROUNDING, "Report rounding", discover(raw))
}

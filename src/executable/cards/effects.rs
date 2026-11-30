//! Values the 41bdf0 card effects take from the user's copy. Each one is found
//! from the instructions that use it, one instruction form at a time: operands,
//! addresses and distances come from the input and are never signatures.
use crate::{
    executable::{instruction_shape::matches, raw_pe::RawPe, schema::UserVa},
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        cards::{EFFECT_PARAMETERS, EffectParameters, NOTICE_PORTRAITS, NoticePortraits},
    },
    pe::PeImage,
};

/// Length, opcode mask and value, then the second byte's mask and value.
type Form = (usize, u8, u8, u8, u8);
const fn exact(len: usize, opcode: u8) -> Form {
    (len, 255, opcode, 0, 0)
}
const fn pair(len: usize, opcode: u8, mask: u8, second: u8) -> Form {
    (len, 255, opcode, mask, second)
}
const fn ranged(len: usize, opcode: u8, mask: u8) -> Form {
    (len, mask, opcode, 0, 0)
}

/// Offsets of each instruction when every form matches in sequence.
fn sequence<const N: usize>(code: &[u8], mut at: usize, forms: &[Form; N]) -> Option<[usize; N]> {
    let mut found = [0; N];
    for (slot, &(len, mask, opcode, second_mask, second)) in found.iter_mut().zip(forms) {
        let modrm = (second_mask != 0).then_some((second_mask, second));
        if !matches(code, at, opcode, mask, modrm, len) {
            return None;
        }
        *slot = at;
        at += len;
    }
    Some(found)
}

/// Account walk that keeps the lowest or highest cash seen, starting from a
/// stored float, then tests whether the winner is the card holder.
const EXTREME: [Form; 23] = [
    pair(6, 0xd9, 255, 0x05), // fld m32
    pair(2, 0x85, 0xc0, 0xc0),
    exact(2, 0x7e),
    ranged(5, 0xb8, 0xf8),
    pair(2, 0x8b, 0xc0, 0xc0),
    pair(2, 0x8b, 0xc0, 0x00),
    pair(3, 0x8a, 0xc0, 0x40),
    pair(2, 0x84, 0xc0, 0xc0),
    exact(2, 0x74),
    pair(3, 0xd9, 0xf8, 0x40),
    pair(2, 0xd8, 255, 0xd9), // fcomp st(1)
    pair(2, 0xdf, 255, 0xe0), // fnstsw ax
    pair(3, 0xf6, 255, 0xc4), // test ah, mask
    ranged(2, 0x74, 0xfe),    // je keeps the lowest, jne the highest
    pair(2, 0xdd, 255, 0xd8),
    pair(3, 0xd9, 0xf8, 0x40),
    pair(2, 0x8b, 0xc0, 0xc0),
    pair(3, 0x83, 0xf8, 0xc0),
    ranged(1, 0x48, 0xf8),
    exact(2, 0x75),
    pair(2, 0x3b, 0xc0, 0xc0),
    pair(2, 0xdd, 255, 0xd8),
    pair(6, 0x0f, 255, 0x85),
];
/// Takeover price: scale by a stored double, pay the owner, charge the holder.
const BUYOUT: [Form; 14] = [
    pair(6, 0xdc, 255, 0x0d), // fmul m64
    pair(2, 0x85, 0xc0, 0xc0),
    pair(4, 0xd9, 255, 0x5c),
    exact(2, 0x74),
    pair(4, 0x8b, 0xc7, 0x44),
    exact(2, 0x6a),
    ranged(1, 0x50, 0xf8),
    pair(2, 0x8b, 0xc0, 0xc0),
    exact(5, 0xe8),
    pair(4, 0xd9, 255, 0x44),
    exact(2, 0x6a),
    ranged(1, 0x50, 0xf8),
    pair(2, 0xd9, 255, 0xe0), // fchs
    pair(3, 0xd9, 255, 0x1c),
];
/// Effect case that charges per counted property: call the counter, skip a
/// zero count, load it as the multiplier.
const COUNT_CALL: [Form; 9] = [
    ranged(1, 0x50, 0xf8),
    exact(5, 0xe8),
    pair(3, 0x83, 255, 0xc4),
    pair(4, 0x89, 0xc7, 0x44),
    pair(2, 0x85, 0xc0, 0xc0),
    pair(6, 0x0f, 255, 0x84),
    pair(4, 0xdb, 255, 0x44),
    exact(2, 0x6a),
    exact(5, 0xe9),
];
/// 48dde0/48de20: walk four category ids downwards and count the owned ones.
const COUNTER: [Form; 18] = [
    pair(4, 0x8b, 0xc7, 0x44),
    ranged(1, 0x50, 0xf8),
    ranged(1, 0x50, 0xf8),
    pair(2, 0x33, 0xc0, 0xc0),
    pair(3, 0x8d, 0xc0, 0x40),
    ranged(5, 0xb8, 0xf8), // list head
    pair(2, 0x8b, 0xc0, 0x00),
    pair(3, 0x8d, 0xc7, 0x04),
    pair(3, 0xc1, 0xf8, 0xe0),
    pair(2, 0x2b, 0xc0, 0xc0),
    pair(8, 0x0f, 255, 0xbe),
    pair(2, 0x3b, 0xc0, 0xc0),
    exact(2, 0x75),
    ranged(1, 0x40, 0xf8),
    pair(2, 0x8b, 0xc0, 0xc0),
    pair(3, 0x83, 0xf8, 0xe8),
    pair(6, 0x81, 0xf8, 0xf8), // list tail
    exact(2, 0x75),
];
/// Card notice portrait: character index times the record stride.
const PORTRAIT: [Form; 11] = [
    pair(6, 0x8b, 0xc0, 0x80),
    pair(3, 0x8d, 0xc7, 0x04),
    pair(7, 0x8b, 0xc7, 0x04),
    ranged(1, 0x50, 0xf8),
    pair(6, 0x8b, 0xc7, 0x05),
    exact(5, 0xe8),
    pair(6, 0x8b, 0xc7, 0x05),
    exact(2, 0x6a),
    exact(5, 0x68),
    exact(2, 0x6a),
    exact(5, 0xe8),
];
const CHARACTER_STRIDE: u32 = 40;

fn word(code: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?))
}
/// Keep one referent; a second, different one means the shape is not specific.
fn agree<T: PartialEq>(slot: &mut Option<T>, value: T) -> Result<(), Absence> {
    if slot.as_ref().is_some_and(|old| *old != value) {
        return Err(Absence::Ambiguous);
    }
    *slot = Some(value);
    Ok(())
}
fn executable_sections<'a>(raw: &'a RawPe<'_>) -> Result<Vec<(u32, &'a [u8])>, Absence> {
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |size, section| size.checked_add(section.raw.len));
    if total.is_none_or(|size| size > 64 * 1024 * 1024) {
        return Err(Absence::Malformed);
    }
    raw.sections()
        .iter()
        .filter(|s| s.characteristics & 0x2000_0000 != 0)
        .map(|s| {
            let code = raw.file_at(s.raw).map_err(|_| Absence::Malformed)?;
            Ok((raw.base().0.wrapping_add(s.rva), code))
        })
        .collect()
}
fn data<'a>(raw: &'a RawPe<'_>, address: u32, len: usize) -> Result<&'a [u8], Absence> {
    raw.at(UserVa(address), len).map_err(|_| Absence::Malformed)
}

/// The four category ids of the counter function starting at `address`.
fn counted(raw: &RawPe<'_>, address: u32) -> Result<Option<[u32; 4]>, Absence> {
    let len = COUNTER.iter().map(|form| form.0).sum();
    let Ok(code) = raw.at(UserVa(address), len) else {
        return Ok(None);
    };
    let Some(at) = sequence(code, 0, &COUNTER) else {
        return Ok(None);
    };
    let (Some(head), Some(tail)) = (word(code, at[5] + 1), word(code, at[16] + 2)) else {
        return Ok(None);
    };
    // Four words, walked downwards one at a time.
    if code[at[15] + 2] != 4 || head.checked_sub(tail) != Some(12) {
        return Ok(None);
    }
    let bytes = data(raw, tail, 16)?;
    let ids: [u32; 4] = std::array::from_fn(|i| {
        u32::from_le_bytes(bytes[12 - i * 4..16 - i * 4].try_into().unwrap())
    });
    if ids.iter().any(|id| *id >= 52) || (1..4).any(|i| ids[..i].contains(&ids[i])) {
        return Err(Absence::Malformed);
    }
    Ok(Some(ids))
}

pub(super) fn parameters(raw: &RawPe<'_>) -> Result<EffectParameters, Absence> {
    let (mut lowest, mut highest, mut factor) = (None, None, None);
    let mut counters = Vec::new();
    for (base, code) in executable_sections(raw)? {
        for at in 0..code.len() {
            match code[at] {
                0xd9 => {
                    if let Some(found) = sequence(code, at, &EXTREME) {
                        let address = word(code, at + 2).ok_or(Absence::Malformed)?;
                        let slot = if code[found[13]] == 0x74 {
                            &mut lowest
                        } else {
                            &mut highest
                        };
                        agree(slot, address)?;
                    }
                }
                0xdc => {
                    if sequence(code, at, &BUYOUT).is_some() {
                        agree(&mut factor, word(code, at + 2).ok_or(Absence::Malformed)?)?;
                    }
                }
                0x50..=0x57 => {
                    if let Some(found) = sequence(code, at, &COUNT_CALL) {
                        let call = found[1];
                        let displacement = word(code, call + 1).ok_or(Absence::Malformed)?;
                        let target = base
                            .wrapping_add(call as u32 + 5)
                            .wrapping_add(displacement);
                        if let Some(ids) = counted(raw, target)? {
                            counters.push(ids);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let float = |address: Option<u32>| -> Result<f32, Absence> {
        let bytes = data(raw, address.ok_or(Absence::Missing)?, 4)?;
        let value = f32::from_le_bytes(bytes.try_into().unwrap());
        value.is_finite().then_some(value).ok_or(Absence::Malformed)
    };
    let bytes = data(raw, factor.ok_or(Absence::Missing)?, 8)?;
    let buyout_factor = f64::from_le_bytes(bytes.try_into().unwrap());
    if !buyout_factor.is_finite() {
        return Err(Absence::Malformed);
    }
    // Code order is case order: the transport charge, then the utility charge.
    let [transport_categories, utility_categories] = counters[..] else {
        return Err(if counters.len() < 2 {
            Absence::Missing
        } else {
            Absence::Ambiguous
        });
    };
    Ok(EffectParameters {
        lowest_cash_start: float(lowest)?,
        highest_cash_start: float(highest)?,
        buyout_factor,
        transport_categories,
        utility_categories,
    })
}

pub(super) fn portraits(raw: &RawPe<'_>) -> Result<NoticePortraits, Absence> {
    let mut table = None;
    for (_, code) in executable_sections(raw)? {
        for at in 0..code.len() {
            if code[at] == 0x8b
                && let Some(found) = sequence(code, at, &PORTRAIT)
                // lea r,[r+r*4], then a load at r*8: the forty-byte record.
                && code[found[1] + 2] & 0xc0 == 0x80
                && code[found[2] + 2] & 0xc7 == 0xc5
            {
                agree(
                    &mut table,
                    word(code, found[2] + 3).ok_or(Absence::Malformed)?,
                )?;
            }
        }
    }
    let table = table.ok_or(Absence::Missing)?;
    let mut textures = [0; 10];
    for (index, texture) in textures.iter_mut().enumerate() {
        let address = table
            .checked_add(index as u32 * CHARACTER_STRIDE)
            .ok_or(Absence::Malformed)?;
        *texture = u32::from_le_bytes(data(raw, address, 4)?.try_into().unwrap());
        if *texture >= 0x1_0000 {
            return Err(Absence::Malformed);
        }
    }
    Ok(NoticePortraits { textures })
}

pub(crate) fn register(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        EFFECT_PARAMETERS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card effects")],
        vec![],
    )?;
    match parameters(image.raw()) {
        Ok(product) => builder.insert(EFFECT_PARAMETERS, product, false)?,
        Err(reason) => builder.unavailable(EFFECT_PARAMETERS, reason)?,
    }
    builder.declare(
        NOTICE_PORTRAITS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Event card portraits")],
        vec![],
    )?;
    match portraits(image.raw()) {
        Ok(product) => builder.insert(NOTICE_PORTRAITS, product, false),
        Err(reason) => builder.unavailable(NOTICE_PORTRAITS, reason),
    }
}

#[cfg(test)]
mod tests;

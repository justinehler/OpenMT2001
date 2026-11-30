//! Coordinates that scene routines store on the stack as constants: the result
//! actors, the auction room light and the extra smoke emitter. Each routine is
//! matched by the shape around its stores; the numbers are the user's.
use super::*;
use crate::game_data::presentation::{
    AUCTION_SUN, AuctionSun, RESULT_ACTOR_POSITIONS, ResultActorPositions, SMOKE_EMITTER,
    SmokeEmitter,
};

/// Length of `mov dword [esp + displacement], constant`.
const STORE: usize = 8;
/// Bytes after the standing actor's position searched for the seated one's.
const REACH: usize = 0x100;

/// Three finite constants stored to consecutive stack slots.
fn triple(code: &[u8], at: usize) -> Option<[f32; 3]> {
    let mut values = [0.; 3];
    let mut first = 0;
    for (index, value) in values.iter_mut().enumerate() {
        let at = at.checked_add(index * STORE)?;
        if !matches(code, at, 0xc7, 0xff, Some((0xff, 0x44)), STORE) || code[at + 2] != 0x24 {
            return None;
        }
        let slot = usize::from(code[at + 3]);
        if index == 0 {
            first = slot;
        } else if slot != first + index * 4 {
            return None;
        }
        *value = f32::from_bits(word(code, at + 4)?);
    }
    values
        .iter()
        .all(|value| value.is_finite())
        .then_some(values)
}

fn bits(values: [f32; 3]) -> [u32; 3] {
    values.map(f32::to_bits)
}

/// The emitter is seeded as slot zero with a point built on the stack, before
/// the loop over the locator model's points.
fn smoke_emitter(code: &[u8]) -> Option<[u32; 3]> {
    // push point; push 0
    if !matches(code, 0, 0x50, 0xf8, None, 1) || !matches(code, 1, 0x6a, 0xff, None, 2) {
        return None;
    }
    let position = triple(code, 3)?;
    // call seed; add esp, 8
    let call = 3 + 3 * STORE;
    (code.get(2) == Some(&0)
        && matches(code, call, 0xe8, 0xff, None, 5)
        && matches(code, call + 5, 0x83, 0xff, Some((0xff, 0xc4)), 3)
        && code.get(call + 7) == Some(&8))
    .then(|| bits(position))
}

/// The auction room hands its light direction to a device method.
fn auction_sun(code: &[u8]) -> Option<[u32; 3]> {
    // mov table, [object]
    if !matches(code, 0, 0x8b, 0xff, Some((0xc0, 0x00)), 2) {
        return None;
    }
    let direction = triple(code, 2)?;
    // call [table + method]
    let length: f32 = direction.iter().map(|value| value * value).sum();
    (matches(code, 2 + 3 * STORE, 0xff, 0xff, Some((0xf8, 0x90)), 6) && (length - 1.).abs() < 0.01)
        .then(|| bits(direction))
}

/// The routine tests the winner against the roster size and sets a draw flag
/// before the first point; the second follows another flag update.
fn result_actors(code: &[u8]) -> Option<[[u32; 3]; 2]> {
    // cmp winner, count; mov dword [flag], value
    if !matches(code, 0, 0x83, 0xff, Some((0xf8, 0xf8)), 3)
        || !matches(code, 3, 0xc7, 0xff, Some((0xff, 0x05)), 10)
    {
        return None;
    }
    let standing = triple(code, 13)?;
    // mov [esp + flags], register; jne
    let stored = 13 + 3 * STORE;
    if !matches(code, stored, 0x88, 0xff, Some((0xc7, 0x84)), 7)
        || code.get(stored + 2) != Some(&0x24)
        || !matches(code, stored + 7, 0x75, 0xff, None, 2)
    {
        return None;
    }
    // or register, flag; push model
    let seated = (stored + 9..stored + REACH).find_map(|at| {
        (matches(code, at, 0x80, 0xff, Some((0xf8, 0xc8)), 3)
            && matches(code, at + 3, 0x50, 0xf8, None, 1))
        .then(|| triple(code, at + 4))
        .flatten()
    })?;
    Some([bits(standing), bits(seated)])
}

/// The one value that `decode` reads out of the executable sections. The game
/// may repeat a routine, so equal readings agree rather than compete.
fn scan<T: Ord>(raw: &RawPe<'_>, decode: impl Fn(&[u8]) -> Option<T>) -> Result<T, Absence> {
    let mut found = BTreeSet::new();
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
        found.extend((0..code.len()).filter_map(|at| decode(&code[at..])));
    }
    if found.len() > 1 {
        return Err(Absence::Ambiguous);
    }
    found.into_iter().next().ok_or(Absence::Missing)
}

fn point(values: [u32; 3]) -> [f32; 3] {
    values.map(f32::from_bits)
}

pub(super) fn register(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    builder.declare(
        RESULT_ACTOR_POSITIONS,
        SourceId(0),
        0,
        vec![Requirement::Optional("Result actors")],
        vec![],
    )?;
    match scan(raw, result_actors) {
        Ok([standing, seated]) => builder.insert(
            RESULT_ACTOR_POSITIONS,
            ResultActorPositions {
                standing: point(standing),
                seated: point(seated),
            },
            false,
        )?,
        Err(reason) => builder.unavailable(RESULT_ACTOR_POSITIONS, reason)?,
    }
    builder.declare(
        AUCTION_SUN,
        SourceId(0),
        0,
        vec![Requirement::Optional("Auction room light")],
        vec![],
    )?;
    match scan(raw, auction_sun) {
        Ok(direction) => builder.insert(
            AUCTION_SUN,
            AuctionSun {
                direction: point(direction),
            },
            false,
        )?,
        Err(reason) => builder.unavailable(AUCTION_SUN, reason)?,
    }
    builder.declare(
        SMOKE_EMITTER,
        SourceId(0),
        0,
        vec![Requirement::Optional("Fixed chimney smoke")],
        vec![],
    )?;
    match scan(raw, smoke_emitter) {
        Ok(position) => builder.insert(
            SMOKE_EMITTER,
            SmokeEmitter {
                position: point(position),
            },
            false,
        )?,
        Err(reason) => builder.unavailable(SMOKE_EMITTER, reason)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests;

//! Native ambient references are normalized against the same model registrations
//! used by the model loader. Nothing native is retained in the resulting item.
use super::*;
use crate::executable::transport::shapes;
use crate::game_data::{
    Absence,
    transport::{AmbientDefaults, ShipModel},
};

pub(crate) fn extract(raw: &RawPe<'_>) -> Result<AmbientDefaults, Absence> {
    let map_error = |s: String| {
        if s.contains("ambiguous") {
            Absence::Ambiguous
        } else {
            Absence::Missing
        }
    };
    let transport = select(raw, Family::Transport).map_err(map_error)?;
    let actors = select(raw, Family::Actors).map_err(map_error)?;
    let handles: [u32; 4] = std::array::from_fn(|i| transport[28 + i].handle);
    if handles.iter().copied().collect::<BTreeSet<_>>().len() != 4 {
        return Err(Absence::Malformed);
    }
    let mut ships = BTreeSet::new();
    let mut hook_ticks = BTreeSet::new();
    let mut rope_ticks = BTreeSet::new();
    let mut lengths = BTreeSet::new();
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        for (offset, b) in bytes.windows(11).enumerate() {
            // MOV reg,[index*4+table], with no base register. Validate all four
            // entries against the four ship registration roles, in source order.
            if shapes::DWORD_TABLE.matches(b) {
                let table = word(b, 3);
                if let Ok(entries) = raw.at(UserVa(table), 16) {
                    let mut rows = [ShipModel::Liner; 4];
                    let mut seen = BTreeSet::new();
                    for (i, row) in rows.iter_mut().enumerate() {
                        if let Some(slot) = handles.iter().position(|&v| v == word(entries, i * 4))
                        {
                            seen.insert(slot);
                            *row = [
                                ShipModel::Liner,
                                ShipModel::Cruise,
                                ShipModel::Cargo,
                                ShipModel::Tanker,
                            ][slot];
                        }
                    }
                    if seen.len() == 4 {
                        ships.insert((table, rows));
                    }
                }
            }
            // The shared sequence tick is passed to both hook and rope
            // locators. A table position or an arbitrary global is insufficient.
            if shapes::ACCUMULATOR_LOAD.matches(b) && shapes::DWORD_ABSOLUTE.matches(&b[5..]) {
                let tick = word(b, 1);
                let locator = word(b, 7);
                if locator == actors[14].handle {
                    hook_ticks.insert(tick);
                }
                if locator == actors[15].handle {
                    rope_ticks.insert(tick);
                }
            }
            // Rope rescale divides by the retained length, loads the registered
            // rope handle and writes the new length to the same source field.
            if shapes::FLOAT_DIVIDE.matches(b) {
                let length = word(b, 2);
                let tail = &bytes[offset..bytes.len().min(offset + 128)];
                let same_store = tail
                    .windows(6)
                    .any(|v| shapes::FLOAT_STORE.matches(v) && word(v, 2) == length);
                let rope = tail.windows(5).any(|v| {
                    shapes::ACCUMULATOR_LOAD.matches(v) && word(v, 1) == actors[11].handle
                });
                if same_store && rope {
                    lengths.insert(length);
                }
            }
        }
    }
    let (_, ships) = one(ships)?;
    let tick = one(hook_ticks.intersection(&rope_ticks).copied().collect())?;
    let length = one(lengths)?;
    let sequence_tick = word(raw.at(UserVa(tick), 4).map_err(|_| Absence::Malformed)?, 0);
    let rope_length = f32::from_bits(word(
        raw.at(UserVa(length), 4).map_err(|_| Absence::Malformed)?,
        0,
    ));
    if !rope_length.is_finite() {
        return Err(Absence::Malformed);
    }
    Ok(AmbientDefaults {
        ships,
        sequence_tick,
        rope_length,
    })
}
fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn one<T: Ord>(mut values: BTreeSet<T>) -> Result<T, Absence> {
    match values.len() {
        0 => Err(Absence::Missing),
        1 => values.pop_first().ok_or(Absence::Missing),
        _ => Err(Absence::Ambiguous),
    }
}

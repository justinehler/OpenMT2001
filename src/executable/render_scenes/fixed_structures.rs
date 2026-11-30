//! The fixed city structures, read from the routine that places them
//! (original 004891f0). It builds its table on the stack and then walks it, so
//! the straight-line setup is evaluated and the loop supplies the columns.
use super::*;
use crate::game_data::presentation::{FixedStructure, FixedStructures};

/// What a register or stack word holds during the setup.
#[derive(Clone, Copy)]
enum Value {
    Number(u32),
    /// The address of a stack word, as an offset from the entry stack pointer.
    Stack(i64),
    Unknown,
}

/// The registers and stack as the loop finds them.
struct Setup {
    registers: [Value; 8],
    words: BTreeMap<i64, Value>,
    /// The stack pointer, as an offset from its value on entry.
    esp: i64,
}

impl Setup {
    fn number(&self, offset: i64) -> Option<u32> {
        match self.words.get(&offset)? {
            Value::Number(value) => Some(*value),
            _ => None,
        }
    }
}

/// A `[esp+disp]` operand: the instruction's register field, the
/// displacement and the operand's length with its ModRM and SIB bytes.
fn stack_operand(c: &[u8]) -> Option<(usize, i64, usize)> {
    let (&modrm, &sib) = (c.first()?, c.get(1)?);
    if modrm & 7 != 4 || sib != 0x24 {
        return None;
    }
    let register = usize::from(modrm >> 3 & 7);
    match modrm >> 6 {
        1 => Some((register, i64::from(*c.get(2)? as i8), 3)),
        2 => Some((register, i64::from(word(c, 2)? as i32), 6)),
        _ => None,
    }
}

/// Runs the setup from its frame reservation. Anything but constant and stack
/// moves rejects the candidate.
fn evaluate(c: &[u8]) -> Option<Setup> {
    if !matches(c, 0, 0x81, 0xff, Some((0xff, 0xec)), 6) {
        return None;
    }
    let mut setup = Setup {
        registers: [Value::Unknown; 8],
        words: BTreeMap::new(),
        esp: -i64::from(word(c, 2)? as i32),
    };
    let mut at = 6;
    while at < c.len() {
        let c = &c[at..];
        at += match c[0] {
            0x50..=0x57 => {
                setup.esp -= 4;
                setup
                    .words
                    .insert(setup.esp, setup.registers[usize::from(c[0] & 7)]);
                1
            }
            0xb8..=0xbf => {
                setup.registers[usize::from(c[0] & 7)] = Value::Number(word(c, 1)?);
                5
            }
            0x33 => {
                let modrm = *c.get(1)?;
                if modrm >> 6 != 3 || modrm >> 3 & 7 != modrm & 7 {
                    return None;
                }
                setup.registers[usize::from(modrm & 7)] = Value::Number(0);
                2
            }
            0x89 => {
                let (register, displacement, len) = stack_operand(&c[1..])?;
                setup
                    .words
                    .insert(setup.esp + displacement, setup.registers[register]);
                1 + len
            }
            0xc7 => {
                let (0, displacement, len) = stack_operand(&c[1..])? else {
                    return None;
                };
                let value = Value::Number(word(c, 1 + len)?);
                setup.words.insert(setup.esp + displacement, value);
                5 + len
            }
            0x8d => {
                let (register, displacement, len) = stack_operand(&c[1..])?;
                setup.registers[register] = Value::Stack(setup.esp + displacement);
                1 + len
            }
            _ => return None,
        };
    }
    (at == c.len()).then_some(setup)
}

/// Where the loop finds each column, relative to its own stack pointer.
struct Loop {
    category: i64,
    block: i64,
    z_offset: i64,
    record_stride: u32,
    object_stride: u32,
    object_end: u32,
}

/// The loop begins by loading the model category by row. Its tail reloads the
/// block id above the call arguments still pushed, steps the object and record
/// pointers and the row, converts the row's integer offset and compares the
/// object pointer with the end of the object array.
fn placement_loop(c: &[u8]) -> Option<Loop> {
    // mov ebp, [esp+edi+category]
    if !matches(c, 0, 0x8b, 0xff, Some((0xff, 0x6c)), 4) || c[2] != 0x3c {
        return None;
    }
    let category = i64::from(c[3] as i8);
    let tail = (4..0x180).find(|&at| {
        // mov ecx,[esp+edi+block]; add esi; add esp; add ebp
        matches(c, at, 0x8b, 0xff, Some((0xff, 0x4c)), 4)
            && c[at + 2] == 0x3c
            && matches(c, at + 4, 0x81, 0xff, Some((0xff, 0xc6)), 6)
            && matches(c, at + 10, 0x83, 0xff, Some((0xff, 0xc4)), 3)
            && matches(c, at + 13, 0x83, 0xff, Some((0xff, 0xc5)), 3)
    })?;
    let pushed = i64::from(*c.get(tail + 12)?);
    let end =
        (tail + 16..tail + 0x80).find(|&at| matches(c, at, 0x81, 0xff, Some((0xff, 0xfe)), 6))?;
    let step = (tail + 16..end).find(|&at| {
        // add edi, 4
        matches(c, at, 0x83, 0xff, Some((0xff, 0xc7)), 3) && c[at + 2] == 4
    })?;
    // fild dword [esp+edi+z]
    let convert = (step + 3..end).find(|&at| {
        matches(c, at, 0xdb, 0xff, Some((0xff, 0x44)), 4) && c.get(at + 2) == Some(&0x3c)
    })?;
    Some(Loop {
        category,
        block: i64::from(c[tail + 3] as i8) - pushed,
        z_offset: i64::from(c[convert + 3] as i8) + 4,
        record_stride: u32::from(*c.get(tail + 15)?),
        object_stride: word(c, tail + 6)?,
        object_end: word(c, end + 2)?,
    })
}

fn table(setup: &Setup, columns: &Loop) -> Option<Vec<FixedStructure>> {
    // The object pointer lives in esi; the record pointer is the one stack
    // address the setup stores.
    let Value::Number(first) = setup.registers[6] else {
        return None;
    };
    let span = columns.object_end.checked_sub(first)?;
    if columns.object_stride == 0 || span % columns.object_stride != 0 {
        return None;
    }
    let count = span / columns.object_stride;
    let mut records = setup.words.values().filter_map(|value| match value {
        Value::Stack(offset) => Some(*offset),
        _ => None,
    });
    let (record, None) = (records.next()?, records.next()) else {
        return None;
    };
    if !(1..=16).contains(&count) || columns.record_stride % 4 != 0 {
        return None;
    }
    (0..i64::from(count))
        .map(|row| {
            let column = |base: i64| setup.number(setup.esp + base + row * 4);
            Some(FixedStructure {
                block: u8::try_from(column(columns.block)?)
                    .ok()
                    .filter(|block| *block < 52)?,
                category: u8::try_from(column(columns.category)?).ok()?,
                z_offset: column(columns.z_offset)? as i32,
                variation: setup.number(record + row * i64::from(columns.record_stride))?,
            })
        })
        .collect()
}

pub(super) fn locate(raw: &RawPe<'_>) -> Result<FixedStructures, Absence> {
    let mut found = None;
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
        for at in 0..code.len() {
            // The loop follows the setup's `xor edi, edi`.
            if !matches(code, at, 0x8b, 0xff, Some((0xff, 0x6c)), 4)
                || !code[..at].ends_with(&[0x33, 0xff])
            {
                continue;
            }
            let Some(columns) = placement_loop(&code[at..]) else {
                continue;
            };
            let rows = (at.saturating_sub(0x200)..at)
                .find_map(|start| evaluate(&code[start..at]))
                .and_then(|setup| table(&setup, &columns))
                .ok_or(Absence::Malformed)?;
            if found.replace(FixedStructures { rows }).is_some() {
                return Err(Absence::Ambiguous);
            }
        }
    }
    found.ok_or(Absence::Missing)
}

#[cfg(test)]
mod tests;

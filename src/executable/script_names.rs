//! AI callback symbols from the supplied timetable switch, never embedded text.
use super::{
    raw_pe::RawPe,
    registrations::{Instruction, decode_instruction},
    schema::UserVa,
};

const EXECUTE: u32 = 0x2000_0000;
const MAX_CODE: usize = 32 * 1024 * 1024;
const MAX_NAME: u32 = 128;
const KEYS: [u32; 3] = [0x53ca4c, 0x53ca58, 0x53ca70];

pub struct Bindings {
    names: [String; 3],
}
impl Bindings {
    pub fn name(&self, canonical: u32) -> Result<&str, String> {
        let index = KEYS
            .iter()
            .position(|&key| key == canonical)
            .ok_or_else(|| format!("unknown AI callback role {canonical:08x}"))?;
        Ok(&self.names[index])
    }
}

fn executable(raw: &RawPe<'_>, address: UserVa) -> bool {
    raw.sections().iter().any(|section| {
        section.characteristics & EXECUTE != 0
            && address
                .0
                .checked_sub(raw.base().0)
                .and_then(|rva| rva.checked_sub(section.rva))
                .is_some_and(|delta| delta < section.raw.len as u32)
    })
}

fn instruction(raw: &RawPe<'_>, pc: &mut UserVa) -> Option<Instruction> {
    // Read just the decoded instruction, including at a section's end.
    let mut bytes = Vec::new();
    for n in 0..16 {
        bytes.push(*raw.at(UserVa(pc.0.checked_add(n)?), 1).ok()?.first()?);
        if let Some((instruction, len)) = decode_instruction(&bytes, *pc) {
            pc.0 = pc.0.checked_add(len as u32)?;
            return Some(instruction);
        }
    }
    None
}

fn word(raw: &RawPe<'_>, address: UserVa) -> Option<u32> {
    Some(u32::from_le_bytes(
        raw.at(address, 4).ok()?.try_into().ok()?,
    ))
}

fn symbol(raw: &RawPe<'_>, address: UserVa) -> Option<String> {
    let mut bytes = Vec::new();
    for n in 0..MAX_NAME {
        let byte = raw.at(UserVa(address.0.checked_add(n)?), 1).ok()?[0];
        if byte == 0 {
            return (!bytes.is_empty())
                .then(|| String::from_utf8(bytes).ok())
                .flatten();
        }
        if !(byte.is_ascii_alphabetic() || byte == b'_' || (n != 0 && byte.is_ascii_digit())) {
            return None;
        }
        bytes.push(byte);
    }
    None
}

// 0x467220: three cases load the character field, push a delay and a
// supplied symbol, then converge on the SAME receiver/scheduler call. Case
// numbers are engine timetable modes, not a signature of the symbol contents.
fn case(raw: &RawPe<'_>, mut pc: UserVa) -> Option<(String, UserVa, u32, UserVa)> {
    if !executable(raw, pc) {
        return None;
    }
    let Instruction::Load {
        destination,
        base: 6,
        displacement: 0x150,
    } = instruction(raw, &mut pc)?
    else {
        return None;
    };
    if instruction(raw, &mut pc)? != Instruction::PushRegister(destination)
        || !matches!(instruction(raw, &mut pc)?, Instruction::Push(_))
    {
        return None;
    }
    let Instruction::Push(pointer) = instruction(raw, &mut pc)? else {
        return None;
    };
    let name = symbol(raw, UserVa(pointer))?;
    // A case may branch to the common scheduler or fall through into it.
    match raw.at(pc, 1).ok()?[0] {
        0xeb => {
            let displacement = raw.at(UserVa(pc.0.checked_add(1)?), 1).ok()?[0] as i8;
            pc.0 =
                pc.0.checked_add(2)?
                    .checked_add_signed(i32::from(displacement))?;
        }
        0xe9 => {
            let displacement = word(raw, UserVa(pc.0.checked_add(1)?))? as i32;
            pc.0 = pc.0.checked_add(5)?.checked_add_signed(displacement)?;
        }
        _ => {}
    }
    if !executable(raw, pc) {
        return None;
    }
    let common = pc;
    let Instruction::MovImmediate {
        register: 1,
        value: receiver,
    } = instruction(raw, &mut pc)?
    else {
        return None;
    };
    let Instruction::Call(scheduler) = instruction(raw, &mut pc)? else {
        return None;
    };
    if !raw.contains_virtual(UserVa(receiver), 4) || !executable(raw, scheduler) {
        return None;
    }
    Some((name, common, receiver, scheduler))
}

pub fn discover(raw: &RawPe<'_>) -> Result<Bindings, String> {
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len));
    if total.is_none_or(|n| n > MAX_CODE) {
        return Err("AI callback discovery section bound exceeded".into());
    }
    let mut found = None;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        let bytes = raw.file_at(section.raw)?;
        for offset in 0..bytes.len().saturating_sub(6) {
            // PE32 indirect switch: jmp [eax*4 + table]. Decode the operand;
            // no code address, string bytes or short digest is a search key.
            if bytes.get(offset..offset + 3) != Some(&[0xff, 0x24, 0x85]) {
                continue;
            }
            let table = u32::from_le_bytes(
                bytes[offset + 3..offset + 7]
                    .try_into()
                    .map_err(|_| "switch operand")?,
            );
            let Some(entries) = (0..6)
                .map(|n| word(raw, UserVa(table.checked_add(n * 4)?)))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            if entries[0] != entries[1] || entries[2] == entries[0] {
                continue;
            }
            let Some(cases) = [4, 3, 5]
                .map(|index| case(raw, UserVa(entries[index])))
                .into_iter()
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            if cases
                .iter()
                .any(|c| (c.1, c.2, c.3) != (cases[0].1, cases[0].2, cases[0].3))
                || cases[0].0 == cases[1].0
                || cases[0].0 == cases[2].0
                || cases[1].0 == cases[2].0
            {
                continue;
            }
            if found.is_some() {
                return Err("ambiguous AI callback timetable graph".into());
            }
            found = Some(Bindings {
                names: [cases[0].0.clone(), cases[1].0.clone(), cases[2].0.clone()],
            });
        }
    }
    found
        .ok_or_else(|| "AI scripting requires supplied callback timetable graph and symbols".into())
}

#[cfg(test)]
mod tests;

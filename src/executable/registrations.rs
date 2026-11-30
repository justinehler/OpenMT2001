//! Static registration extraction. Only a bounded x86 instruction grammar is
//! decoded; the supplied code is never executed or copied into engine code.

pub mod names;
pub(crate) mod script_numbers;

use std::collections::BTreeSet;

use super::{raw_pe::RawPe, schema::*};

const EXECUTE: u32 = 0x2000_0000;
const WRITE: u32 = 0x8000_0000;
const MAX_CODE: usize = 32 * 1024 * 1024;
const MAX_RECORDS: usize = 16_384;
const MAX_NAME: usize = 256;

/// The supported, generic PE32 instruction subset. Unknown instructions stop a
/// candidate; discovery never treats their operands as registrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instruction {
    Push(u32),
    MovImmediate {
        register: u8,
        value: u32,
    },
    Call(UserVa),
    Return,
    ReturnPop(u16),
    PushRegister(u8),
    PopRegister(u8),
    MovRegister {
        destination: u8,
        source: u8,
    },
    Load {
        destination: u8,
        base: u8,
        displacement: i32,
    },
    StackAdjust(i32),
    FloatLoad {
        width: u8,
        base: u8,
        displacement: i32,
    },
    FloatStorePop {
        width: u8,
        base: u8,
        displacement: i32,
    },
    Nop,
}

pub fn decode_instruction(bytes: &[u8], address: UserVa) -> Option<(Instruction, usize)> {
    let word = || Some(u32::from_le_bytes(bytes.get(1..5)?.try_into().ok()?));
    match *bytes.first()? {
        0x68 => Some((Instruction::Push(word()?), 5)),
        0x6a => Some((Instruction::Push(i32::from(*bytes.get(1)? as i8) as u32), 2)),
        op @ 0xb8..=0xbf => Some((
            Instruction::MovImmediate {
                register: op - 0xb8,
                value: word()?,
            },
            5,
        )),
        0xe8 => Some((
            Instruction::Call(UserVa(address.0.wrapping_add(5).wrapping_add(word()?))),
            5,
        )),
        0x50..=0x57 => Some((Instruction::PushRegister(bytes[0] - 0x50), 1)),
        0x58..=0x5f => Some((Instruction::PopRegister(bytes[0] - 0x58), 1)),
        0xc2 => Some((
            Instruction::ReturnPop(u16::from_le_bytes(bytes.get(1..3)?.try_into().ok()?)),
            3,
        )),
        0x8b => {
            let modrm = *bytes.get(1)?;
            let destination = (modrm >> 3) & 7;
            if modrm >> 6 == 3 {
                Some((
                    Instruction::MovRegister {
                        destination,
                        source: modrm & 7,
                    },
                    2,
                ))
            } else {
                let (base, displacement, len) = memory_operand(bytes.get(1..)?)?;
                Some((
                    Instruction::Load {
                        destination,
                        base,
                        displacement,
                    },
                    len + 1,
                ))
            }
        }
        0x83 => {
            let modrm = *bytes.get(1)?;
            let immediate = i32::from(*bytes.get(2)? as i8);
            let change = match modrm {
                0xc4 => immediate,
                0xec => -immediate,
                _ => return None,
            };
            Some((Instruction::StackAdjust(change), 3))
        }
        opcode @ (0xd9 | 0xdd) => {
            let operation = (*bytes.get(1)? >> 3) & 7;
            let (base, displacement, len) = memory_operand(bytes.get(1..)?)?;
            let width = if opcode == 0xd9 { 4 } else { 8 };
            let instruction = match operation {
                0 => Instruction::FloatLoad {
                    width,
                    base,
                    displacement,
                },
                3 => Instruction::FloatStorePop {
                    width,
                    base,
                    displacement,
                },
                _ => return None,
            };
            Some((instruction, len + 1))
        }
        0xc3 => Some((Instruction::Return, 1)),
        0x90 => Some((Instruction::Nop, 1)),
        _ => None,
    }
}

// Decode base-only PE32 memory operands, including ESP's no-index SIB form.
// Indexed and absolute operands are outside the binder grammar and fail closed.
fn memory_operand(bytes: &[u8]) -> Option<(u8, i32, usize)> {
    let modrm = *bytes.first()?;
    let mode = modrm >> 6;
    if mode == 3 {
        return None;
    }
    let mut base = modrm & 7;
    let mut len = 1;
    if base == 4 {
        let sib = *bytes.get(len)?;
        if (sib >> 3) & 7 != 4 {
            return None;
        }
        base = sib & 7;
        len += 1;
    }
    let displacement = match mode {
        0 if base == 5 => return None,
        0 => 0,
        1 => {
            let value = i32::from(*bytes.get(len)? as i8);
            len += 1;
            value
        }
        2 => {
            let value = i32::from_le_bytes(bytes.get(len..len + 4)?.try_into().ok()?);
            len += 4;
            value
        }
        _ => return None,
    };
    Some((base, displacement, len))
}

/// Native identities are evidence for roles, never engine dispatch addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BindingGraph {
    pub receiver: UserVa,
    pub binder: UserVa,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumericValues {
    /// Exactly one occurrence of every ordinal in 0..count; order may vary.
    Ordinals,
    /// A complete ordinal family emitted consecutively in either direction.
    /// This separates a table from following constants that restart at zero.
    ConsecutiveOrdinals,
    /// Nonnegative, exactly represented integer values (e.g. language IDs).
    Integers,
}

#[derive(Clone, Copy, Debug)]
pub struct NumericSpec {
    pub count: usize,
    pub values: NumericValues,
}

#[derive(Debug)]
pub struct NumericRegistration<'a> {
    pub name: &'a [u8],
    pub value: u32,
}

#[derive(Debug)]
pub struct NumericRegistrations<'a> {
    pub graph: BindingGraph,
    pub entries: Vec<NumericRegistration<'a>>,
}

#[derive(Clone, Copy)]
struct Call {
    name: UserVa,
    bits: u32,
    graph: BindingGraph,
}

fn numeric_call(bytes: &[u8], address: UserVa) -> Option<(Call, usize)> {
    let mut at = 0;
    let mut next = || {
        let decoded =
            decode_instruction(bytes.get(at..)?, UserVa(address.0.checked_add(at as u32)?))?;
        at += decoded.1;
        Some(decoded.0)
    };
    let Instruction::Push(name) = next()? else {
        return None;
    };
    let Instruction::Push(bits) = next()? else {
        return None;
    };
    // ECX is the PE32 thiscall receiver. Other MOV registers cannot bind it.
    let Instruction::MovImmediate {
        register: 1,
        value: receiver,
    } = next()?
    else {
        return None;
    };
    let Instruction::Call(binder) = next()? else {
        return None;
    };
    Some((
        Call {
            name: UserVa(name),
            bits,
            graph: BindingGraph {
                receiver: UserVa(receiver),
                binder,
            },
        },
        at,
    ))
}

fn integer(bits: u32) -> Option<u32> {
    let number = f32::from_bits(bits);
    (number.is_finite()
        && number >= 0.
        && f64::from(number) <= f64::from(u32::MAX)
        && number.fract() == 0.)
        .then_some(number as u32)
}

fn section_has(raw: &RawPe<'_>, address: UserVa, flag: u32) -> bool {
    address.0.checked_sub(raw.base().0).is_some_and(|rva| {
        raw.sections().iter().any(|s| {
            s.characteristics & flag != 0
                && rva
                    .checked_sub(s.rva)
                    .is_some_and(|delta| u64::from(delta) < s.mapped_len())
        })
    })
}

fn validate_graph(raw: &RawPe<'_>, graph: BindingGraph) -> Result<(), String> {
    if !graph.receiver.0.is_multiple_of(4)
        || !raw.contains_virtual(graph.receiver, 4)
        || !section_has(raw, graph.receiver, WRITE)
        || section_has(raw, graph.receiver, EXECUTE)
        || !section_has(raw, graph.binder, EXECUTE)
        || raw.at(graph.binder, 1).is_err()
    {
        return Err("registration receiver/binder has an invalid section role".into());
    }
    validate_numeric_binder(raw, graph.binder)
}

// A numeric thiscall binder consumes a stack float, widens it for the VM,
// calls the value and name helpers using the receiver's VM pointer, restores
// its stack and returns over two arguments. Validate these roles rather than
// comparing a native function address or a copied instruction window.
fn validate_numeric_binder(raw: &RawPe<'_>, start: UserVa) -> Result<(), String> {
    let mut address = start;
    let mut stack = 0i32;
    let mut receiver_registers = BTreeSet::from([1u8]);
    let mut receiver_loads = 0;
    let mut float_loads = 0;
    let mut float_stores = 0;
    let mut calls = 0;
    for _ in 0..64 {
        let mut buffer = [0; 15];
        let mut length = 0;
        for (delta, byte) in buffer.iter_mut().enumerate() {
            let Some(at) = address.0.checked_add(delta as u32) else {
                break;
            };
            let Ok(source) = raw.at(UserVa(at), 1) else {
                break;
            };
            *byte = source[0];
            length += 1;
        }
        let (instruction, len) = decode_instruction(&buffer[..length], address)
            .ok_or("unsupported numeric binder instruction")?;
        raw.at(address, len)?;
        if !section_has(raw, address, EXECUTE) {
            return Err("numeric binder left executable section".into());
        }
        match instruction {
            Instruction::Nop => {}
            Instruction::PushRegister(_) => stack -= 4,
            Instruction::PopRegister(_) => stack += 4,
            Instruction::StackAdjust(change) => stack += change,
            Instruction::MovRegister {
                destination,
                source,
            } => {
                if receiver_registers.contains(&source) {
                    receiver_registers.insert(destination);
                } else {
                    receiver_registers.remove(&destination);
                }
            }
            Instruction::Load {
                destination,
                base,
                displacement,
            } => {
                if receiver_registers.contains(&base) && displacement == 0 {
                    receiver_loads += 1;
                }
                receiver_registers.remove(&destination);
            }
            Instruction::FloatLoad {
                width: 4,
                base: 4,
                displacement,
            } if stack.checked_add(displacement) == Some(4) => float_loads += 1,
            Instruction::FloatStorePop {
                width: 8,
                base: 4,
                displacement: 0,
            } if stack <= -8 => float_stores += 1,
            Instruction::Call(target)
                if section_has(raw, target, EXECUTE) && raw.at(target, 1).is_ok() =>
            {
                calls += 1;
                // PE32 caller-saved registers cannot carry receiver identity
                // across an opaque helper call.
                receiver_registers.retain(|register| ![0, 1, 2].contains(register));
            }
            Instruction::ReturnPop(8)
                if stack == 0
                    && float_loads == 1
                    && float_stores == 1
                    && calls == 2
                    && receiver_loads == 2 =>
            {
                return Ok(());
            }
            _ => return Err("incorrect numeric binder role".into()),
        }
        address = UserVa(
            address
                .0
                .checked_add(len as u32)
                .ok_or("binder address overflow")?,
        );
    }
    Err("numeric binder instruction bound exceeded".into())
}

/// A terminated name may end at a raw-section boundary; no trailing padding is
/// required. The caller chooses the appropriate text encoding for its client.
pub fn name_at<'a>(raw: &'a RawPe<'_>, address: UserVa, bound: usize) -> Result<&'a [u8], String> {
    if bound == 0 || bound > MAX_NAME {
        return Err("registration name bound exceeded".into());
    }
    for len in 0..bound {
        let byte = raw.at(
            UserVa(
                address
                    .0
                    .checked_add(len as u32)
                    .ok_or("name address overflow")?,
            ),
            1,
        )?[0];
        if byte == 0 {
            if len == 0 {
                return Err("empty registration name".into());
            }
            return raw.at(address, len);
        }
    }
    Err("unterminated registration name".into())
}

/// Discover a unique complete family. For families whose integer values do
/// not distinguish them from unrelated registrations, use numeric_at() after
/// resolving their native location through metadata or supplied-script links.
pub fn discover_numeric<'a>(
    raw: &'a RawPe<'_>,
    spec: NumericSpec,
) -> Result<NumericRegistrations<'a>, String> {
    if spec.count == 0 || spec.count > MAX_RECORDS {
        return Err("registration count bound exceeded".into());
    }
    let total = raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len))
        .ok_or("code size overflow")?;
    if total > MAX_CODE {
        return Err("registration discovery code bound exceeded".into());
    }
    let mut found = None;
    let mut calls = Vec::new();
    let mut work = 0usize;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        let bytes = raw.file_at(section.raw)?;
        let start = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or("code address overflow")?;
        let mut offset = 0;
        calls.clear();
        while offset < bytes.len() {
            if let Some((call, len)) = numeric_call(&bytes[offset..], UserVa(start + offset as u32))
            {
                calls.push(call);
                if calls.len() > MAX_RECORDS {
                    return Err("registration run bound exceeded".into());
                }
                offset += len;
            } else {
                // Permit alignment NOPs, bounded by the section/code-size cap.
                if bytes[offset] != 0x90 {
                    inspect_run(raw, &calls, spec, &mut found, &mut work)?;
                    calls.clear();
                }
                offset += 1;
            }
        }
        inspect_run(raw, &calls, spec, &mut found, &mut work)?;
    }
    found.ok_or_else(|| "missing or malformed registration family".into())
}

/// Decode a family at a caller-resolved native location. A language client
/// supplies count 97 and Integers, validates its script/name relationships and
/// requires the returned graph to agree with registration_data().graph. This
/// avoids assuming that a long run of arbitrary integer values is unique.
pub fn numeric_at<'a>(
    raw: &'a RawPe<'_>,
    start: UserVa,
    spec: NumericSpec,
) -> Result<NumericRegistrations<'a>, String> {
    if spec.count == 0 || spec.count > MAX_RECORDS {
        return Err("registration count bound exceeded".into());
    }
    let mut address = start;
    let mut calls = Vec::with_capacity(spec.count);
    for _ in 0..spec.count {
        if !section_has(raw, address, EXECUTE) {
            return Err("registration outside executable section".into());
        }
        let mut bytes = [0; 20];
        let mut length = 0;
        for (delta, byte) in bytes.iter_mut().enumerate() {
            let Some(at) = address.0.checked_add(delta as u32) else {
                break;
            };
            let Ok(source) = raw.at(UserVa(at), 1) else {
                break;
            };
            *byte = source[0];
            length += 1;
        }
        let (call, len) =
            numeric_call(&bytes[..length], address).ok_or("malformed numeric registration")?;
        raw.at(address, len)?;
        calls.push(call);
        address = UserVa(
            address
                .0
                .checked_add(len as u32)
                .ok_or("registration address overflow")?,
        );
    }
    validate_window(raw, &calls, spec)?.ok_or_else(|| "incorrect registration values".into())
}

fn inspect_run<'a>(
    raw: &'a RawPe<'_>,
    calls: &[Call],
    spec: NumericSpec,
    found: &mut Option<NumericRegistrations<'a>>,
    work: &mut usize,
) -> Result<(), String> {
    let windows = calls.len().saturating_sub(spec.count - 1);
    *work = work
        .checked_add(
            windows
                .checked_mul(calls.len())
                .ok_or("registration work overflow")?,
        )
        .ok_or("registration work overflow")?;
    if *work > 4_000_000 {
        return Err("registration discovery work bound exceeded".into());
    }
    for (start, window) in calls.windows(spec.count).enumerate() {
        // A complete ordinal family cannot be an interior slice of a larger
        // complete family. Adjacent unrelated high values are distractors,
        // not evidence that the smaller family is incomplete.
        if spec.values != NumericValues::Integers && is_subfamily(calls, start, spec.count) {
            continue;
        }
        if let Some(candidate) = validate_window(raw, window, spec)? {
            if found.is_some() {
                return Err("ambiguous registration family".into());
            }
            *found = Some(candidate);
        }
    }
    Ok(())
}

fn is_subfamily(calls: &[Call], start: usize, count: usize) -> bool {
    let graph = calls[start].graph;
    let mut values: BTreeSet<_> = (0..count as u32).collect();
    let mut left = start.checked_sub(1);
    let mut right = Some(start + count);
    while left.is_some() || right.is_some() {
        for (cursor, backwards) in [(&mut left, true), (&mut right, false)] {
            let Some(index) = *cursor else { continue };
            let next = calls
                .get(index)
                .filter(|call| call.graph == graph)
                .and_then(|call| integer(call.bits));
            match next {
                Some(value) if values.insert(value) => {
                    if values.last().copied() == Some(values.len() as u32 - 1) {
                        return true;
                    }
                    *cursor = if backwards {
                        index.checked_sub(1)
                    } else {
                        Some(index + 1)
                    };
                }
                _ => *cursor = None,
            }
        }
    }
    false
}

fn validate_window<'a>(
    raw: &'a RawPe<'_>,
    calls: &[Call],
    spec: NumericSpec,
) -> Result<Option<NumericRegistrations<'a>>, String> {
    let Some(values) = calls
        .iter()
        .map(|call| integer(call.bits))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    if spec.values != NumericValues::Integers {
        let ordinals: BTreeSet<_> = values.iter().copied().collect();
        if ordinals.len() != spec.count || ordinals.iter().copied().ne(0..spec.count as u32) {
            return Ok(None);
        }
    }
    if spec.values == NumericValues::ConsecutiveOrdinals
        && !values
            .windows(2)
            .all(|pair| pair[0].checked_add(1) == Some(pair[1]))
        && !values
            .windows(2)
            .all(|pair| pair[1].checked_add(1) == Some(pair[0]))
    {
        return Ok(None);
    }
    let graph = calls[0].graph;
    if calls.iter().any(|call| call.graph != graph) {
        return Err("inconsistent registration receiver/binder graph".into());
    }
    validate_graph(raw, graph)?;
    let mut names = BTreeSet::new();
    let mut entries = Vec::with_capacity(spec.count);
    for (call, value) in calls.iter().zip(values) {
        let name = name_at(raw, call.name, MAX_NAME)?;
        if !names.insert(name) {
            return Err("duplicate registration name".into());
        }
        entries.push(NumericRegistration { name, value });
    }
    Ok(Some(NumericRegistrations { graph, entries }))
}

/// Reusable for both the 33-entry demand table and its 32-entry commodity
/// prefix. Table location is supplied by the resolver, not inferred from text.
pub fn name_table<'a>(
    raw: &'a RawPe<'_>,
    table: UserVa,
    count: usize,
) -> Result<Vec<&'a [u8]>, String> {
    if count == 0 || count > MAX_RECORDS {
        return Err("name table count bound exceeded".into());
    }
    let pointers = raw.at(table, count * 4)?;
    let mut names = Vec::with_capacity(count);
    for pointer in pointers.as_chunks::<4>().0 {
        let address = UserVa(u32::from_le_bytes(*pointer));
        if !section_has(raw, address, EXECUTE) {
            return Err("name stub outside executable section".into());
        }
        let (Instruction::MovImmediate { register: 0, value }, len) =
            decode_instruction(raw.at(address, 5)?, address).ok_or("malformed name stub")?
        else {
            return Err("unsupported name stub".into());
        };
        let tail = UserVa(
            address
                .0
                .checked_add(len as u32)
                .ok_or("name stub overflow")?,
        );
        if decode_instruction(raw.at(tail, 1)?, tail) != Some((Instruction::Return, 1)) {
            return Err("unterminated name stub".into());
        }
        names.push(name_at(raw, UserVa(value), MAX_NAME)?);
    }
    Ok(names)
}

pub struct Registrations {
    blocks: Vec<Registration>,
    businesses: Vec<Registration>,
    pub graph: BindingGraph,
}

impl Registrations {
    pub fn discover(raw: &RawPe<'_>) -> Result<Self, String> {
        let blocks = discover_numeric(
            raw,
            NumericSpec {
                count: 52,
                values: NumericValues::ConsecutiveOrdinals,
            },
        )?;
        let businesses = discover_numeric(
            raw,
            NumericSpec {
                count: 45,
                values: NumericValues::ConsecutiveOrdinals,
            },
        )?;
        if blocks.graph != businesses.graph {
            return Err("block/business binding roles disagree".into());
        }
        let graph = blocks.graph;
        let convert = |family: NumericRegistrations<'_>| {
            let mut rows: Vec<_> = family
                .entries
                .into_iter()
                .map(|entry| Registration {
                    name: entry.name.to_vec(),
                    ordinal: entry.value,
                    receiver: CanonicalIdentity {
                        address: CanonicalVa(0x93aab0),
                        role: PointerRole::VmReceiver,
                    },
                    binder: CanonicalIdentity {
                        address: CanonicalVa(0x4d64a0),
                        role: PointerRole::Binder,
                    },
                })
                .collect();
            rows.sort_by_key(|entry| entry.ordinal);
            rows
        };
        Ok(Self {
            blocks: convert(blocks),
            businesses: convert(businesses),
            graph,
        })
    }

    pub fn family(&self, family: RegistrationFamily) -> Result<&[Registration], String> {
        match family {
            RegistrationFamily::Blocks => Ok(&self.blocks),
            RegistrationFamily::Businesses => Ok(&self.businesses),
            _ => Err(format!("unresolved {family:?} registrations")),
        }
    }
}

#[cfg(test)]
mod tests;

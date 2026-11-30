//! Authored resident inputs for existing synthetic city fixtures. Never built
//! into normal application code or used as a missing-input fallback.
use super::{raw_pe::RawPe, schema::UserVa};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Keep the fixture's authored data cells and append a separate instruction
/// section that describes their roles. Commodity identities are ordinal rows.
pub fn add_inputs(bytes: &mut Vec<u8>) {
    let raw = RawPe::parse(bytes).unwrap();
    let next_rva = raw
        .sections()
        .iter()
        .map(|s| u64::from(s.rva) + s.mapped_len())
        .max()
        .unwrap();
    let code_rva = u32::try_from((next_rva + 4095) & !4095).unwrap();
    let first_raw = raw.sections().iter().map(|s| s.raw.offset.0).min().unwrap();
    let base = raw.base().0;
    let data_rva = code_rva.checked_add(0x10000).unwrap();
    let data_va = base.checked_add(data_rva).unwrap();
    let commodity = raw.file_offset(UserVa(0x53be98), 32 * 28).unwrap().0;
    let mut data = vec![0; 0x1000];
    // These are metadata for existing authored fixture cells, never instruction
    // operands. Relocate their contents into an independently authored section.
    for (canonical, len, offset) in [
        (0x53a6d8, 188, 0x80),
        (0x53a5c0, 24, 0x300),
        (0x53a5f4, 224, 0x400),
        (0x53a814, 4, 0x600),
        (0x53a54c, 4, 0x900),
    ] {
        data[offset..offset + len].copy_from_slice(raw.at(UserVa(canonical), len).unwrap());
    }
    let pe = word(bytes, 0x3c) as usize;
    let count = u16::from_le_bytes(bytes[pe + 6..pe + 8].try_into().unwrap());
    let optional = u16::from_le_bytes(bytes[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let entry = pe + 24 + optional + usize::from(count) * 40;
    assert!(entry + 80 <= first_raw);
    let code = bytes.len().next_multiple_of(512);
    let data_offset = code + 0xa00;
    bytes.resize(data_offset + data.len(), 0);
    bytes[pe + 6..pe + 8].copy_from_slice(&(count + 2).to_le_bytes());
    put(bytes, entry + 8, 0xa00);
    put(bytes, entry + 12, code_rva);
    put(bytes, entry + 16, 0xa00);
    put(bytes, entry + 20, code as u32);
    put(bytes, entry + 36, 0x60000020);
    let entry = entry + 40;
    put(bytes, entry + 8, data.len() as u32);
    put(bytes, entry + 12, data_rva);
    put(bytes, entry + 16, data.len() as u32);
    put(bytes, entry + 20, data_offset as u32);
    put(bytes, entry + 36, 0xc0000040);
    bytes[data_offset..].copy_from_slice(&data);
    // Labels and numeric defaults share one authored commodity catalogue.
    // Preserve that table rather than introducing a competing ordinal run.
    for i in 0..32 {
        put(bytes, commodity + i * 28, i as u32);
    }
    write_code(
        bytes,
        code,
        [
            data_va + 0x80,
            data_va + 0x300,
            data_va + 0x400,
            data_va + 0x600,
            data_va + 0x900,
        ],
        11,
    );
}

/// Emit one authored memory instruction. Encoded registers, SIB contents and
/// addressing forms deliberately vary; no reference instruction run is copied.
pub(crate) fn memory_instruction(
    bytes: &mut [u8],
    at: usize,
    opcode: &[u8],
    extension: Option<u8>,
    address: u32,
    variant: u8,
) -> (usize, u8) {
    bytes[at..at + opcode.len()].copy_from_slice(opcode);
    let register = extension.unwrap_or(variant.wrapping_add(3) % 8);
    let mut next = at + opcode.len();
    match variant % 3 {
        0 => {
            bytes[next] = (register << 3) | 5;
            next += 1;
        }
        1 => {
            bytes[next] = (2 << 6) | (register << 3) | 4;
            next += 1;
            bytes[next] = ((variant / 3 % 4) << 6)
                | ((variant.wrapping_add(2) % 8) << 3)
                | (variant.wrapping_add(5) % 8);
            next += 1;
        }
        _ => {
            bytes[next] = (2 << 6) | (register << 3) | (variant % 4);
            next += 1;
        }
    }
    put(bytes, next, address);
    (next + 4 - at, register)
}

pub(crate) fn write_code(bytes: &mut [u8], code: usize, targets: [u32; 5], variant: u8) {
    let [classes, speed, animation, boundary, affordability] = targets;
    for field in 0..5 {
        memory_instruction(
            bytes,
            code + field * 41,
            &[0x8d],
            None,
            classes + field as u32 * 4,
            variant.wrapping_add(field as u8),
        );
        // Unrelated authored LEA operands must not interrupt the field group.
        memory_instruction(
            bytes,
            code + field * 41 + 17,
            &[0x8d],
            None,
            0x381d_72a0 + field as u32 * 76,
            variant.wrapping_add(field as u8 + 9),
        );
    }
    for field in 0..6 {
        memory_instruction(
            bytes,
            code + 0x200 + field * 37,
            &[0xd9],
            Some(3),
            speed + field as u32 * 4,
            variant.wrapping_add(field as u8),
        );
    }
    for (row, offset) in [168, 56, 0, 112].into_iter().enumerate() {
        let at = code + 0x400 + row * 43;
        let (len, _) = memory_instruction(
            bytes,
            at,
            &[0x66, 0x8b],
            None,
            animation + offset + 2,
            variant.wrapping_add(row as u8),
        );
        memory_instruction(
            bytes,
            at + len,
            &[0x66, 0x8b],
            None,
            animation + offset,
            variant.wrapping_add(row as u8 + 5),
        );
    }
    for axis in 0..2 {
        let at = code + 0x600 + axis * 71;
        memory_instruction(
            bytes,
            at,
            &[0xdb],
            Some(0),
            boundary,
            variant.wrapping_add(axis as u8),
        );
        let load = at + 23;
        let (len, register) = memory_instruction(
            bytes,
            load,
            &[0x8b],
            None,
            boundary,
            variant.wrapping_add(axis as u8 + 7),
        );
        bytes[load + len] = 0xf7;
        bytes[load + len + 1] = (3 << 6) | (3 << 3) | register;
    }
    let at = code + 0x800;
    memory_instruction(bytes, at, &[0xd9], Some(0), affordability, variant);
    let at = at + 23;
    let (len, _) = memory_instruction(
        bytes,
        at,
        &[0xd8],
        Some(1),
        classes + 32,
        variant.wrapping_add(1),
    );
    bytes[at + len] = 0xde;
    bytes[at + len + 1] = 0xd9;
}

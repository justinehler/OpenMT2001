//! Authored instruction encoder for moved category-admission fixtures.
use crate::executable::raw_pe::RawPe;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
/// Append a separate code section. Bounds, registers and source locations are
/// fixture inputs; no executable payload or reference operands are embedded.
pub fn seed_category_predicate(
    bytes: &mut Vec<u8>,
    table: usize,
    lower: i8,
    upper: i8,
    register: u8,
) -> usize {
    assert!(register < 4);
    let raw = RawPe::parse(bytes).unwrap();
    let data = raw
        .sections()
        .iter()
        .find(|s| table >= s.raw.offset.0 && table + 52 * 88 <= s.raw.offset.0 + s.raw.len)
        .unwrap();
    let address = raw.base().0 + data.rva + (table - data.raw.offset.0) as u32 + 4;
    let rva = raw
        .sections()
        .iter()
        .map(|s| s.rva + s.mapped_len() as u32)
        .max()
        .unwrap()
        .next_multiple_of(4096);
    let count = raw.sections().len();
    let first = raw.sections().iter().map(|s| s.raw.offset.0).min().unwrap();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    let optional = u16::from_le_bytes(bytes[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let entry = pe + 24 + optional + count * 40;
    assert!(entry + 40 <= first);
    let code = bytes.len().next_multiple_of(512);
    bytes.resize(code + 512, 0);
    bytes[pe + 6..pe + 8].copy_from_slice(&((count + 1) as u16).to_le_bytes());
    bytes[entry..entry + 40].fill(0);
    for (field, value) in [
        (8, 512),
        (12, rva),
        (16, 512),
        (20, code as u32),
        (36, 0x60000020),
    ] {
        put(bytes, entry + field, value);
    }
    // Encode one authored instruction at a time, varying the byte register,
    // index and scale. Branches point to the encoded return paths.
    let c = &mut bytes[code..];
    c[0] = 0x33;
    c[1] = 0xc0 | register * 9;
    let at = 2;
    c[at] = 0x8a;
    c[at + 1] = 4 | register << 3;
    c[at + 2] = 5 | ((register + 1) % 8) << 3 | register << 6;
    put(c, at + 3, address);
    c[at + 7] = 0x85;
    c[at + 8] = 0xc0 | register * 9;
    for (offset, opcode, displacement) in [(9, 0x74, 13), (14, 0x7e, 5), (19, 0x7e, 3)] {
        c[at + offset] = opcode;
        c[at + offset + 1] = displacement;
    }
    for (offset, operand) in [(11, lower), (16, upper)] {
        c[at + offset] = 0x83;
        c[at + offset + 1] = 0xf8 | register;
        c[at + offset + 2] = operand as u8;
    }
    c[at + 21] = 0x32;
    c[at + 22] = 0xc0 | register * 9;
    c[at + 23] = 0xc3;
    c[at + 24] = 0xb0 | register;
    c[at + 25] = 7;
    c[at + 26] = 0xc3;
    code + at
}

/// Supply six invented scalar values and the individual instruction forms that
/// consume them. Uses the code section created by seed_category_predicate.
pub fn seed_selection_parameters(bytes: &mut [u8], predicate: usize, values: [f32; 6]) {
    let raw = RawPe::parse(bytes).unwrap();
    let section = raw.sections().last().unwrap();
    let code = predicate - 2;
    assert_eq!(section.raw.offset.0, code);
    let base = raw.base().0 + section.rva;
    let c = &mut bytes[code..code + 512];
    for (i, value) in values.into_iter().enumerate() {
        put(c, 448 + i * 4, value.to_bits());
    }
    fn emit(c: &mut [u8], at: usize, bytes: &[u8]) {
        assert!(bytes.len() <= 3);
        c[at..at + bytes.len()].copy_from_slice(bytes);
    }
    fn stack(c: &mut [u8], at: usize, opcode: u8, operation: u8, displacement: u8) {
        emit(c, at, &[opcode, 0x44 | operation << 3, 0x24]);
        c[at + 3] = displacement;
    }
    for (i, at) in [64, 112, 160, 208, 256, 304].into_iter().enumerate() {
        emit(c, at, &[0xd8, [0x1d, 0x15, 0x1d, 0x15, 0x0d, 0x0d][i]]);
        put(c, at + 2, base + 448 + i as u32 * 4);
        if i < 4 {
            emit(c, at + 6, &[0xdf, 0xe0]);
            emit(c, at + 8, &[0xf6, 0xc4, 0x37]);
            emit(c, at + 11, &[if i == 3 { 0x74 } else { 0x75 }, 17]);
        }
        match i {
            0 => {
                stack(c, at + 13, 0xd9, 0, 0x38);
                stack(c, at + 17, 0xd8, 3, 0x3c);
                emit(c, at + 21, &[0xdf, 0xe0]);
                emit(c, at + 23, &[0xf6, 0xc4, 0x37]);
                emit(c, at + 26, &[0x75, 19]);
                stack(c, at + 28, 0xd9, 0, 0x38);
                emit(c, at + 32, &[0x8b, 0x54, 0x24]);
                c[at + 35] = 0x38;
                emit(c, at + 36, &[0xd9, 0x5c, 0x94]);
                c[at + 39] = 0x6c;
            }
            1 => stack(c, at + 13, 0xd8, 2, 0x48),
            2 => {
                emit(c, at + 13, &[0x6a, 0x27]);
                emit(c, at + 15, &[0x52]);
                emit(c, at + 16, &[0xe9]);
                put(c, at + 17, 0x7123);
            }
            3 => {
                emit(c, at + 13, &[0xdd, 0xd8]);
                emit(c, at + 15, &[0xd9, 5]);
                put(c, at + 17, base + 476);
                stack(c, at + 21, 0xd8, 2, 0x28);
            }
            4 => {
                stack(c, at - 4, 0xd9, 0, 0x54);
                emit(c, at + 6, &[0xe8]);
                put(c, at + 7, 0x1729);
                emit(c, at + 11, &[0x89, 0x54, 0x24]);
                c[at + 14] = 0x64;
                stack(c, at + 15, 0xdb, 0, 0x64);
                emit(c, at + 19, &[0xd8, 0x1b]);
                emit(c, at + 21, &[0xdf, 0xe0]);
                emit(c, at + 23, &[0xf6, 0xc4, 0x23]);
            }
            _ => {
                stack(c, at - 4, 0xd9, 0, 0x18);
                stack(c, at + 6, 0xd8, 5, 0x18);
                stack(c, at + 10, 0xd9, 3, 0x18);
            }
        }
    }
}

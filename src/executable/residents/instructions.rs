//! One-instruction masks. Only opcode bits (including a ModRM opcode
//! extension) are fixed. Registers, addressing operands, SIB bytes and complete
//! displacements are wildcards. Decoding addressing forms determines operand
//! positions; it never compares their contents with reference instructions.
pub(super) type Mask = &'static [(u8, u8)];
pub(super) const LEA: Mask = &[(0x8d, 0xff), (0, 0)];
pub(super) const WORD_LOAD: Mask = &[(0x66, 0xff), (0x8b, 0xff), (0, 0)];
pub(super) const FLOAT_STORE: Mask = &[(0xd9, 0xff), (0x18, 0x38)];
pub(super) const FLOAT_LOAD: Mask = &[(0xd9, 0xff), (0, 0x38)];
pub(super) const INTEGER_LOAD: Mask = &[(0xdb, 0xff), (0, 0x38)];
pub(super) const FLOAT_MULTIPLY: Mask = &[(0xd8, 0xff), (0x08, 0x38)];
pub(super) const REGISTER_LOAD: Mask = &[(0x8b, 0xff), (0, 0)];
const ACCUMULATOR_LOAD: Mask = &[(0xa1, 0xff), (0, 0), (0, 0), (0, 0), (0, 0)];
const NEGATE: Mask = &[(0xf7, 0xff), (0xd8, 0xf8)];
const COMPARE_POP: Mask = &[(0xde, 0xff), (0xd9, 0xff)];

pub(super) fn matches(bytes: &[u8], mask: Mask) -> bool {
    bytes.len() >= mask.len()
        && bytes
            .iter()
            .zip(mask)
            .all(|(byte, (value, bits))| byte & bits == *value)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Memory {
    pub address: u32,
    pub len: usize,
    pub register: u8,
}
pub(super) fn memory(bytes: &[u8], mask: Mask) -> Option<Memory> {
    if !matches(bytes, mask) {
        return None;
    }
    let modrm = *bytes.get(mask.len() - 1)?;
    let mode = modrm >> 6;
    if mode == 3 {
        return None;
    }
    let rm = modrm & 7;
    let mut at = mask.len();
    let sib = if rm == 4 {
        let sib = *bytes.get(at)?;
        at += 1;
        Some(sib)
    } else {
        None
    };
    // General x86 encoding rules, independent of register/index/scale values.
    // Only a 32-bit displacement can name an initialized source table.
    if mode != 2 && !(mode == 0 && (rm == 5 || sib.is_some_and(|s| s & 7 == 5))) {
        return None;
    }
    let address = u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
    Some(Memory {
        address,
        len: at + 4,
        register: (modrm >> 3) & 7,
    })
}
pub(super) fn register_load(bytes: &[u8]) -> Option<Memory> {
    if matches(bytes, ACCUMULATOR_LOAD) {
        return Some(Memory {
            address: u32::from_le_bytes(bytes.get(1..5)?.try_into().ok()?),
            len: 5,
            register: 0, // implicit accumulator operand of this opcode
        });
    }
    memory(bytes, REGISTER_LOAD)
}
pub(super) fn negate(bytes: &[u8]) -> Option<u8> {
    matches(bytes, NEGATE).then(|| bytes[1] & 7)
}
pub(super) fn compare_pop(bytes: &[u8]) -> bool {
    matches(bytes, COMPARE_POP)
}

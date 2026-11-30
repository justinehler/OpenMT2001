//! Individual x86 instruction forms. Masked bits describe only the opcode and
//! addressing form; register operands, SIB index/scale, addresses, displacements
//! and immediates are wildcarded. Decoders relate the extracted operands.
const ANY: (u8, u8) = (0, 0);
pub(in crate::executable) struct Shape(&'static [(u8, u8)]);
impl Shape {
    pub(in crate::executable) fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() >= self.0.len()
            && self
                .0
                .iter()
                .zip(bytes)
                .all(|(&(value, mask), &byte)| byte & mask == value)
    }
}
pub(in crate::executable) const X87_ABSOLUTE: Shape =
    Shape(&[(0xd8, 0xfe), (0x05, 0xc7), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const BYTE_INDEXED: Shape =
    Shape(&[(0x8a, 0xff), (0x80, 0xc0), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const BYTE_COMPARE: Shape =
    Shape(&[(0x80, 0xff), (0xb8, 0xf8), ANY, ANY, ANY, ANY, ANY]);
pub(in crate::executable) const DWORD_INDEXED: Shape =
    Shape(&[(0x8b, 0xff), (0x80, 0xc0), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const DWORD_TABLE: Shape =
    Shape(&[(0x8b, 0xff), (0x04, 0xc7), (0x05, 0x07), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const DWORD_ABSOLUTE: Shape =
    Shape(&[(0x8b, 0xff), (0x05, 0xc7), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const ACCUMULATOR_LOAD: Shape =
    Shape(&[(0xa1, 0xff), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const FLOAT_DIVIDE: Shape =
    Shape(&[(0xd8, 0xff), (0x35, 0xff), ANY, ANY, ANY, ANY]);
pub(in crate::executable) const FLOAT_STORE: Shape =
    Shape(&[(0xd9, 0xff), (0x1d, 0xff), ANY, ANY, ANY, ANY]);
pub(in crate::executable) fn register_operation(bytes: &[u8], opcode: u8) -> bool {
    bytes.len() >= 2 && bytes[0] == opcode && bytes[1] & 0xc0 == 0xc0
}

//! Public instruction forms only. Zero mask bits wildcard every encoded
//! operand; neither source operands nor original instruction windows live here.
pub(super) fn matches<const N: usize>(bytes: &[u8], shape: [u8; N], mask: [u8; N]) -> bool {
    bytes.get(..N).is_some_and(|bytes| {
        bytes
            .iter()
            .zip(shape)
            .zip(mask)
            .all(|((&byte, value), mask)| (byte & mask) == (value & mask))
    })
}

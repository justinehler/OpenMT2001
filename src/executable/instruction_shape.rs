//! One-instruction opcode/addressing masks. Unmasked operand bytes are never
//! signatures: immediates, displacements and addresses come from the input.
pub(crate) fn matches(
    code: &[u8],
    at: usize,
    opcode: u8,
    opcode_mask: u8,
    modrm: Option<(u8, u8)>,
    len: usize,
) -> bool {
    let Some(end) = at.checked_add(len) else {
        return false;
    };
    let Some(bytes) = code.get(at..end) else {
        return false;
    };
    bytes
        .first()
        .is_some_and(|byte| byte & opcode_mask == opcode)
        && modrm.is_none_or(|(mask, value)| bytes.get(1).is_some_and(|byte| byte & mask == value))
}

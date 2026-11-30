//! Generic x86 context normalization. A usable digest must retain at least 64
//! non-padding bytes after operands have been masked, regardless of window size.
use super::{RawPe, UserVa};
use sha2::{Digest, Sha256};
pub(super) const CONTEXT_SIZE: usize = 256;
pub(super) const PREFIX: usize = CONTEXT_SIZE / 2;
pub(super) const MIN_SIGNIFICANT: u16 = 64;

fn modrm_length(bytes: &[u8]) -> Option<usize> {
    let modrm = *bytes.first()?;
    let mode = modrm >> 6;
    let base = modrm & 7;
    let mut len = 1;
    if mode != 3 && base == 4 {
        let sib = *bytes.get(len)?;
        len += 1;
        if mode == 0 && sib & 7 == 5 {
            len += 4;
        }
    } else if mode == 0 && base == 5 {
        len += 4;
    }
    len += match mode {
        1 => 1,
        2 => 4,
        _ => 0,
    };
    (len <= bytes.len()).then_some(len)
}
fn padding(bytes: &[u8]) -> Vec<bool> {
    // Conservatively exclude individual fill/prefix bytes even when they occur
    // in a real instruction. This can only reduce the significant-byte count.
    let mut padding: Vec<_> = bytes
        .iter()
        .map(|b| matches!(b, 0 | 0x90 | 0xcc | 0xff | 0x66 | 0xf4))
        .collect();
    for at in 0..bytes.len() {
        let tail = &bytes[at..];
        let length = if tail.len() >= 2
            && matches!(tail[0], 0x8b | 0x89 | 0x87)
            && tail[1] >> 6 == 3
            && (tail[1] >> 3) & 7 == tail[1] & 7
        {
            Some(2) // MOV/XCHG register with itself.
        } else if tail.starts_with(&[0x0f, 0x1f]) && tail.get(2).is_some_and(|m| (m >> 3) & 7 == 0)
        {
            modrm_length(&tail[2..]).map(|len| len + 2)
        } else if tail.len() >= 2 && tail[0] == 0x8d {
            let mode = tail[1] >> 6;
            let base = tail[1] & 7;
            let same = (tail[1] >> 3) & 7 == base;
            let sib = usize::from(base == 4);
            let displacement = 2 + sib;
            let width = match mode {
                0 if base != 5 => 0,
                1 => 1,
                2 => 4,
                _ => usize::MAX,
            };
            if same
                && width <= 4
                && (base != 4 || tail.get(2) == Some(&0x24))
                && tail
                    .get(displacement..displacement + width)
                    .is_some_and(|d| d.iter().all(|&b| b == 0))
            {
                Some(displacement + width) // LEA register,[same register+0].
            } else {
                None
            }
        } else if tail.len() >= 2 && matches!(tail[0], 0xeb | 0x70..=0x7f) && tail[1] == 0 {
            Some(2) // Branch to the following instruction.
        } else if tail.starts_with(&[0xe9, 0, 0, 0, 0]) {
            Some(5)
        } else if tail.len() >= 6
            && tail[0] == 0x0f
            && matches!(tail[1], 0x80..=0x8f)
            && tail[2..6] == [0; 4]
        {
            Some(6)
        } else {
            None
        };
        if let Some(len) = length {
            padding[at..at + len].fill(true);
        }
    }
    padding
}
pub(super) fn normalized(raw: &RawPe<'_>, bytes: &[u8], address: u32) -> Option<([u8; 32], u16)> {
    if bytes.len() != CONTEXT_SIZE {
        return None;
    }
    let mut masked = bytes.to_vec();
    let mut operand = vec![false; bytes.len()];
    let mut at = 0;
    while at + 4 <= bytes.len() {
        let value = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        if raw.contains_virtual(UserVa(value), 1) {
            masked[at..at + 4].fill(0);
            operand[at..at + 4].fill(true);
            at += 4;
        } else if at + 5 <= bytes.len() && matches!(bytes[at], 0xe8 | 0xe9) {
            let relative =
                u32::from_le_bytes([bytes[at + 1], bytes[at + 2], bytes[at + 3], bytes[at + 4]]);
            let target = address.wrapping_add(at as u32 + 5).wrapping_add(relative);
            let executable = raw.sections().iter().any(|s| {
                s.characteristics & 0x2000_0000 != 0
                    && u64::from(target) >= u64::from(raw.base().0) + u64::from(s.rva)
                    && u64::from(target)
                        < u64::from(raw.base().0) + u64::from(s.rva) + s.mapped_len()
            });
            if executable {
                masked[at + 1..at + 5].fill(0);
                operand[at + 1..at + 5].fill(true);
                at += 5;
            } else {
                at += 1;
            }
        } else {
            at += 1;
        }
    }
    let padding = padding(bytes);
    let significant = operand
        .iter()
        .zip(padding)
        .filter(|(masked, padding)| !**masked && !padding)
        .count() as u16;
    (significant >= MIN_SIGNIFICANT).then(|| (Sha256::digest(masked).into(), significant))
}

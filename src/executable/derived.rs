//! Typed conversions of operands read from the player's executable. No input
//! payload or result digest is part of a decoder's validation contract.

use super::{
    raw_pe::RawPe,
    resolver::{Binding, BindingSource, ResolveError},
    schema::*,
};

/// Decode a signed nonnegative EAX cap: CMP EAX,imm32; JLE past MOV;
/// MOV EAX,imm32. The two instruction operands must independently agree.
/// This grammar describes instructions, never a copied instruction window.
pub fn integer_cap_f32(raw: &RawPe<'_>, address: UserVa) -> Result<Binding, ResolveError> {
    let malformed = |reason: &str| ResolveError::Malformed(format!("integer cap: {reason}"));
    let code = raw.at(address, 12).map_err(ResolveError::Malformed)?;
    let executable = raw.sections().iter().any(|section| {
        let start = u64::from(raw.base().0) + u64::from(section.rva);
        let end = start + section.raw.len as u64;
        start <= u64::from(address.0)
            && u64::from(address.0) + code.len() as u64 <= end
            && section.characteristics & 0x2000_0000 != 0
            && section.characteristics & 0x8000_0000 == 0
    });
    if !executable {
        return Err(malformed("operands are outside read-only executable code"));
    }
    // Generic x86 opcodes and branch displacement, with no value signature.
    if code[0] != 0x3d || code[5] != 0x7e || code[6] != 5 || code[7] != 0xb8 {
        return Err(malformed(
            "expected compare, conditional skip and assignment",
        ));
    }
    let source = SourceSpan {
        offset: raw
            .file_offset(address, code.len())
            .map_err(ResolveError::Malformed)?,
        len: code.len(),
    };
    if raw.relocations().iter().any(|relocation| {
        let start = u64::from(relocation.address.0);
        start < u64::from(address.0) + code.len() as u64 && u64::from(address.0) < start + 4
    }) {
        return Err(malformed("instruction sequence overlaps a relocation"));
    }
    let compare = u32::from_le_bytes([code[1], code[2], code[3], code[4]]);
    let assignment = u32::from_le_bytes([code[8], code[9], code[10], code[11]]);
    if compare != assignment {
        return Err(malformed("compare and assignment disagree"));
    }
    let value = compare as f32;
    if compare > i32::MAX as u32 || f64::from(value) != f64::from(compare) {
        return Err(malformed(
            "operand overflows signed cap or loses f32 precision",
        ));
    }
    Ok(Binding {
        schema: AUCTION_RETRY_CUTOFF,
        source: BindingSource::Derived {
            bytes: value.to_le_bytes().to_vec(),
            method: Derivation::UnsignedToF32,
            inputs: vec![source],
        },
    })
}

/// Disc 1.0 cap at 478aae; operands at 478aaf and 478ab6. This provides
/// only the parameter; the retry consumer always applies the 1.4 rules.
pub(crate) fn disc_auction_retry(raw: &RawPe<'_>) -> Result<Binding, ResolveError> {
    integer_cap_f32(raw, UserVa(0x478aae))
}

#[cfg(test)]
mod tests;

mod disc;
pub(crate) use disc::locate_disc_auction_retry;
mod retry;
pub(crate) use retry::float_auction_retry;

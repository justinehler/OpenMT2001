//! Typed conversions of operands read from the player's executable. No input
//! payload or result digest is part of a decoder's validation contract.

use super::{
    raw_pe::RawPe,
    resolver::{Binding, BindingSource, ResolveError},
    schema::*,
};

/// Decode a signed nonnegative cap from compare/branch/assignment forms.
/// The two immediate operands must independently agree; the branch displacement
/// and assignment register are wildcarded, never public locator material.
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
    use super::instruction_shape::matches;
    if !matches(&code[..5], [0x3d, 0, 0, 0, 0], [0xff, 0, 0, 0, 0])
        || !matches(&code[5..7], [0x7e, 0], [0xff, 0])
        || !matches(&code[7..12], [0xb8, 0, 0, 0, 0], [0xf8, 0, 0, 0, 0])
    {
        return Err(malformed(
            "expected compare, conditional branch and assignment",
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

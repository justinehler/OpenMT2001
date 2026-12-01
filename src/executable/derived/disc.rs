//! Find the disc build's retry operand in a file that is not the reviewed copy.
//! That build has no loan cash comparison; the parameter comes from a later
//! valuation cap, which is identified by the instructions around it. Every
//! operand, register choice and constant is left unmatched except the cap's own
//! two operands agreeing and its skip over the assignment.
use super::*;
use crate::executable::instruction_shape::matches;

/// SUB, the twelve cap bytes, two scaled-index LEAs and a constant load.
const CONTEXT: usize = 25;
const CAP_AT: usize = 2;

pub(crate) fn locate_disc_auction_retry(raw: &RawPe<'_>) -> Result<Binding, ResolveError> {
    let malformed = |reason: &str| ResolveError::Malformed(format!("disc auction retry: {reason}"));
    let mut found = None;
    let mut total = 0usize;
    for section in raw.sections() {
        if section.characteristics & 0x2000_0000 == 0 || section.characteristics & 0x8000_0000 != 0
        {
            continue;
        }
        total = total
            .checked_add(section.raw.len)
            .ok_or_else(|| malformed("code size overflow"))?;
        if total > 32 * 1024 * 1024 {
            return Err(malformed("code size bound exceeded"));
        }
        let bytes = raw.file_at(section.raw).map_err(ResolveError::Malformed)?;
        for (offset, code) in bytes.windows(CONTEXT).enumerate() {
            if !matches(code, 0, 0x2b, 0xff, Some((0xf8, 0xc0)), 2) // SUB EAX, register
                || !matches(code, 2, 0x3d, 0xff, None, 5) // CMP EAX, imm32
                || !matches(code, 7, 0x7e, 0xff, Some((0xff, 5)), 2) // JLE past the MOV
                || !matches(code, 9, 0xb8, 0xff, None, 5) // MOV EAX, imm32
                || code[3..7] != code[10..14]
                || !matches(code, 14, 0x8d, 0xff, Some((0xc7, 0x04)), 3) // LEA, indexed
                || !matches(code, 17, 0x8d, 0xff, Some((0xc7, 0x04)), 3)
                || !matches(code, 20, 0xb8, 0xff, None, 5)
            {
                continue;
            }
            let address = u32::try_from(offset + CAP_AT)
                .ok()
                .and_then(|offset| offset.checked_add(section.rva))
                .and_then(|rva| rva.checked_add(raw.base().0))
                .ok_or_else(|| malformed("address overflow"))?;
            // Two source sites are ambiguous even when their values agree.
            if found.replace(UserVa(address)).is_some() {
                return Err(ResolveError::Ambiguous(AUCTION_RETRY_CUTOFF.span));
            }
        }
    }
    integer_cap_f32(
        raw,
        found.ok_or(ResolveError::Unresolved(AUCTION_RETRY_CUTOFF.span))?,
    )
}

#[cfg(test)]
mod tests {
    use crate::{
        game_data::{Absence, Availability, OFFER_RETRY},
        pe::PeImage,
    };

    fn put(b: &mut [u8], a: usize, v: u32) {
        b[a..a + 4].copy_from_slice(&v.to_le_bytes());
    }
    /// An authored one-section image; never executed.
    fn image(base: u32) -> Vec<u8> {
        let mut b = vec![0; 0x600];
        b[..2].copy_from_slice(b"MZ");
        put(&mut b, 60, 0x80);
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        b[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        b[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
        b[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        for (at, word) in [
            (0xb4, base),
            (0x180, 0x400),
            (0x184, 0x3000),
            (0x188, 0x400),
            (0x18c, 0x200),
            (0x19c, 0x6000_0020),
        ] {
            put(&mut b, at, word);
        }
        b
    }
    /// The matched instruction kinds with invented registers and operands.
    fn site(b: &mut [u8], at: usize, register: u8, cap: u32) {
        b[at..at + 2].copy_from_slice(&[0x2b, 0xc0 | register]);
        b[at + 2] = 0x3d;
        put(b, at + 3, cap);
        b[at + 7..at + 10].copy_from_slice(&[0x7e, 5, 0xb8]);
        put(b, at + 10, cap);
        for (lea, sib) in [(14, 0x4b), (17, 0x13)] {
            b[at + lea..at + lea + 3].copy_from_slice(&[0x8d, 0x04 | register << 3, sib]);
        }
        b[at + 20] = 0xb8;
        put(b, at + 21, 71);
    }

    #[test]
    fn a_moved_unreviewed_cap_supplies_the_retry_parameter_as_derived() {
        for (base, at, register, cap) in [(0x51ccc0, 0x233, 1, 713), (0x920000, 0x455, 6, 1344)] {
            let mut b = image(base);
            site(&mut b, at, register, cap);
            let image = PeImage::parse(&b).unwrap();
            let store = image.game_data().unwrap();
            let retry = store.get(OFFER_RETRY).unwrap();
            assert_eq!(retry.loan_cash_cutoff, cap as f32);
            assert_eq!(
                store.info(&OFFER_RETRY.id()).unwrap().availability,
                Availability::Derived
            );
        }
    }

    #[test]
    fn repeated_and_altered_caps_degrade_explicitly() {
        let reason = |b: &[u8]| {
            let image = PeImage::parse(b).unwrap();
            let store = image.game_data().unwrap();
            store.get(OFFER_RETRY).unwrap_err().reason
        };
        let mut twice = image(0x51ccc0);
        site(&mut twice, 0x233, 1, 713);
        site(&mut twice, 0x2a0, 2, 713);
        assert_eq!(reason(&twice), Absence::Ambiguous);
        // Changed instruction kind, skip distance, or disagreeing operands.
        for (at, replacement) in [(0, 0x03), (8, 6), (10, 0x11), (15, 0x44), (20, 0x68)] {
            let mut b = image(0x51ccc0);
            site(&mut b, 0x233, 1, 713);
            b[0x233 + at] = replacement;
            assert_eq!(reason(&b), Absence::Missing, "offset {at}");
        }
    }
}

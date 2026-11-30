//! Locate the loan cash comparison through its instruction roles. Operands
//! provide source locations; no parameter value identifies the sequence.
use super::*;
use crate::executable::instruction_shape::matches;

pub(crate) fn float_auction_retry(raw: &RawPe<'_>) -> Result<f32, ResolveError> {
    let malformed = |reason: &str| ResolveError::Malformed(format!("auction retry: {reason}"));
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
        for body in bytes.windows(44) {
            // 477dc0 (1.4): loan query, stack cleanup, AL test and skip;
            // load cash, compare the source cutoff, inspect the x87 status,
            // then load the character reference and call its reserve query.
            if !matches(body, 0, 0xe8, 0xff, None, 5)
                || !matches(body, 5, 0x83, 0xff, Some((0xff, 0xc4)), 3)
                || !matches(body, 8, 0x84, 0xff, Some((0xff, 0xc0)), 2)
                || !matches(body, 10, 0x74, 0xff, None, 2)
                || !matches(body, 12, 0xd9, 0xff, Some((0xf8, 0x40)), 3)
                || body[13] & 7 == 4 // SIB needs a different instruction length.
                || !matches(body, 15, 0xd8, 0xff, Some((0xff, 0x1d)), 6)
                || !matches(body, 21, 0xdf, 0xff, Some((0xff, 0xe0)), 2)
                || !matches(body, 23, 0xf6, 0xff, Some((0xff, 0xc4)), 3)
                || !matches(body, 26, 0x0f, 0xff, Some((0xff, 0x85)), 6)
                || !matches(body, 32, 0x8b, 0xff, Some((0xc0, 0x80)), 6)
                || !matches(body, 38, 0x50, 0xf8, None, 1)
                || !matches(body, 39, 0xe8, 0xff, None, 5)
            {
                continue;
            }
            // Layout relationships, not game parameters: both fields belong
            // to the same player, and the loan-false skip reaches its character.
            if body[14] != 4
                || u32::from_le_bytes(body[34..38].try_into().map_err(|_| malformed("field"))?)
                    != 0x150
                || body[13] & 7 != body[33] & 7
                || (body[33] >> 3) & 7 != body[38] & 7
                || 12 + i32::from(body[11] as i8) != 32
            {
                continue;
            }
            let address =
                u32::from_le_bytes(body[17..21].try_into().map_err(|_| malformed("operand"))?);
            let valid = raw.sections().iter().any(|s| {
                let start = u64::from(raw.base().0) + u64::from(s.rva);
                s.characteristics & (0x2000_0000 | 0x8000_0000) == 0
                    && start <= u64::from(address)
                    && u64::from(address) + 4 <= start + s.raw.len as u64
            });
            if !valid {
                return Err(malformed("cutoff outside initialized read-only data"));
            }
            let input = raw
                .at(UserVa(address), 4)
                .map_err(ResolveError::Malformed)?;
            let value = f32::from_le_bytes(input.try_into().map_err(|_| malformed("cutoff"))?);
            if !value.is_finite() {
                return Err(malformed("nonfinite cutoff"));
            }
            // Two source sites are ambiguous even when their values agree.
            if found.replace(value).is_some() {
                return Err(ResolveError::Ambiguous(AUCTION_RETRY_CUTOFF.span));
            }
        }
    }
    found.ok_or(ResolveError::Unresolved(AUCTION_RETRY_CUTOFF.span))
}

#[cfg(test)]
mod tests {
    use crate::{
        game_data::{Absence, OFFER_RETRY},
        pe::PeImage,
    };
    fn put(b: &mut [u8], a: usize, v: u32) {
        b[a..a + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn fixture(
        base: u32,
        code: usize,
        data: usize,
        player: u8,
        result: u8,
        cutoff: f32,
    ) -> Vec<u8> {
        let mut b = vec![0; 0x1000];
        b[..2].copy_from_slice(b"MZ");
        put(&mut b, 60, 0x80);
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        b[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        b[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
        b[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut b, 0xb4, base);
        for (i, (rva, offset, flags)) in
            [(0x3000, 0x200, 0x6000_0020), (0x9000, 0xa00, 0x4000_0040)]
                .into_iter()
                .enumerate()
        {
            let at = 0x178 + i * 40;
            put(&mut b, at + 8, 0x600);
            put(&mut b, at + 12, rva);
            put(&mut b, at + 16, 0x600);
            put(&mut b, at + 20, offset);
            put(&mut b, at + 36, flags);
        }
        let at = 0x200 + code;
        b[at] = 0xe8;
        put(&mut b, at + 1, 71);
        b[at + 5..at + 7].copy_from_slice(&[0x83, 0xc4]);
        b[at + 7] = 12;
        b[at + 8..at + 11].copy_from_slice(&[0x84, 0xc0, 0x74]);
        b[at + 11] = 20;
        b[at + 12] = 0xd9;
        b[at + 13] = 0x40 | player;
        b[at + 14] = 4;
        b[at + 15..at + 17].copy_from_slice(&[0xd8, 0x1d]);
        put(&mut b, at + 17, base + 0x9000 + data as u32);
        b[at + 21..at + 25].copy_from_slice(&[0xdf, 0xe0, 0xf6, 0xc4]);
        b[at + 25] = 7;
        b[at + 26..at + 28].copy_from_slice(&[0x0f, 0x85]);
        put(&mut b, at + 28, 91);
        b[at + 32] = 0x8b;
        b[at + 33] = 0x80 | result << 3 | player;
        put(&mut b, at + 34, 0x150);
        b[at + 38] = 0x50 | result;
        b[at + 39] = 0xe8;
        put(&mut b, at + 40, 83);
        put(&mut b, 0xa00 + data, cutoff.to_bits());
        b
    }
    #[test]
    fn moved_loan_comparison_supplies_named_retry_with_authored_operands() {
        // The first layout leaves the old fixed address readable with unrelated bytes.
        for (base, code, data, player, result, value) in [
            (0x51ccc0, 23, 44, 6, 0, 713.25),
            (0x920000, 211, 180, 3, 7, -0.0),
        ] {
            let b = fixture(base, code, data, player, result, value);
            let image = PeImage::parse(&b).unwrap();
            assert_eq!(
                image
                    .game_data()
                    .unwrap()
                    .get(OFFER_RETRY)
                    .unwrap()
                    .loan_cash_cutoff
                    .to_bits(),
                value.to_bits()
            );
        }
    }
    #[test]
    fn duplicate_missing_malformed_and_nonfinite_cutoffs_degrade_explicitly() {
        let mut b = fixture(0x51ccc0, 23, 44, 6, 0, 713.25);
        let other = b[0x217..0x243].to_vec();
        b[0x300..0x32c].copy_from_slice(&other);
        let image = PeImage::parse(&b).unwrap();
        assert_eq!(
            image
                .game_data()
                .unwrap()
                .get(OFFER_RETRY)
                .unwrap_err()
                .reason,
            Absence::Ambiguous
        );
        for (at, replacement) in [(0x217, 0x90), (0x217 + 33, 0x83)] {
            let mut b = fixture(0x51ccc0, 23, 44, 6, 0, 713.25);
            b[at] = replacement;
            let image = PeImage::parse(&b).unwrap();
            assert!(image.game_data().unwrap().get(OFFER_RETRY).is_err());
        }
        let b = fixture(0x710000, 23, 44, 6, 0, f32::NAN);
        let image = PeImage::parse(&b).unwrap();
        assert_eq!(
            image
                .game_data()
                .unwrap()
                .get(OFFER_RETRY)
                .unwrap_err()
                .reason,
            Absence::Malformed
        );
    }
}

//! Binary64 fallback arithmetic with x87 masked-invalid NaN behaviour.
//! Finite results retain host binary64 precision; use `Sum`/`Precision` for
//! retained extended precision. No host's NaN sign or payload is relied on.

const SIGN: u64 = 1 << 63;
const QUIET: u64 = 1 << 51;
const INDEFINITE: f64 = f64::from_bits(0xfff8_0000_0000_0000);

fn binary(left: f64, right: f64, result: f64) -> f64 {
    let bits = match (left.is_nan(), right.is_nan()) {
        (false, false) => return if result.is_nan() { INDEFINITE } else { result },
        (true, false) => left.to_bits(),
        (false, true) => right.to_bits(),
        (true, true) => {
            let left = left.to_bits();
            let right = right.to_bits();
            // Intel SDM vol. 1, 4.8.3.5: prefer a quiet NaN over a signalling
            // NaN, otherwise the larger significand. Equal magnitudes prefer
            // the positive NaN. Compare before quieting either operand.
            match (left & !SIGN).cmp(&(right & !SIGN)) {
                std::cmp::Ordering::Greater => left,
                std::cmp::Ordering::Less => right,
                std::cmp::Ordering::Equal => left.min(right),
            }
        }
    };
    f64::from_bits(bits | QUIET)
}

pub fn add(left: f64, right: f64) -> f64 {
    binary(left, right, left + right)
}

pub fn sub(left: f64, right: f64) -> f64 {
    binary(left, right, left - right)
}

pub fn mul(left: f64, right: f64) -> f64 {
    binary(left, right, left * right)
}

pub fn div(left: f64, right: f64) -> f64 {
    binary(left, right, left / right)
}

pub fn sqrt(value: f64) -> f64 {
    binary(value, value, value.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPERATIONS: [fn(f64, f64) -> f64; 4] = [add, sub, mul, div];

    #[test]
    fn invalid_operations_store_real_indefinite() {
        for result in [
            div(0., 0.),
            sub(f64::INFINITY, f64::INFINITY),
            add(f64::INFINITY, f64::NEG_INFINITY),
            mul(0., f64::INFINITY),
            mul(f64::INFINITY, -0.),
            div(f64::INFINITY, f64::INFINITY),
            sqrt(-1.),
        ] {
            assert_eq!(result.to_bits(), 0xfff8_0000_0000_0000);
            assert_eq!((result as f32).to_bits(), 0xffc0_0000);
        }
    }

    #[test]
    fn operand_nans_keep_sign_and_payload_and_are_quieted() {
        for bits in [
            0x7ff8_1234_5678_9abc,
            0xfff8_1234_5678_9abc,
            0x7ff0_1234_5678_9abc,
            0xfff0_1234_5678_9abc,
        ] {
            let nan = f64::from_bits(bits);
            for operation in OPERATIONS {
                assert_eq!(operation(nan, 1.).to_bits(), bits | QUIET);
                assert_eq!(operation(1., nan).to_bits(), bits | QUIET);
            }
            assert_eq!(sqrt(nan).to_bits(), bits | QUIET);
        }
        // The simulation loads binary32 operands before storing binary32.
        for bits in [0x7fc1_2345, 0xffc1_2345, 0x7f81_2345, 0xff81_2345] {
            let nan = f64::from(f32::from_bits(bits));
            for operation in OPERATIONS {
                assert_eq!((operation(nan, 1.) as f32).to_bits(), bits | 0x0040_0000);
                assert_eq!((operation(1., nan) as f32).to_bits(), bits | 0x0040_0000);
            }
        }
    }

    #[test]
    fn two_nans_use_x87_significand_order_in_both_operand_orders() {
        for (left, right, expected) in [
            (
                0x7ff8_0000_0000_0001,
                0xfff8_0000_0000_0002,
                0xfff8_0000_0000_0002,
            ),
            (
                0x7ff0_0000_0000_0001,
                0xfff0_0000_0000_0002,
                0xfff8_0000_0000_0002,
            ),
            (
                0x7ff8_0000_0000_0001,
                0xfff7_ffff_ffff_ffff,
                0x7ff8_0000_0000_0001,
            ),
            (
                0x7ff8_0000_0000_0001,
                0xfff8_0000_0000_0001,
                0x7ff8_0000_0000_0001,
            ),
        ] {
            let (left, right) = (f64::from_bits(left), f64::from_bits(right));
            for operation in OPERATIONS {
                assert_eq!(operation(left, right).to_bits(), expected);
                assert_eq!(operation(right, left).to_bits(), expected);
            }
        }
    }

    #[test]
    fn ordinary_results_and_signed_zero_are_unchanged() {
        for left in [0., -0., 1., -2., f64::MAX, f64::MIN_POSITIVE, f64::INFINITY] {
            for right in [0., -0., 1., -2., f64::MAX, f64::MIN_POSITIVE, f64::INFINITY] {
                for (operation, expected) in OPERATIONS.into_iter().zip([
                    left + right,
                    left - right,
                    left * right,
                    left / right,
                ]) {
                    if !expected.is_nan() {
                        assert_eq!(operation(left, right).to_bits(), expected.to_bits());
                    }
                }
            }
        }
        assert_eq!(sqrt(-0.).to_bits(), (-0f64).to_bits());
    }
}

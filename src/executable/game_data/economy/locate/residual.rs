//! Per-instruction shapes with authored operands supplied by test encoders.
use super::*;
fn shape(bytes: &[u8], at: usize, instruction: &[(u8, u8)]) -> bool {
    bytes
        .get(at..at + instruction.len())
        .is_some_and(|input| input.iter().zip(instruction).all(|(b, (v, m))| b & m == *v))
}
const ANY: (u8, u8) = (0, 0);
fn stack_float(bytes: &[u8], at: usize, operation: u8) -> bool {
    shape(
        bytes,
        at,
        &[(0xd9, 255), (0x44 | operation << 3, 255), (0x24, 255), ANY],
    )
}
fn field_float(bytes: &[u8], at: usize, field: u8) -> bool {
    shape(bytes, at, &[(0xd9, 255), (0x40, 0xf8), (field, 255)])
}
pub(super) fn discover(
    raw: &RawPe<'_>,
    bytes: &[u8],
    ops: &[Operand],
    map: &mut BTreeMap<u32, Result<u32, Absence>>,
) {
    // 463160/4643e0: business profit field, double product, add to capital;
    // the sale variant then scales the result before returning.
    for op in ops {
        if op.is(0xdc, 1)
            && op.at >= 3
            && field_float(bytes, op.at - 3, 0x20)
            && shape(bytes, op.at + 6, &[(0xde, 255), (0xc1, 255)])
        {
            let tail = op.at + 8;
            if bytes.get(tail) == Some(&0xc3) {
                put(map, 0x5250e8, op.address);
            } else if let Some(sale) = ops.iter().find(|o| o.at == tail && o.is(0xd8, 1))
                && bytes.get(tail + 6) == Some(&0xc3)
            {
                put(map, 0x5250e8, op.address);
                put(map, 0x525c50, sale.address);
            }
        }
        // 4750b0: cash field is subtracted from a source cell, then three
        // stack accumulators are initialized before integer conversion.
        if op.is(0xd8, 5) && op.at >= 3 && field_float(bytes, op.at - 3, 4) {
            let tail = op.at + 6;
            if shape(bytes, tail, &[(0x50, 0xf8)])
                && shape(bytes, tail + 1, &[(0x50, 0xf8)])
                && [2, 6, 10].iter().all(|n| {
                    shape(
                        bytes,
                        tail + n,
                        &[(0x89, 255), (0x44, 0xc7), (0x24, 255), ANY],
                    )
                })
                && bytes.get(tail + 14) == Some(&0xe8)
            {
                put(map, 0x525058, op.address);
            }
        }
    }
    // 445180: empty return, category affine scale, age conversion, monopoly
    // multiplier. Only instruction kinds and bounded distances identify it.
    for row in ops.windows(5) {
        let [empty, scale, bias, age, monopoly] = row else {
            continue;
        };
        if empty.is(0xd9, 0)
            && scale.is(0xd8, 1)
            && bias.is(0xd8, 0)
            && age.is(0xd8, 1)
            && monopoly.is(0xd8, 1)
            && scale.at - empty.at < 64
            && bias.at - scale.at < 16
            && age.at - bias.at < 256
            && monopoly.at - age.at < 128
            && stack_float(bytes, bias.at + 6, 3)
            && bytes.get(bias.at + 10) == Some(&0xe8)
            && stack_float(bytes, age.at + 6, 3)
            && bytes.get(age.at + 10) == Some(&0xe8)
            && monopoly.at >= 4
            && stack_float(bytes, monopoly.at - 4, 0)
        {
            for (key, op) in [
                (0x525040, empty),
                (0x52502c, scale),
                (0x525034, bias),
                (0x5250e0, age),
                (0x525af4, monopoly),
            ] {
                put(map, key, op.address);
            }
        }
    }
    // 4066e0: report bounds are converted to integers before plot insets.
    for row in ops.windows(5) {
        let [left, top, width, plot, inset] = row else {
            continue;
        };
        if left.is(0xd8, 0)
            && top.is(0xd8, 0)
            && width.is(0xd8, 4)
            && plot.is(0xd8, 0)
            && inset.is(0xd8, 4)
            && top.at - left.at < 48
            && width.at - top.at < 64
            && plot.at - width.at < 256
            && inset.at - plot.at < 64
            && [left, width]
                .iter()
                .all(|op| bytes.get(op.at + 6) == Some(&0xe8))
            && (bytes.get(top.at + 6) == Some(&0xe8)
                || (shape(
                    bytes,
                    top.at + 6,
                    &[(0x89, 255), (0x44, 0xc7), (0x24, 255), ANY],
                ) && bytes.get(top.at + 10) == Some(&0xe8)))
            && plot.at >= 4
            && stack_float(bytes, plot.at - 4, 0)
            && inset.at >= 4
            && stack_float(bytes, inset.at - 4, 0)
        {
            for (key, op) in [
                (0x525020, left),
                (0x525088, top),
                (0x525084, width),
                (0x525080, plot),
                (0x52507c, inset),
            ] {
                put(map, key, op.address);
            }
        }
    }
    // 42ccc0: domain span spilled to the stack, scaled, then stored to the
    // companion padding slot before reading the adjacent X-domain field.
    for op in ops {
        if op.is(0xd8, 1)
            && op.at >= 4
            && stack_float(bytes, op.at - 4, 0)
            && stack_float(bytes, op.at + 6, 2)
            && field_float(bytes, op.at + 10, 0x60)
            && shape(bytes, op.at + 13, &[(0xd8, 255), (0x58, 0xf8), (0x58, 255)])
        {
            put(map, 0x525048, op.address);
        }
    }
    // 47a540: terminated string scan followed by two fixed-width copies to
    // adjacent fields. Immediates are locations/counts, never game values.
    for at in 0..bytes.len().saturating_sub(73) {
        if bytes[at] != 0xbf {
            continue;
        }
        if !shape(bytes, at + 5, &[(0x83, 255), (0xc8, 0xf8), ANY])
            || !shape(bytes, at + 8, &[(0x33, 255), (0xc0, 0xc0)])
            || !shape(bytes, at + 10, &[(0xf2, 255), (0xae, 255)])
        {
            continue;
        }
        let first = at + 34;
        let second = at + 52;
        let copy = |start| {
            shape(
                bytes,
                start,
                &[(0x8d, 255), (0xb8, 0xf8), ANY, ANY, ANY, ANY],
            ) && bytes.get(start + 6) == Some(&0xb9)
                && word(bytes, start + 7) == Some(66)
                && bytes.get(start + 11) == Some(&0xbe)
                && shape(bytes, start + 16, &[(0xf3, 255), (0xa5, 255)])
        };
        if !copy(first)
            || !copy(second)
            || word(bytes, first + 2) != Some(0x104)
            || word(bytes, second + 2) != Some(0x20c)
        {
            continue;
        }
        let (Some(name), Some(strategy), Some(finance)) = (
            word(bytes, at + 1),
            word(bytes, first + 12),
            word(bytes, second + 12),
        ) else {
            continue;
        };
        if readable(raw, name, 260) && readable(raw, strategy, 264) && readable(raw, finance, 264) {
            for (key, value) in [(0x53edb8, name), (0x53fa18, strategy), (0x540570, finance)] {
                put(map, key, value);
            }
        }
    }
}

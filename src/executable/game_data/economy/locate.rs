//! Bounded instruction/data grammars, not copied instruction windows or value
//! signatures. Operands supply data locations; their values never select a build.
use super::*;
mod residual;

#[derive(Clone, Copy, Debug)]
struct Operand {
    at: usize,
    opcode: u8,
    operation: u8,
    address: u32,
}
impl Operand {
    fn is(self, opcode: u8, operation: u8) -> bool {
        self.opcode == opcode && self.operation == operation
    }
}
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
fn put(map: &mut BTreeMap<u32, Result<u32, Absence>>, key: u32, value: u32) {
    match map.get(&key) {
        None => {
            map.insert(key, Ok(value));
        }
        Some(Ok(previous)) if *previous == value => {}
        _ => {
            map.insert(key, Err(Absence::Ambiguous));
        }
    }
}
fn readable(raw: &RawPe<'_>, at: u32, len: usize) -> bool {
    raw.at(UserVa(at), len).is_ok()
        && raw.sections().iter().any(|section| {
            let begin = u64::from(raw.base().0) + u64::from(section.rva);
            section.characteristics & 0x2000_0000 == 0
                && u64::from(at) >= begin
                && u64::from(at) + len as u64 <= begin + section.raw.len as u64
        })
        && !raw.relocations().iter().any(|r| {
            u64::from(r.address.0) < u64::from(at) + len as u64
                && u64::from(at) < u64::from(r.address.0) + 4
        })
}
fn operands(bytes: &[u8], raw: &RawPe<'_>) -> Vec<Operand> {
    let mut out = Vec::new();
    for at in 0..bytes.len().saturating_sub(5) {
        let opcode = bytes[at];
        if !matches!(opcode, 0xd8 | 0xd9 | 0xdc | 0xdd | 0xdb) {
            continue;
        }
        let modrm = bytes[at + 1];
        if modrm & 0xc7 != 5 {
            continue;
        } // absolute disp32, no register base
        let Some(address) = word(bytes, at + 2) else {
            continue;
        };
        let operation = (modrm >> 3) & 7;
        if matches!(opcode, 0xd9 | 0xdd) && operation != 0 {
            continue;
        } // loads only
        if opcode == 0xdb && operation != 0 {
            continue;
        } // signed integer load
        if readable(
            raw,
            address,
            if matches!(opcode, 0xdc | 0xdd) { 8 } else { 4 },
        ) {
            out.push(Operand {
                at,
                opcode,
                operation,
                address,
            });
        }
    }
    out
}

pub(super) fn discover(raw: &RawPe<'_>) -> BTreeMap<u32, Result<u32, Absence>> {
    let mut map = BTreeMap::new();
    // Bound both scan cost and candidate storage for malformed input.
    let total = raw
        .sections()
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len));
    if total.is_none_or(|n| n > 64 * 1024 * 1024) {
        return map;
    }
    for section in raw.sections() {
        let Ok(bytes) = raw.file_at(section.raw) else {
            continue;
        };
        let Some(start) = raw.base().0.checked_add(section.rva) else {
            continue;
        };
        if section.characteristics & 0x2000_0000 == 0 {
            building_defaults(raw, bytes, start, &mut map);
            // A complete row-ordinal catalogue also supports data-only copies.
            for at in (0..bytes.len().saturating_sub(45 * 116 - 1)).step_by(4) {
                let table = &bytes[at..at + 45 * 116];
                if word(table, 0) == Some(0)
                    && word(table, 116) == Some(1)
                    && table
                        .as_chunks::<116>()
                        .0
                        .iter()
                        .enumerate()
                        .all(|(i, row)| word(row, 0) == Some(i as u32))
                {
                    put(&mut map, 0x53a960, start + at as u32);
                }
            }
            continue;
        }
        if section.characteristics & 0x8000_0000 != 0 {
            continue;
        }
        let ops = operands(bytes, raw);
        residual::discover(raw, bytes, &ops, &mut map);
        // 4634c0: four BusinessInfo fields copied by the allocator. Their
        // widths, row-relative offsets and common index register identify the table.
        let mut loads = Vec::new();
        for at in 0..bytes.len().saturating_sub(5) {
            if matches!(bytes[at], 0x8a | 0x8b)
                && bytes[at + 1] & 0xc0 == 0x80
                && bytes[at + 1] & 7 != 4
                && let Some(address) = word(bytes, at + 2)
            {
                loads.push((at, bytes[at], bytes[at + 1] & 7, address));
            }
        }
        for row in loads.windows(4) {
            let [a, b, c, d] = row else {
                continue;
            };
            if a.1 == 0x8b
                && b.1 == 0x8a
                && c.1 == 0x8a
                && d.1 == 0x8b
                && a.2 == b.2
                && a.2 == c.2
                && a.2 == d.2
                && b.3 == a.3.wrapping_add(0x50)
                && c.3 == b.3.wrapping_add(1)
                && d.3 == a.3.wrapping_add(0x64)
                && d.0 - a.0 < 64
                && let Some(base) = a.3.checked_sub(0x0c)
                && readable(raw, base, 45 * 116)
            {
                put(&mut map, 0x53a960, base);
            }
        }
        // 4d8fde: numeric callback result times a double conversion scale,
        // spilled to f32, followed by the bounded product-count field.
        for operand in &ops {
            if operand.is(0xdc, 1) && operand.at >= 5 && bytes[operand.at - 5] == 0xe8 {
                let tail = &bytes[operand.at + 6..(operand.at + 32).min(bytes.len())];
                if tail
                    .windows(4)
                    .any(|w| w[0] == 0xd9 && w[1] == 0x5c && w[2] == 0x24)
                    && tail
                        .windows(3)
                        .any(|w| w[0] == 0x8a && w[1] & 0xc0 == 0x40 && w[2] == 0x4c)
                {
                    put(&mut map, 0x5267e0, operand.address);
                }
            }
        }
        // 4611b4: the ordinary and special residential rent loads feed the
        // live and pending rent fields of the same business record.
        for row in ops.windows(2) {
            let [ordinary, special] = row else {
                continue;
            };
            if ordinary.is(0xd9, 0) && special.is(0xd9, 0) && special.at - ordinary.at < 40 {
                let tail = &bytes[special.at + 6..(special.at + 80).min(bytes.len())];
                if tail
                    .windows(6)
                    .any(|w| w[0] == 0xd9 && w[1] & 0xf8 == 0x98 && word(w, 2) == Some(0x1dc))
                    && tail
                        .windows(6)
                        .any(|w| w[0] == 0xd9 && w[1] & 0xf8 == 0x98 && word(w, 2) == Some(0x204))
                {
                    put(&mut map, 0x525214, ordinary.address);
                    put(&mut map, 0x525084, special.address);
                }
            }
        }
        // 4eb331: centered horizontal velocity on both axes, and rise
        // scale reused as its bias. All three samples call one random helper.
        for row in ops.windows(6) {
            let [half, drift, rise, bias, half_z, drift_z] = row else {
                continue;
            };
            if half.is(0xd8, 4)
                && drift.is(0xd8, 1)
                && rise.is(0xd8, 1)
                && bias.is(0xd8, 0)
                && half_z.is(0xd8, 4)
                && drift_z.is(0xd8, 1)
                && half.address == half_z.address
                && drift.address == drift_z.address
                && rise.address == bias.address
                && drift_z.at - half.at < 96
            {
                let calls: Option<Vec<u32>> = [half.at, rise.at, half_z.at]
                    .into_iter()
                    .map(|at| {
                        let call = at.checked_sub(5)?;
                        (bytes[call] == 0xe8).then(|| {
                            start
                                .wrapping_add(at as u32)
                                .wrapping_add(word(bytes, call + 1).unwrap_or(0))
                        })
                    })
                    .collect();
                let Some(calls) = calls else {
                    continue;
                };
                if calls[0] != calls[1] || calls[0] != calls[2] {
                    continue;
                }
                let Ok(helper) = raw.at(UserVa(calls[0]), 64) else {
                    continue;
                };
                let multipliers: Vec<_> = operands(helper, raw)
                    .into_iter()
                    .filter(|o| o.is(0xd8, 1))
                    .collect();
                if multipliers.len() != 1 {
                    continue;
                }
                for (key, value) in [
                    (0x52502c, half.address),
                    (0x52508c, drift.address),
                    (0x525b60, rise.address),
                    (0x52aef0, multipliers[0].address),
                ] {
                    put(&mut map, key, value);
                }
            }
        }
        // 4eb48b: age is converted to float, scaled and spilled before a
        // three-coordinate point is emitted with negated Z. Array strides
        // distinguish this collector from unrelated float-to-int routines.
        for operand in &ops {
            if !operand.is(0xd8, 1) {
                continue;
            }
            let begin = operand.at.saturating_sub(32);
            let end = (operand.at + 100).min(bytes.len());
            let before = &bytes[begin..operand.at];
            let after = &bytes[operand.at + 6..end];
            if before
                .windows(3)
                .any(|w| w[0] == 0xdb && w[1] == 0x44 && w[2] == 0x24)
                && after.windows(2).any(|w| w == [0xd9, 0xe0])
                && after
                    .windows(3)
                    .any(|w| w[0] == 0x83 && w[1] & 0xf8 == 0xc0 && w[2] == 20)
                && after
                    .windows(3)
                    .any(|w| w[0] == 0x83 && w[1] & 0xf8 == 0xc0 && w[2] == 12)
            {
                put(&mut map, 0x525210, operand.address);
            }
        }
        // 445720: volume affine scale, category affine scale, then a
        // three-way quality load. The category bias is also the first quality.
        for row in ops.windows(7) {
            let [scale, bias, category, bump, high, medium, low] = row else {
                continue;
            };
            if !scale.is(0xdc, 1)
                || !bias.is(0xdc, 0)
                || !category.is(0xd8, 1)
                || !bump.is(0xd8, 0)
                || !high.is(0xd9, 0)
                || !medium.is(0xd9, 0)
                || !low.is(0xd9, 0)
                || bias.at - scale.at > 64
                || category.at - bias.at > 160
                || bump.at != category.at + 6
                || high.at - bump.at > 100
                || medium.at - high.at > 16
                || low.at - medium.at > 16
                || low.address != bump.address
            {
                continue;
            }
            let end = (low.at + 400).min(bytes.len());
            // The two indexed BuildingKind WORD reads select adjacent fields.
            let mut fields = Vec::new();
            for at in bias.at..end.saturating_sub(7) {
                if bytes[at] == 0x66
                    && bytes[at + 1] == 0x8b
                    && bytes[at + 2] & 0xc0 == 0x80
                    && bytes[at + 2] & 7 != 4
                    && let Some(address) = word(bytes, at + 3)
                {
                    fields.push(address);
                }
            }
            let pairs: Vec<_> = fields
                .iter()
                .filter_map(|first| {
                    fields
                        .iter()
                        .find(|second| second.checked_add(2) == Some(*first))
                        .copied()
                })
                .collect();
            if pairs.len() != 1 {
                continue;
            }
            let Some(table) = pairs[0].checked_sub(32) else {
                continue;
            };
            if !valid_building_defaults(raw, table) {
                continue;
            }
            for (key, value) in [
                (0x525b08, scale.address),
                (0x525b00, bias.address),
                (0x52502c, category.address),
                (0x525034, bump.address),
                (0x5251e8, high.address),
                (0x525b10, medium.address),
                (0x5365d0, table),
            ] {
                put(&mut map, key, value);
            }
            // Installation DWORD: indexed, no base, scale four, row field 0x54.
            for at in low.at..(low.at + 80).min(bytes.len()).saturating_sub(7) {
                if bytes[at] == 0x8b
                    && bytes[at + 1] & 0xc7 == 4
                    && bytes[at + 2] & 0xc7 == 0x85
                    && let Some(base) = word(bytes, at + 3).and_then(|v| v.checked_sub(0x54))
                    && readable(raw, base, 45 * 116)
                {
                    put(&mut map, 0x53a960, base);
                }
            }
        }
        // 461550: sqrt(volume), reciprocal and reduction use the SAME f64
        // referent, followed by the live construction-discount load.
        for row in ops.windows(3) {
            let [divide, subtract, discount] = row else {
                continue;
            };
            if divide.is(0xdc, 7)
                && subtract.is(0xdc, 5)
                && discount.is(0xd9, 0)
                && subtract.at == divide.at + 6
                && discount.at == subtract.at + 6
                && divide.address == subtract.address
                && divide.at >= 2
                && bytes[divide.at - 2..divide.at] == [0xd9, 0xfa]
            {
                put(&mut map, 0x525c40, divide.address);
                put(&mut map, 0x53be78, discount.address);
            }
        }
        // 446130: two origins, four grid products and two midpoint products.
        for row in ops.windows(8) {
            let [sy, sx, a, b, h, c, d, j] = row else {
                continue;
            };
            if sy.is(0xd8, 4)
                && sx.is(0xd8, 4)
                && sx.address == sy.address
                && sx.at - sy.at < 24
                && [a, b, h, c, d, j].into_iter().all(|o| o.is(0xd8, 1))
                && j.at - sy.at < 180
                && a.address == b.address
                && a.address == c.address
                && a.address == d.address
                && h.address == j.address
            {
                put(&mut map, 0x525098, sx.address);
                put(&mut map, 0x5250a0, a.address);
                put(&mut map, 0x52502c, h.address);
            }
        }
        // 4613f3: indexed wholesale * markup, f64 bias, f32 scale, integer
        // conversion and inverse scale. The paired fields share a row base.
        for row in ops.windows(3) {
            let [bias, scale, inverse] = row else {
                continue;
            };
            if bias.is(0xdc, 0)
                && scale.is(0xd8, 1)
                && inverse.is(0xd8, 1)
                && scale.at == bias.at + 6
                && inverse.at - scale.at < 48
                && bias.at >= 12
            {
                let before = &bytes[bias.at - 12..bias.at];
                if before[0] == 0xd9
                    && before[1] & 0xc0 == 0x80
                    && before[6] == 0xd8
                    && before[7] & 0xf8 == 0x88
                    && word(before, 8) == word(before, 2).and_then(|v| v.checked_add(4))
                {
                    put(&mut map, 0x525c38, bias.address);
                    put(&mut map, 0x5250a0, scale.address);
                    put(&mut map, 0x52524c, inverse.address);
                }
            }
        }
        // 48a6d0: signed allowance + account cash, compared with a stack cost.
        for operand in &ops {
            if operand.is(0xdb, 0)
                && bytes.get(operand.at + 6..operand.at + 9) == Some(&[0xd8, 0x41, 4])
                && bytes.get(operand.at + 9..operand.at + 13) == Some(&[0xd8, 0x5c, 0x24, 4])
            {
                put(&mut map, 0x541c7c, operand.address);
            }
        }
    }
    map
}
fn valid_building_defaults(raw: &RawPe<'_>, address: u32) -> bool {
    let Ok(bytes) = raw.at(UserVa(address), 3 * 46) else {
        return false;
    };
    let rows = bytes.as_chunks::<46>().0;
    rows.iter().all(|r| {
        let Some(end) = r[..32].iter().position(|b| *b == 0) else {
            return false;
        };
        end > 0
            && r[..end]
                .iter()
                .all(|b| b.is_ascii_alphabetic() || *b == b'_')
            && r[end..32].iter().all(|b| *b == 0)
    }) && rows[0][..32] != rows[1][..32]
        && rows[0][..32] != rows[2][..32]
        && rows[1][..32] != rows[2][..32]
}
fn building_defaults(
    raw: &RawPe<'_>,
    bytes: &[u8],
    start: u32,
    map: &mut BTreeMap<u32, Result<u32, Absence>>,
) {
    for at in 0..bytes.len().saturating_sub(3 * 46 - 1) {
        if (at == 0 || bytes[at - 1] == 0)
            && bytes[at].is_ascii_alphabetic()
            && let Some(address) = start.checked_add(at as u32)
            && valid_building_defaults(raw, address)
        {
            put(map, 0x5365d0, address);
        }
    }
}

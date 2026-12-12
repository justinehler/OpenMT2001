//! Original466fa0 financial snapshots used by the AI controller.
use crate::{
    game_data::ai::TARGET_PARAMETERS,
    player_manager::{Player, put, word},
    x87::Sum,
};

/// Separate income banks used by AI finance and railroad investment queries.
#[derive(Clone, Copy, Debug)]
pub struct IncomeTotals {
    pub railroads: [f32; 4],
    pub utilities: [f32; 4],
}

impl IncomeTotals {
    /// 0x48def0 reads the railroad bank settled by 0x48df00; 0x48dec0
    /// reads the utility bank settled by 0x48dfc0. Keep the latter in native
    /// order (water, electrical, gas, telecom) for the reverse category table.
    pub fn from_economy(
        properties: &crate::economy::PropertyIncome,
        utilities: &crate::economy::Utilities,
    ) -> Self {
        let totals = utilities.totals;
        Self {
            railroads: properties.totals,
            utilities: [totals[2], totals[3], totals[1], totals[0]],
        }
    }
}

///471320 traverses every category, retaining the accumulated owned count but
/// clearing the subtotal for each utility/transport category encountered.
pub fn projected_income(
    owner: u8,
    categories: &[[u8; 0x17c]; 52],
    railroad_income: &[f32; 4],
    utility_income: &[f32; 4],
    image: &crate::pe::PeImage<'_>,
) -> Result<i32, String> {
    let data = image.game_data()?;
    let catalog = data
        .get(crate::game_data::world::CATEGORY_CATALOG)
        .map_err(|e| e.to_string())?;
    let mut parameters = None;
    let mut count = 0i32;
    let mut subtotal = 0.0;
    for category in 0..52 {
        let group = catalog
            .rows
            .get(category)
            .ok_or("AI district query leaves category table")?
            .district as i32;
        if !matches!(group, 10 | 11) {
            continue;
        }
        let parameters = match parameters {
            Some(existing) => existing,
            None => {
                let resolved = data.get(TARGET_PARAMETERS).map_err(|e| e.to_string())?;
                parameters = Some(resolved);
                resolved
            }
        };
        let table = parameters.utility_categories[usize::from(group == 10)];
        let mut owned = [false; 4];
        for (owned, id) in owned.iter_mut().zip(table) {
            let record = categories
                .get(id as usize)
                .ok_or("AI projected category leaves pool")?;
            *owned = i32::from(record[5] as i8) == i32::from(owner) + 1;
            count = count.wrapping_add(i32::from(*owned));
        }
        subtotal = 0.0;
        for (index, owned) in owned.into_iter().enumerate() {
            if !owned {
                continue;
            }
            let value = if group == 10 {
                railroad_income[3 - index]
            } else {
                utility_income[3 - index]
            };
            let mut amount = Sum::from_i32(count);
            amount.mul_f32(parameters.utility_percent)?;
            amount.mul_f32(value)?;
            amount.add_f32(subtotal)?;
            subtotal = amount.to_f32();
        }
    }
    Ok(Sum::from_f32(subtotal)?.ftol_low_word())
}

///472090 counts unordered cash comparisons as well as strictly richer rivals.
pub fn cash_rank(player: &Player, players: &[Player]) -> u32 {
    let cash = f32::from_bits(word(&player.bytes, 4));
    1 + players
        .iter()
        .filter(|other| {
            let other_cash = f32::from_bits(word(&other.bytes, 4));
            other.bytes[0x10] != 0
                && other.bytes[0x1bc] != player.bytes[0x1bc]
                && (cash < other_cash || cash.is_nan() || other_cash.is_nan())
        })
        .count() as u32
}

///471f50: the opposite ledger bank, with slots21 and37 deliberately omitted.
pub fn income(player: &Player, current: bool) -> Result<f32, String> {
    Ok(income_extended(player, current)?.to_f32())
}

/// Preserve ST0 for callers such as strategic scoring which do not store f32.
pub fn income_extended(player: &Player, current: bool) -> Result<Sum, String> {
    let bank = if current {
        usize::from(player.bytes[0x144])
    } else {
        usize::from(player.bytes[0x144] == 0)
    };
    let base = 0x14 + bank * 152;
    if base + 37 * 4 > player.bytes.len() {
        return Err("AI income bank leaves player".into());
    }
    let mut sums = [Sum::default(); 2];
    for (sum, indices) in sums.iter_mut().zip([0..21, 22..37]) {
        for index in indices {
            let value = f32::from_bits(word(&player.bytes, base + index * 4));
            if value.is_nan() {
                return Ok(Sum::default());
            }
            sum.add_f32(value)?;
        }
    }
    let [first, mut second] = sums;
    second.add(first);
    Ok(if second.compare(Sum::default()).is_gt() {
        second
    } else {
        Sum::default()
    })
}

///47d790: income multiplied by the active profile row, capped by its WORD.
pub fn budget(player: &Player, profiles: &[[u8; 0x650]]) -> Result<f32, String> {
    let income = f32::from_bits(word(&player.bytes, 0xca4));
    if income <= 0.0 || income.is_nan() {
        return Ok(0.0);
    }
    let profile = crate::ai_profiles::from_character(profiles, word(&player.bytes, 0x150) as usize)
        .ok_or("AI budget character leaves profiles")?;
    let at = (word(&player.bytes, 0x13f4) as usize)
        .checked_mul(36)
        .and_then(|v| v.checked_add(0x5b4))
        .ok_or("AI budget row overflow")?;
    let row = profile
        .get(at..at + 6)
        .ok_or("AI budget row leaves character table")?;
    let multiplier = f32::from_le_bytes(row[..4].try_into().unwrap());
    let cap = Sum::from_i32(i32::from(u16::from_le_bytes(row[4..6].try_into().unwrap())));
    if !income.is_finite() || !multiplier.is_finite() {
        // 47d7db..47d800 retains an exceptional product. An unordered FCOM
        // sets C0/C2/C3, so TEST AH,41 takes the branch that keeps the NaN.
        let product = crate::x87::exceptional::mul(f64::from(multiplier), f64::from(income));
        return Ok(if product > f64::from(cap.to_f32()) {
            cap.to_f32()
        } else {
            product as f32
        });
    }
    let mut product = Sum::from_f32(income)?;
    product.mul_f32(multiplier)?;
    Ok(if product.compare(cap).is_gt() {
        cap
    } else {
        product
    }
    .to_f32())
}

/// Source list rows are retained in their original order. The original sums all
/// b44 rows, including rows whose active byte is clear. `projected` is471320.
pub fn update(
    slot: usize,
    players: &mut [Player],
    profiles: &[[u8; 0x650]],
    normal_tick: u32,
    periodic: bool,
    balances: &[f32],
    projected: i32,
) -> Result<(), String> {
    if slot >= players.len() {
        return Err("AI finance player leaves roster".into());
    }
    let (before, rest) = players.split_at_mut(slot);
    let (player, after) = rest.split_first_mut().unwrap();
    let peers: Vec<_> = before
        .iter()
        .map(Some)
        .chain(std::iter::once(None))
        .chain(after.iter().map(Some))
        .collect();
    update_selected(
        player,
        &peers,
        profiles,
        normal_tick,
        periodic,
        balances,
        projected,
    )
}

/// `None` denotes the selected player in manager order. This permits the normal
/// controller to retain exclusive access to its allocation while reading rivals.
pub fn update_selected(
    player: &mut Player,
    peers: &[Option<&Player>],
    profiles: &[[u8; 0x650]],
    normal_tick: u32,
    periodic: bool,
    balances: &[f32],
    projected: i32,
) -> Result<(), String> {
    if player.bytes.len() < 0x1e50 {
        return Err("truncated AI finance player".into());
    }
    if periodic {
        let due = u16::from_le_bytes(player.bytes[0xb4e..0xb50].try_into().unwrap());
        if normal_tick < u32::from(due) {
            return Ok(());
        }
        player.bytes[0xb4e..0xb50]
            .copy_from_slice(&(normal_tick.wrapping_add(250) as u16).to_le_bytes());
    }
    let rank = |subject: &Player, current: &Player| {
        let cash = f32::from_bits(word(&subject.bytes, 4));
        1 + peers
            .iter()
            .filter(|p| {
                let other = p.unwrap_or(current);
                let value = f32::from_bits(word(&other.bytes, 4));
                other.bytes[0x10] != 0
                    && other.bytes[0x1bc] != subject.bytes[0x1bc]
                    && (cash < value || cash.is_nan() || value.is_nan())
            })
            .count() as u32
    };
    let cash = word(&player.bytes, 4);
    put(&mut player.bytes, 0xc9c, cash);
    let cash_rank = rank(player, player);
    put(&mut player.bytes, 0xca0, cash_rank);
    let own_income = income(player, false)?;
    put(&mut player.bytes, 0xca4, own_income.to_bits());
    // A cleared ownership row reads timetable bits as a float. Unassigned
    // cells are NaNs; native FADD propagates them and _ftol (50e928) yields
    // integer-indefinite, whose low word is zero. Do not feed that NaN to
    // the finite-only x87 accumulator.
    let total = if balances.iter().any(|value| value.is_nan()) {
        0.0
    } else {
        let mut balance = Sum::default();
        for &value in balances {
            balance.add_f32(value)?;
        }
        let mut total = Sum::from_i32(projected);
        total.add_f32(balance.to_f32())?;
        Sum::from_i32(total.ftol_low_word()).to_f32()
    };
    put(&mut player.bytes, 0xca8, total.to_bits());
    let allocation = budget(player, profiles)?;
    put(&mut player.bytes, 0xcac, allocation.to_bits());
    for (index, peer) in peers.iter().enumerate() {
        let peer = peer.unwrap_or(player);
        if peer.bytes[0x10] == 0 {
            continue;
        }
        let cash = word(&peer.bytes, 4);
        let rank = rank(peer, player);
        let income = income(peer, false)?;
        let row = 0xcd8 + index * 60;
        if row + 24 > player.bytes.len() {
            return Err("AI finance rival row leaves player".into());
        }
        put(&mut player.bytes, row, cash);
        put(&mut player.bytes, row + 4, rank);
        put(&mut player.bytes, row + 8, income.to_bits());
    }
    let rank = |value: f32, current: &Player| {
        1 + peers
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                p.unwrap_or(current).bytes[0x10] != 0
                    && f32::from_bits(word(&current.bytes, 0xce0 + i * 60)) > value
            })
            .count() as u32
    };
    let own_rank = rank(own_income, player);
    put(&mut player.bytes, 0xcb0, own_rank);
    for (index, peer) in peers.iter().enumerate() {
        if peer.unwrap_or(player).bytes[0x10] == 0 {
            continue;
        }
        let income = f32::from_bits(word(&player.bytes, 0xce0 + index * 60));
        let rank = rank(income, player);
        put(&mut player.bytes, 0xcec + index * 60, rank);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nan_budget_inputs() -> (Player, [[u8; 0x650]; 10]) {
        let mut player = Player {
            reference: 0x10010000,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        put(&mut player.bytes, 4, 0x4603776b);
        put(&mut player.bytes, 0xc, u32::MAX);
        player.bytes[0x144] = 1;
        put(&mut player.bytes, 0x14, 0x4540bb2c);
        put(&mut player.bytes, 0x150, 2);
        player.bytes[0x1bc] = 2;
        put(&mut player.bytes, 0x13f4, 23);
        let mut profiles = [[0; 0x650]; 10];
        put(&mut profiles[3], 0x2a0, u32::MAX);
        put(&mut profiles[3], 0x2a4, u32::MAX);
        (player, profiles)
    }

    #[test]
    fn adjacent_timetable_nan_survives_finance_budget_store() {
        let (mut player, profiles) = nan_budget_inputs();
        update_selected(&mut player, &[None], &profiles, 0, false, &[], 0).unwrap();
        // Original 471f50 -> 47d790 -> 467064 on these inputs stores the
        // negative NaN unchanged. Its later 50e928 FISTP is 64-bit:
        // integer-indefinite is 80000000:00000000, with a zero low word.
        assert_eq!(word(&player.bytes, 0xca4), 0x4540bb2c);
        assert_eq!(word(&player.bytes, 0xcac), 0xffffffff);
        assert_eq!(
            crate::economy::ftol_low_word(f64::from(f32::from_bits(word(&player.bytes, 0xcac)))),
            0
        );
    }

    #[test]
    #[ignore = "requires original executable strategy tables"]
    fn adjacent_timetable_nan_selects_native_cash_strategy() {
        let (mut player, mut profiles) = nan_budget_inputs();
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        crate::ai_selection::select(
            &mut player,
            &mut profiles,
            &image,
            crate::ai_selection::Time { hour: 0, year: 75 },
            |call, player, profiles| {
                if call.address == 0x466fa0 {
                    update_selected(player, &[None], profiles, 0, false, &[], 0)?;
                }
                Ok(crate::ai_selection::Reply::default())
            },
        )
        .unwrap();
        // Unordered FCOM sets C0, so 47a668 does not jump past this branch.
        assert_eq!(word(&player.bytes, 0xcac), 0xffffffff);
        assert_eq!(word(&player.bytes, 0xb88), 0);
        assert_eq!(word(&player.bytes, 0xb8c), 0);
        assert_eq!(word(&player.bytes, 0xb54), 1);
        assert_eq!(
            &player.bytes[0xe3c..0x1150],
            image.at(0x53de54, 788).unwrap()
        );
    }

    #[test]
    fn budget_after_partnerless_offer_history_reads_adjacent_character() {
        let mut player = Player {
            reference: 0x10010000,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        put(&mut player.bytes, 0x150, 4);
        put(&mut player.bytes, 0x228, 214013);
        put(&mut player.bytes, 0x22c, 2531011);
        put(&mut player.bytes, 0xca4, 700f32.to_bits());
        let mut profiles = [[0; 0x650]; 10];
        profiles[4][0x5bb] = 10;

        // 469850 permits partner -1. Category 43's history age then aliases
        // player+13f4, the row used by 47d790. Both stores occur natively.
        crate::ai_messages::offers::negotiation::remember(
            &mut player,
            43,
            550f32.to_bits(),
            -1,
            &profiles,
        )
        .unwrap();
        assert_eq!(word(&player.bytes, 0x13f4), 25);
        assert_eq!(budget(&player, &profiles).unwrap(), 0.0);

        // The lookup is backed by live neighboring profile bytes, rather
        // than a zero fallback or a clamped difficulty row.
        put(&mut profiles[5], 0x2e8, 0.25f32.to_bits());
        profiles[5][0x2ec..0x2ee].copy_from_slice(&17u16.to_le_bytes());
        assert_eq!(budget(&player, &profiles).unwrap(), 17.0);
    }

    #[test]
    #[ignore = "requires original471320 observations"]
    fn matches_native_projected_income() {
        let data = std::fs::read(crate::fixtures::path("NATIVE_AI_PROJECTED")).unwrap();
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        let mut r = Reader(&data);
        assert_eq!(r.take(8), b"MTAIPR01");
        for _ in 0..r.word() {
            let owners = r.take(52);
            let values: [f32; 8] = std::array::from_fn(|_| f32::from_bits(r.word()));
            let expected = r.word() as i32;
            let mut categories = [[0; 0x17c]; 52];
            for (row, &owner) in categories.iter_mut().zip(owners) {
                row[5] = owner;
            }
            assert_eq!(
                projected_income(
                    1,
                    &categories,
                    values[4..].try_into().unwrap(),
                    values[..4].try_into().unwrap(),
                    &image
                )
                .unwrap(),
                expected
            );
        }
        assert!(r.0.is_empty());
    }
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> &'a [u8] {
            let (a, b) = self.0.split_at(n);
            self.0 = b;
            a
        }
        fn word(&mut self) -> u32 {
            u32::from_le_bytes(self.take(4).try_into().unwrap())
        }
        fn blob(&mut self) -> &'a [u8] {
            let n = self.word() as usize;
            self.take(n)
        }
    }
    #[test]
    #[ignore = "requires original466fa0 observations"]
    fn matches_native_finance() {
        let data = std::fs::read(crate::fixtures::path("NATIVE_AI_FINANCE")).unwrap();
        let mut r = Reader(&data);
        assert_eq!(r.take(8), b"MTAFIN03");
        for _ in 0..r.word() {
            let name = std::str::from_utf8(r.blob()).unwrap();
            let tick = r.word();
            let periodic = r.word() != 0;
            let projected = r.word() as i32;
            let balances: Vec<_> = (0..r.word()).map(|_| f32::from_bits(r.word())).collect();
            let profiles = vec![r.blob().try_into().unwrap()];
            let mut players: Vec<_> = (0..6)
                .map(|i| Player {
                    reference: 0x10010000 + i * 0x3000,
                    bytes: r.blob().to_vec(),
                    auxiliaries: vec![],
                })
                .collect();
            let expected: Vec<_> = (0..6).map(|_| r.blob()).collect();
            update(
                0,
                &mut players,
                &profiles,
                tick,
                periodic,
                &balances,
                projected,
            )
            .unwrap();
            for (i, (p, e)) in players.iter().zip(expected).enumerate() {
                for (at, (&a, &b)) in p.bytes.iter().zip(e).enumerate() {
                    assert_eq!(a, b, "{name}: player{i}+{at:x}");
                }
            }
        }
        assert!(r.0.is_empty());
    }
}

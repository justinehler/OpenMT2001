//! Original strategic scores (47a140..47a490) and weighted stage choice467840.
//! Every score is signed wrapping32-bit; RNG state advances only on the native
//! weighted branch. Query callbacks remain ordered, with extended income ST0.
use crate::{
    game_data::ai::TARGET_PARAMETERS,
    pe::PeImage,
    player_manager::{Player, put, word},
    x87::Sum,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    FirstDay,
    GroupSize(u32),
    OwnedInGroup(u32),
    UtilityOrTransport(u32),
    Income,
    OccupiedArea(u32),
    OwnsGroup(u32),
    LandscapeCount(u32),
    OwnedCategories,
    BusinessCount(u32),
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Reply {
    pub value: u32,
    pub extended: Sum,
}
impl From<u32> for Reply {
    fn from(value: u32) -> Self {
        Self {
            value,
            ..Default::default()
        }
    }
}

/// Original callbacks471f50/47ff20 can inspect the current player. Peer bytes
/// are read in roster order; the current player is represented by None.
/// `active_player_count` is the manager's count of live players (86d1fc), which
/// elimination lowers, not the roster size (86d1f8).
pub fn contribute(
    entry: u32,
    player: &Player,
    peers: &[Option<&Player>],
    active_player_count: u32,
    image: &PeImage<'_>,
    scores: &mut [i32; 2],
    mut query: impl FnMut(Query) -> Result<Reply, String>,
) -> Result<(), String> {
    use crate::gameplay_values::ai_weights::STRATEGIC_SCORING as W;
    let mut total = 0i32;
    match entry {
        0x47a140 => {
            for index in 0..12 {
                let size = query(Query::GroupSize(index))?.value as i32;
                let owned = query(Query::OwnedInGroup(index))?.value as i32;
                if size.wrapping_sub(owned) == 1 {
                    total = total.wrapping_add(W.near_monopoly_bonus);
                }
            }
        }
        0x47a1c0 => {
            for index in 0..12 {
                let category = crate::ai_strategy_queries::group(image, index)?[0] as u32;
                if query(Query::UtilityOrTransport(category))?.value as u8 == 0 {
                    continue;
                }
                let size = query(Query::GroupSize(index))?.value;
                let owned = query(Query::OwnedInGroup(index))?.value;
                if matches!((size, owned), (3, 1) | (4, 2)) {
                    total = total.wrapping_add(W.partial_utility_group_bonus);
                }
            }
        }
        0x47a280 => {
            if query(Query::FirstDay)?.value as u8 != 0 {
                return Ok(());
            }
            let income = query(Query::Income)?.extended;
            let parameters = image.item(TARGET_PARAMETERS)?;
            let mut shortfall = Sum::from_f32(parameters.shortfall_base)?;
            let mut minus_income = income;
            minus_income.mul_f32(-1.0)?;
            shortfall.add(minus_income);
            scores[1] = scores[1].wrapping_add(income_weight(shortfall, image)?);
            let mut surplus = income;
            surplus.add_f32(-parameters.surplus_bias)?;
            scores[0] = scores[0].wrapping_add(income_weight(surplus, image)?);
            return Ok(());
        }
        0x47a360 => {
            for category in 0..52 {
                if query(Query::UtilityOrTransport(category))?.value as u8 == 0
                    && player.bytes[0x178 + category as usize] != 0
                {
                    let area = query(Query::OccupiedArea(category))?.value as i32;
                    total = total.wrapping_add(W.max_buildable_area.wrapping_sub(area));
                }
            }
        }
        0x47a3b0 | 0x47a3f0 => {
            let (wanted, weight) = if entry == 0x47a3b0 {
                (0, W.zero_landscape_bonus)
            } else {
                (1, W.one_landscape_bonus)
            };
            for group in 0..12 {
                if query(Query::OwnsGroup(group))?.value as u8 != 0
                    && query(Query::LandscapeCount(group))?.value == wanted
                {
                    total = total.wrapping_add(weight);
                }
            }
        }
        0x47a430 => {
            let cash =
                crate::economy::ftol_low_word(f64::from(f32::from_bits(word(&player.bytes, 4))));
            if query(Query::OwnedCategories)?.value == 0 && cash > W.landless_cash_threshold {
                total = (cash - W.landless_cash_threshold) / W.landless_cash_divisor
                    + W.landless_cash_base_bonus;
            }
        }
        0x47a490 => {
            let owned = i32::from(u16::from_le_bytes(
                player.bytes[0xb44..0xb46].try_into().unwrap(),
            ));
            // 47a490 walks roster slots up to the live-player count. Once a
            // player is out, the last slots are never compared, although the
            // players in them may still be active.
            for (slot, peer) in peers.iter().take(active_player_count as usize).enumerate() {
                let peer = peer.unwrap_or(player);
                if peer.bytes[0x10] != 0
                    && peer.bytes[0x1bc] != player.bytes[0x1bc]
                    && owned < (query(Query::BusinessCount(slot as u32))?.value as i32)
                {
                    total = total.wrapping_add(W.rival_ahead_bonus);
                }
            }
        }
        _ => return Err(format!("unrecovered strategic score {entry:08x}")),
    }
    scores[0] = scores[0].wrapping_add(total);
    Ok(())
}

fn income_weight(mut amount: Sum, image: &PeImage<'_>) -> Result<i32, String> {
    let parameters = image.item(TARGET_PARAMETERS)?;
    amount.mul_f32(parameters.income_percent)?;
    let floor = Sum::from_f32(parameters.income_floor)?;
    if amount.compare(floor).is_lt() {
        amount = floor;
    }
    // The original ceilings the FTOL low word, even when that word wraps.
    let mut value = amount.ftol_low_word();
    if amount.compare(Sum::from_i32(value)).is_gt() {
        value = value.wrapping_add(1);
    }
    let weights = crate::gameplay_values::ai_weights::STRATEGIC_SCORING;
    Ok(value
        .wrapping_mul(weights.income_weight_step)
        .min(weights.income_weight_cap))
}

///467820/467840. Stage2 weights use the first score; stage1 the second.
pub fn choose(
    player: &mut Player,
    peers: &[Option<&Player>],
    active_player_count: u32,
    image: &PeImage<'_>,
    mode: i32,
    mut query: impl FnMut(Query, &Player) -> Result<Reply, String>,
) -> Result<u32, String> {
    choose_with(player, mode, |entry, player, scores| {
        if let Some(entry) = entry {
            contribute(
                entry,
                player,
                peers,
                active_player_count,
                image,
                scores,
                |call| query(call, player),
            )?;
            Ok(0)
        } else {
            Ok(query(Query::FirstDay, player)?.value)
        }
    })
}

fn choose_with(
    player: &mut Player,
    mode: i32,
    mut evaluate: impl FnMut(Option<u32>, &Player, &mut [i32; 2]) -> Result<u32, String>,
) -> Result<u32, String> {
    crate::ai_trace::player("stage", player);
    if player.bytes[0x1e44] > 1 {
        return Ok(1);
    }
    use crate::gameplay_values::ai_weights::STRATEGIC_SCORING as W;
    let first_day = evaluate(None, player, &mut [0; 2])? as u8 != 0;
    let mut stage2 = if first_day {
        W.first_day_stage2_bias
    } else {
        0
    };
    let mut stage1 = if first_day {
        W.first_day_stage1_bias
    } else {
        0
    };
    for (entry, target_stage2) in [
        (0x47a140, true),
        (0x47a1c0, true),
        (0x47a280, true),
        (0x47a360, false),
        (0x47a3b0, false),
        (0x47a3f0, false),
        (0x47a430, true),
        (0x47a490, false),
    ] {
        let mut pair = if target_stage2 {
            [stage2, stage1]
        } else {
            [stage1, stage2]
        };
        evaluate(Some(entry), player, &mut pair)?;
        if target_stage2 {
            [stage2, stage1] = pair;
        } else {
            [stage1, stage2] = pair;
        }
    }
    if mode == 6 {
        stage1 = stage1.wrapping_add(W.mode6_stage1_bonus);
    }
    if let Some(tick) = crate::ai_trace::tick() {
        eprintln!(
            "SCORE t={tick} slot={} stage1={stage1} stage2={stage2}",
            player.bytes[0x1bc]
        );
    }
    if stage2 >= 0 && stage1 >= 0 {
        let random = word(&player.bytes, 0x228)
            .wrapping_mul(word(&player.bytes, 0x224))
            .wrapping_add(word(&player.bytes, 0x22c));
        put(&mut player.bytes, 0x224, random);
        let divisor = stage1.wrapping_add(stage2).wrapping_add(1);
        if divisor == 0 {
            return Err("native AI weighted score division by zero".into());
        }
        let draw = ((random >> 16) & 0x7fff) as i32 % divisor;
        Ok(1 + u32::from(draw <= stage2))
    } else if stage2 > 0 {
        Ok(2)
    } else if stage1 > 0 && stage2 < 0 {
        Ok(1)
    } else {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    #[ignore = "requires original strategy score observations"]
    fn matches_native_contributors() {
        let data = std::fs::read(crate::fixtures::path("NATIVE_AI_STRATEGY_SCORES")).unwrap();
        let original = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let mut r = Reader(&data);
        assert_eq!(r.take(8), b"MTSCOR02");
        for _ in 0..r.word() {
            let name = std::str::from_utf8(r.blob()).unwrap();
            let entry = r.word();
            assert_eq!(r.word(), 0x037f);
            let mut scores = [r.word() as i32, r.word() as i32];
            let expected = [r.word() as i32, r.word() as i32];
            let mut trace = vec![];
            for _ in 0..r.word() {
                let h: [u32; 7] = std::array::from_fn(|_| r.word());
                let args: Vec<_> = (0..h[5]).map(|_| r.word()).collect();
                trace.push((h, args));
            }
            let player = Player {
                reference: 0x10010000,
                bytes: r.blob().to_vec(),
                auxiliaries: vec![],
            };
            let after = r.blob();
            let groups = r.blob();
            let pointers = r.blob();
            let records = r.blob();
            let players: Vec<_> = records
                .as_chunks::<0x300>()
                .0
                .iter()
                .enumerate()
                .map(|(i, b)| Player {
                    reference: word(pointers, i * 4),
                    bytes: b.to_vec(),
                    auxiliaries: vec![],
                })
                .collect();
            let peers: Vec<_> = players.iter().map(Some).collect();
            let mut exe = original.clone();
            let image = PeImage::parse(&exe).unwrap();
            let at =
                image.at(0x5397ac, groups.len()).unwrap().as_ptr() as usize - exe.as_ptr() as usize;
            exe[at..at + groups.len()].copy_from_slice(groups);
            let data = crate::game_data::testing::authored_ai(&exe).unwrap();
            let image = PeImage::with_game_data(&exe, &data).unwrap();
            let mut cursor = 0;
            contribute(
                entry,
                &player,
                &peers,
                peers.len() as u32,
                &image,
                &mut scores,
                |query| {
                    let (h, args) = &trace[cursor];
                    cursor += 1;
                    let (address, expected_args) = match query {
                        Query::FirstDay => (0x470ad0, vec![]),
                        Query::GroupSize(i) => (0x46e380, vec![i]),
                        Query::OwnedInGroup(i) => (0x46e490, vec![player.reference, i]),
                        Query::UtilityOrTransport(i) => (0x476920, vec![i]),
                        Query::Income => (0x471f50, vec![0, player.reference]),
                        Query::OccupiedArea(i) => (0x473c90, vec![i]),
                        Query::OwnsGroup(i) => (0x48a770, vec![i]),
                        Query::LandscapeCount(i) => (0x477780, vec![i]),
                        Query::OwnedCategories => (0x46afe0, vec![]),
                        Query::BusinessCount(i) => (0x47ff20, vec![i]),
                    };
                    assert_eq!(address, h[0], "{name} target");
                    assert_eq!(expected_args, *args, "{name} args");
                    Ok(Reply {
                        value: h[3],
                        extended: Sum::from_f32(f32::from_bits(h[4])).unwrap(),
                    })
                },
            )
            .unwrap();
            assert_eq!(cursor, trace.len(), "{name} full trace");
            assert_eq!(scores, expected, "{name} scores");
            assert_eq!(player.bytes, after, "{name} full player");
        }
        assert!(r.0.is_empty());
    }
    #[test]
    #[ignore = "requires original weighted strategy observations"]
    fn matches_native_weighted_choice() {
        let data = std::fs::read(crate::fixtures::path("NATIVE_AI_CHOICE")).unwrap();
        let mut r = Reader(&data);
        assert_eq!(r.take(7), b"MTCHO02");
        for _ in 0..r.word() {
            let name = std::str::from_utf8(r.blob()).unwrap();
            let config: [u32; 11] = std::array::from_fn(|_| r.word());
            assert_eq!(config[1], 0x037f);
            let mut trace = vec![];
            for _ in 0..config[3] {
                let h: [u32; 8] = std::array::from_fn(|_| r.word());
                let args: Vec<_> = (0..h[5]).map(|_| r.word()).collect();
                let pointers: Vec<_> = (0..h[7]).map(|_| r.word()).collect();
                let deltas: Vec<_> = (0..h[6]).map(|_| r.word()).collect();
                let before: Vec<_> = (0..h[7]).map(|_| r.word()).collect();
                let after: Vec<_> = (0..h[7]).map(|_| r.word()).collect();
                trace.push((h, args, pointers, deltas, before, after));
            }
            let mut player = Player {
                reference: 0x10010000,
                bytes: r.blob().to_vec(),
                auxiliaries: vec![],
            };
            let after = r.blob();
            let mut cursor = 0;
            let result = choose_with(&mut player, config[10] as i32, |entry, player, scores| {
                let (h, args, _pointers, deltas, before, after) = &trace[cursor];
                cursor += 1;
                assert_eq!(entry.unwrap_or(0x470ad0), h[0], "{name} target");
                if entry.is_some() {
                    assert_eq!(args[0], player.reference);
                    assert_eq!(
                        scores[..before.len()]
                            .iter()
                            .map(|&v| v as u32)
                            .collect::<Vec<_>>(),
                        *before,
                        "{name} accumulator before"
                    );
                    for (score, delta) in scores.iter_mut().zip(deltas) {
                        *score = score.wrapping_add(*delta as i32);
                    }
                    assert_eq!(
                        scores[..after.len()]
                            .iter()
                            .map(|&v| v as u32)
                            .collect::<Vec<_>>(),
                        *after,
                        "{name} accumulator after"
                    );
                }
                Ok(h[3])
            })
            .unwrap();
            assert_eq!(cursor, trace.len(), "{name} full trace");
            assert_eq!(result, config[2], "{name} result");
            assert_eq!(player.bytes, after, "{name} full player/RNG");
        }
        assert!(r.0.is_empty());
    }

    #[test]
    fn strategic_scoring_uses_gameplay_value_weights() {
        use crate::gameplay_values::ai_weights::STRATEGIC_SCORING as W;

        let mut bytes = [0u8; 128];
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 0x3c, 64);
        bytes[64..68].copy_from_slice(b"PE\0\0");
        bytes[68..70].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[84..86].copy_from_slice(&32u16.to_le_bytes());
        bytes[88..90].copy_from_slice(&0x10bu16.to_le_bytes());
        let mut builder = crate::game_data::StoreBuilder::new(Default::default());
        builder
            .declare(
                crate::game_data::world::GROUP_MEMBERSHIP,
                crate::game_data::SourceId(0),
                0,
                vec![],
                vec![],
            )
            .unwrap();
        builder
            .insert(
                crate::game_data::world::GROUP_MEMBERSHIP,
                crate::game_data::world::GroupMembership {
                    categories: [[0i32; 4]; 12],
                },
                false,
            )
            .unwrap();
        builder
            .declare(
                TARGET_PARAMETERS,
                crate::game_data::SourceId(0),
                0,
                vec![],
                vec![],
            )
            .unwrap();
        builder
            .insert(
                TARGET_PARAMETERS,
                crate::game_data::ai::TargetParameters {
                    shortfall_base: 100.0,
                    income_percent: 0.01,
                    income_floor: 0.0,
                    surplus_bias: 50.0,
                    cutoff_scale: 1.0,
                    history_start: 0.0,
                    utility_percent: 1.0,
                    utility_categories: [[0; 4]; 2],
                },
                false,
            )
            .unwrap();
        let data = builder.finish().unwrap();
        let image = PeImage::with_game_data(&bytes, &data).unwrap();
        let mut player = Player {
            reference: 1,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        player.bytes[0x1bc] = 0;
        player.bytes[0x178] = 1;
        put(&mut player.bytes, 4, 4000.0f32.to_bits());
        let mut peer = Player {
            reference: 2,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        peer.bytes[0x10] = 1;
        peer.bytes[0x1bc] = 1;
        let peers = [None, Some(&peer)];

        // 0x47a140: one group with size - owned == 1
        let mut scores = [0, 0];
        contribute(0x47a140, &player, &peers, 2, &image, &mut scores, |q| {
            Ok(match q {
                Query::GroupSize(0) => Reply::from(3),
                Query::OwnedInGroup(0) => Reply::from(2),
                _ => Reply::from(0),
            })
        })
        .unwrap();
        assert_eq!(scores[0], W.near_monopoly_bonus);

        // 0x47a1c0: one utility/transport group with (3, 1)
        let mut scores = [0, 0];
        contribute(0x47a1c0, &player, &peers, 2, &image, &mut scores, |q| {
            Ok(match q {
                Query::UtilityOrTransport(_) => Reply::from(1),
                Query::GroupSize(0) => Reply::from(3),
                Query::OwnedInGroup(0) => Reply::from(1),
                _ => Reply::from(0),
            })
        })
        .unwrap();
        assert_eq!(scores[0], W.partial_utility_group_bonus);

        // 0x47a360: owned category 0 with occupied area 9
        let mut scores = [0, 0];
        contribute(0x47a360, &player, &peers, 2, &image, &mut scores, |q| {
            Ok(match q {
                Query::OccupiedArea(0) => Reply::from(9),
                _ => Reply::from(0),
            })
        })
        .unwrap();
        assert_eq!(scores[0], W.max_buildable_area - 9);

        // 0x47a3b0 & 0x47a3f0
        let mut scores = [0, 0];
        contribute(0x47a3b0, &player, &peers, 2, &image, &mut scores, |q| {
            Ok(match q {
                Query::OwnsGroup(0) => Reply::from(1),
                _ => Reply::from(0),
            })
        })
        .unwrap();
        assert_eq!(scores[0], W.zero_landscape_bonus);

        let mut scores = [0, 0];
        contribute(0x47a3f0, &player, &peers, 2, &image, &mut scores, |q| {
            Ok(match q {
                Query::OwnsGroup(0) => Reply::from(1),
                Query::LandscapeCount(0) => Reply::from(1),
                _ => Reply::from(0),
            })
        })
        .unwrap();
        assert_eq!(scores[0], W.one_landscape_bonus);

        // 0x47a430: landless with cash 4000
        let mut scores = [0, 0];
        contribute(0x47a430, &player, &peers, 2, &image, &mut scores, |_| {
            Ok(Reply::from(0))
        })
        .unwrap();
        assert_eq!(
            scores[0],
            (4000 - W.landless_cash_threshold) / W.landless_cash_divisor
                + W.landless_cash_base_bonus
        );

        // 0x47a490: one rival with more businesses
        let mut scores = [0, 0];
        contribute(0x47a490, &player, &peers, 2, &image, &mut scores, |q| {
            Ok(match q {
                Query::BusinessCount(1) => Reply::from(3),
                _ => Reply::from(0),
            })
        })
        .unwrap();
        assert_eq!(scores[0], W.rival_ahead_bonus);

        // income_weight cap
        assert_eq!(
            income_weight(Sum::from_i32(10_000), &image).unwrap(),
            W.income_weight_cap
        );
        assert_eq!(
            income_weight(Sum::from_i32(100), &image).unwrap(),
            W.income_weight_step
        );

        // choose_with: first day + mode 6 -> stage2 = first_day_stage2_bias (<0),
        // stage1 = first_day_stage1_bias + mode6_stage1_bonus (>0) => returns 1
        let mut seen = None;
        let choice = choose_with(&mut player, 6, |entry, _, pair| {
            if entry.is_none() {
                Ok(1)
            } else {
                if entry == Some(0x47a140) {
                    seen = Some(*pair);
                }
                Ok(0)
            }
        })
        .unwrap();
        assert_eq!(
            seen,
            Some([W.first_day_stage2_bias, W.first_day_stage1_bias])
        );
        assert_eq!(choice, 1);
    }
}

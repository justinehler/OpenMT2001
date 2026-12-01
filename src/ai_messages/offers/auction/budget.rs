//! Original46a200, signed bid increments and per-player RNG.

use crate::player_manager::{put, word};
pub fn budget(player: &mut crate::player_manager::Player, auction: &[u8; 128]) -> u32 {
    let Some(tick) = crate::ai_trace::tick() else {
        return budget_inner(player, auction);
    };
    let lcg0 = word(&player.bytes, 0x224);
    let result = budget_inner(player, auction);
    let bytes = &player.bytes;
    eprintln!(
        "BUDGET t={tick} slot={} wait={} a68={} a6c={} cd0={} cc4={} cc8={} b64={} lcg0={lcg0:#x} lcg1={:#x} limit={} -> {result}",
        bytes[0x1bc],
        word(bytes, 8),
        word(auction, 0x68) as i32,
        word(auction, 0x6c) as i32,
        bytes[0xcd0],
        word(bytes, 0xcc4) as i32,
        word(bytes, 0xcc8) as i32,
        word(bytes, 0xb64),
        word(bytes, 0x224),
        f32::from_bits(word(bytes, 0x1dfc)),
    );
    result
}

fn budget_inner(player: &mut crate::player_manager::Player, auction: &[u8; 128]) -> u32 {
    use crate::gameplay_values::economy::{
        AUCTION_AI_CHOICE_MODULUS, AUCTION_AI_CHOICE_THRESHOLDS, AUCTION_BID_INCREMENTS,
    };
    let increments = AUCTION_BID_INCREMENTS.map(|amount| amount as i32);
    let player = &mut player.bytes;
    let high = (word(auction, 0x68) as i32).max(word(auction, 0x6c) as i32);
    if player[0xcd0] != 0 {
        let count = word(player, 0xcc4) as i32;
        let amount = high.wrapping_add(increments[0]);
        if count > 0 && amount <= word(player, 0xcc8) as i32 {
            put(player, 0xcc4, count.wrapping_sub(1) as u32);
            return amount as u32;
        }
        return 0;
    }
    let step = if word(player, 0xb64) == 1 {
        2
    } else {
        let next = word(player, 0x224)
            .wrapping_mul(word(player, 0x228))
            .wrapping_add(word(player, 0x22c));
        put(player, 0x224, next);
        let choice = ((next >> 16) & 0x7fff) % AUCTION_AI_CHOICE_MODULUS;
        if choice > AUCTION_AI_CHOICE_THRESHOLDS[1] {
            2
        } else {
            u32::from(choice > AUCTION_AI_CHOICE_THRESHOLDS[0])
        }
    };
    let limit = f64::from(f32::from_bits(word(player, 0x1dfc)));
    let mut amount = high.wrapping_add(match step {
        2 => increments[2],
        1 => increments[1],
        _ => increments[0],
    });
    if step == 2 && f64::from(amount) > limit {
        amount = high.wrapping_add(increments[1]);
    }
    if step != 0 && f64::from(amount) > limit {
        amount = high.wrapping_add(increments[0]);
    }
    if f64::from(amount) > limit {
        0
    } else {
        amount as u32
    }
}
#[test]
#[ignore = "requires original auction budget capture"]
fn matches_native_budget() {
    let data = std::fs::read(crate::fixtures::path("NATIVE_AUCTION_BUDGET")).unwrap();
    assert_eq!(&data[..8], b"MTAOBD01");
    assert_eq!(word(&data, 8), 0x037f);
    let count = word(&data, 12);
    let mut data = &data[16..];
    for case in 0..count {
        let mut player = data[..0x1e50].to_vec();
        let auction = &data[0x1e50..0x1ed0];
        let expected = &data[0x1ed0..0x3d20];
        let returned = word(data, 0x3d20);
        let mut runtime = crate::player_manager::Player {
            reference: 0x10010000,
            bytes: player,
            auxiliaries: vec![],
        };
        let actual = budget(&mut runtime, auction.try_into().unwrap());
        player = runtime.bytes;
        assert_eq!(actual, returned, "case{case}");
        assert_eq!(player, expected, "case{case}");
        data = &data[0x3d24..];
    }
    assert!(data.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay_values::economy::{AUCTION_AI_CHOICE_THRESHOLDS, AUCTION_BID_INCREMENTS};

    fn blank_player(limit: f32) -> crate::player_manager::Player {
        let mut bytes = vec![0; 0x1e50];
        put(&mut bytes, 0x1dfc, limit.to_bits());
        crate::player_manager::Player {
            reference: 0,
            bytes,
            auxiliaries: Vec::new(),
        }
    }

    #[test]
    fn auction_budget_uses_gameplay_value_increments_and_thresholds() {
        let mut auction = [0; 128];
        put(&mut auction, 0x68, 1000);
        // Scripted path adds the smallest increment.
        let mut player = blank_player(0.0);
        player.bytes[0xcd0] = 1;
        put(&mut player.bytes, 0xcc4, 1);
        put(&mut player.bytes, 0xcc8, 1000 + AUCTION_BID_INCREMENTS[0]);
        assert_eq!(
            budget(&mut player, &auction),
            1000 + AUCTION_BID_INCREMENTS[0]
        );
        // Step 2 falls back through step 1 and step 0 as the limit tightens.
        for (limit, expected) in [
            (
                (1000 + AUCTION_BID_INCREMENTS[2]) as f32,
                1000 + AUCTION_BID_INCREMENTS[2],
            ),
            (
                (1000 + AUCTION_BID_INCREMENTS[1]) as f32,
                1000 + AUCTION_BID_INCREMENTS[1],
            ),
            (
                (1000 + AUCTION_BID_INCREMENTS[0]) as f32,
                1000 + AUCTION_BID_INCREMENTS[0],
            ),
            (1000.0, 0),
        ] {
            let mut player = blank_player(limit);
            put(&mut player.bytes, 0xb64, 1);
            assert_eq!(budget(&mut player, &auction), expected);
        }
        // RNG draw with mul=0, add=(choice << 16) hits each threshold directly.
        for (choice, inc) in [
            (AUCTION_AI_CHOICE_THRESHOLDS[0], AUCTION_BID_INCREMENTS[0]),
            (
                AUCTION_AI_CHOICE_THRESHOLDS[0] + 1,
                AUCTION_BID_INCREMENTS[1],
            ),
            (AUCTION_AI_CHOICE_THRESHOLDS[1], AUCTION_BID_INCREMENTS[1]),
            (
                AUCTION_AI_CHOICE_THRESHOLDS[1] + 1,
                AUCTION_BID_INCREMENTS[2],
            ),
        ] {
            let mut player = blank_player(10_000.0);
            put(&mut player.bytes, 0x22c, choice << 16);
            assert_eq!(budget(&mut player, &auction), 1000 + inc, "choice {choice}");
        }
    }
}

//! Original479150 affordability and479c60 final signed budget adjustment.
use crate::{
    ai_profiles,
    game_data::ai::VALUATION_LIMITS,
    pe::PeImage,
    player_manager::{Player, put, word},
    x87::Sum,
};
///479150 preserves the f32 conversion of the integer resource requirement,
///then updates the retained valuation classification only on its state2 path.
pub fn affordability(
    player: &mut Player,
    base: f32,
    resource: i32,
    image: &PeImage<'_>,
) -> Result<Sum, String> {
    let mut factor = Sum::from_f32(ai_profiles::factor(
        image,
        0x47ce90,
        word(&player.bytes, 0x150),
    )?)?;
    let required = Sum::from_i32(resource).to_f32();
    let cash = f32::from_bits(word(&player.bytes, 4));
    if cash > required {
        factor.mul_f32(base)?;
        return Ok(factor);
    }
    if word(&player.bytes, 0x1e30) != 2 {
        return Sum::from_f32(base).map_err(Into::into);
    }
    let mut deficit = Sum::from_f32(required)?;
    deficit.add(Sum::from_f32(cash)?.negated());
    let limits = image.item(VALUATION_LIMITS)?;
    let weights = crate::gameplay_values::ai_weights::AUCTION_VALUATION;
    let reduction = deficit
        .ftol_low_word()
        .min(weights.affordability_deficit_cap)
        .wrapping_mul(100)
        / weights.affordability_deficit_divisor;
    let mut reduction = Sum::from_i32(reduction);
    reduction.mul_f32(base)?;
    reduction.mul_f32(limits.reduction_percent)?;
    let mut result = Sum::from_f32(base)?;
    result.add(Sum::from_i32(reduction.ftol_low_word()).negated());
    put(
        &mut player.bytes,
        0x1e30,
        if result.compare(Sum::from_f32(limits.reduced_floor)?).is_gt() {
            3
        } else {
            u32::MAX
        },
    );
    Ok(result)
}
///479c60. `loan_active` is original4727b0's retained player status byte query.
pub fn final_budget(
    player: &Player,
    group_limit: i32,
    delta: i32,
    loan_active: bool,
    image: &PeImage<'_>,
) -> Result<i32, String> {
    let state = word(&player.bytes, 0x1e30);
    let adjustment = ai_profiles::adjustment(word(&player.bytes, 0x150));
    if group_limit < delta {
        return Ok(group_limit);
    }
    let weights = crate::gameplay_values::ai_weights::AUCTION_VALUATION;
    let extra = group_limit
        .wrapping_sub(delta)
        .min(weights.final_budget_extra_base.wrapping_sub(adjustment));
    if loan_active || state > 2 {
        return Ok(delta);
    }
    let limits = image.item(VALUATION_LIMITS)?;
    let mut weight = Sum::from_i32(weights.final_budget_weight_base.wrapping_sub(adjustment));
    weight.mul_f32(limits.budget_weight)?;
    if state == 1 {
        weight.mul_f32(limits.first_state_scale)?;
    } else if state == 2 {
        weight.mul_f32(limits.second_state_scale)?;
    }
    let stored = Sum::from_i32(delta).to_f32();
    let mut result = Sum::from_i32(extra);
    result.mul(weight);
    result.add_f32(stored)?;
    let result = result.ftol_low_word();
    let mut cap = Sum::from_f32(stored)?;
    cap.mul_f32(limits.budget_cap_scale)?;
    Ok(if Sum::from_i32(result).compare(cap).is_gt() {
        cap.ftol_low_word()
    } else {
        result
    })
}
#[test]
#[ignore = "requires original auction valuation limits capture and executable"]
fn matches_native_limits() {
    fn take<'a>(data: &mut &'a [u8], n: usize) -> &'a [u8] {
        let (a, b) = data.split_at(n);
        *data = b;
        a
    }
    let bytes = std::fs::read(crate::fixtures::path("NATIVE_AUCTION_VALUATION_LIMITS")).unwrap();
    let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&exe).unwrap();
    let mut data = &bytes[..];
    assert_eq!(take(&mut data, 8), b"MTAVLIM1");
    assert_eq!(word(take(&mut data, 4), 0), 0x37f);
    let count = word(take(&mut data, 4), 0);
    for case in 0..count {
        let base = f32::from_bits(word(take(&mut data, 4), 0));
        let resource = word(take(&mut data, 4), 0) as i32;
        let group = word(take(&mut data, 4), 0) as i32;
        let delta = word(take(&mut data, 4), 0) as i32;
        let loan = word(take(&mut data, 4), 0) != 0;
        let before = take(&mut data, 0x1e50);
        let mut player = Player {
            reference: 0x10010000,
            bytes: before.to_vec(),
            auxiliaries: vec![],
        };
        let result = affordability(&mut player, base, resource, &image).unwrap();
        assert_eq!(
            &player.bytes[..],
            take(&mut data, 0x1e50),
            "case {case} affordability player"
        );
        assert_eq!(
            result.to_f32().to_bits(),
            word(take(&mut data, 4), 0),
            "case {case} affordability result"
        );
        player.bytes.copy_from_slice(before);
        let result = final_budget(&player, group, delta, loan, &image).unwrap();
        assert_eq!(
            &player.bytes[..],
            take(&mut data, 0x1e50),
            "case {case} final player"
        );
        assert_eq!(
            result as u32,
            word(take(&mut data, 4), 0),
            "case {case} final result"
        );
    }
    assert!(data.is_empty());
}

#[test]
fn auction_valuation_limits_use_gameplay_value_weights() {
    use crate::gameplay_values::ai_weights::AUCTION_VALUATION as W;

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
            VALUATION_LIMITS,
            crate::game_data::SourceId(0),
            0,
            vec![],
            vec![],
        )
        .unwrap();
    builder
        .insert(
            VALUATION_LIMITS,
            crate::game_data::ai::ValuationLimits {
                reduction_percent: 0.01,
                reduced_floor: 1.0,
                budget_weight: 0.001,
                first_state_scale: 0.5,
                second_state_scale: 0.25,
                budget_cap_scale: 20.0,
                final_percent: 0.01,
            },
            false,
        )
        .unwrap();
    let data = builder.finish().unwrap();
    let image = PeImage::with_game_data(&bytes, &data).unwrap();

    // Character 8 has adjustment = 1000 => weight_base - adj == 0, extra cap = extra_base - adj.
    // Character 3 has adjustment = -1000 => weight_base - adj == 2000 => weight = 2.0 (state 0).
    let mut player = Player {
        reference: 1,
        bytes: vec![0; 0x1e50],
        auxiliaries: vec![],
    };
    put(&mut player.bytes, 0x150, 3);
    put(&mut player.bytes, 0x1e30, 0);
    let adj = ai_profiles::adjustment(3);
    let expected_extra = W.final_budget_extra_base - adj;
    let weight = (W.final_budget_weight_base - adj) as f32 * 0.001;
    let got = final_budget(&player, 20_000, 1000, false, &image).unwrap();
    let expected = 1000 + (expected_extra as f32 * weight) as i32;
    assert_eq!(got, expected);
}

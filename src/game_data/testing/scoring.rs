//! Valuation and candidate inputs of authored legacy-layout fixtures: each
//! test writes the fields it needs at the legacy positions.
use crate::{game_data::ai::*, pe::PeImage};

type Result<T> = std::result::Result<T, String>;

fn floats<const N: usize>(image: &PeImage<'_>, at: [u32; N]) -> Result<[f32; N]> {
    let mut values = [0.; N];
    for (value, at) in values.iter_mut().zip(at) {
        *value = image.f32_at(at)?;
    }
    Ok(values)
}

pub(super) fn classes(image: &PeImage<'_>) -> Result<ValuationClasses> {
    let [fallback, last_class] = floats(image, [0x525040, 0x525ce0])?;
    let mut by_class = [[fallback; 3]; 10];
    for (class, size, at) in [
        (0, 4, 0x525248),
        (1, 2, 0x52505c),
        (1, 3, 0x52505c),
        (1, 4, 0x525058),
        (2, 2, 0x52506c),
        (2, 3, 0x52506c),
        (2, 4, 0x5251dc),
        (3, 3, 0x525248),
        (3, 4, 0x525078),
        (4, 2, 0x5250a0),
        (4, 3, 0x5250a0),
        (4, 4, 0x525248),
        (6, 2, 0x5250a4),
        (6, 3, 0x5250a4),
        (6, 4, 0x5250c0),
        (7, 4, 0x525094),
        (8, 2, 0x525ce8),
        (8, 3, 0x525ce8),
        (8, 4, 0x525ce4),
        (9, 2, 0x525ce8),
        (9, 3, 0x525ce8),
        (9, 4, 0x525ce8),
    ] {
        by_class[class][size - 2] = image.f32_at(at)?;
    }
    Ok(ValuationClasses {
        by_class,
        last_class,
        fallback,
    })
}

pub(super) fn limits(image: &PeImage<'_>) -> Result<ValuationLimits> {
    let [
        percent,
        reduced_floor,
        budget_weight,
        first_state_scale,
        second_state_scale,
        budget_cap_scale,
    ] = floats(
        image,
        [0x5250e0, 0x525040, 0x525c94, 0x52502c, 0x525cdc, 0x525cd8],
    )?;
    Ok(ValuationLimits {
        reduction_percent: percent,
        reduced_floor,
        budget_weight,
        first_state_scale,
        second_state_scale,
        budget_cap_scale,
        final_percent: percent,
    })
}

pub(super) fn scores(image: &PeImage<'_>) -> Result<ValuationScores> {
    let [percent, floor, whole] = floats(image, [0x5250e0, 0x525040, 0x525058])?;
    Ok(ValuationScores {
        investment_minimum: floats(image, [0x525ca8, 0x525178, 0x525cc8])?,
        investment_scales: floats(image, [0x525058, 0x525cc4, 0x525078, 0x5250e0])?,
        history_floor: floor,
        history_ratio_scale: whole,
        history_score_scale: image.f32_at(0x52524c)?,
        ownership_area_scales: floats(image, [0x525058, 0x525cd0, 0x525094, 0x5250e0])?,
        ownership_rank_offset: image.f32_at(0x525034)?,
        ownership_rank_rounding: f64::from_le_bytes(
            image
                .at(0x5251b8, 8)?
                .try_into()
                .map_err(|_| "test double width")?,
        ),
        ownership_cost_scale: image.f32_at(0x525ccc)?,
        ownership_cost_offset: image.f32_at(0x525034)?,
        liquidity_cap: image.f32_at(0x525cb4)?,
        liquidity_ratio_scale: whole,
        liquidity_cash_scale: image.f32_at(0x525cd4)?,
        liquidity_gain_percent: percent,
        liquidity_shortage_percent: percent,
        lease_urgency: floats(image, [0x52506c, 0x525078, 0x525064, 0x5250a0])?,
        lease_percent: percent,
        poll_scale: image.f32_at(0x525b3c)?,
    })
}

pub(super) fn targets(image: &PeImage<'_>) -> Result<TargetParameters> {
    let table = |last: u32| -> Result<[u32; 4]> {
        let mut ids = [0; 4];
        for (index, id) in ids.iter_mut().enumerate() {
            let bytes = image.at(last - index as u32 * 4, 4)?;
            *id = u32::from_le_bytes(bytes.try_into().map_err(|_| "test word width")?);
        }
        Ok(ids)
    };
    let [percent, floor] = floats(image, [0x5250e0, 0x525040])?;
    Ok(TargetParameters {
        shortfall_base: image.f32_at(0x525bb0)?,
        income_percent: percent,
        income_floor: floor,
        surplus_bias: image.f32_at(0x525ca0)?,
        cutoff_scale: image.f32_at(0x525044)?,
        history_start: floor,
        utility_percent: image.f32_at(0x525048)?,
        utility_categories: [table(0x541eb8)?, table(0x541ec8)?],
    })
}

pub(super) fn candidates(image: &PeImage<'_>) -> Result<CandidateParameters> {
    let [percent, floor, whole, one] = floats(image, [0x5250e0, 0x525040, 0x525058, 0x525034])?;
    let [bias, build_threshold] = floats(image, [0x525ca0, 0x52506c])?;
    let mut counts_by_day = [false; 31];
    let mut counts_by_night = [false; 31];
    for (id, (day, night)) in counts_by_day
        .iter_mut()
        .zip(&mut counts_by_night)
        .enumerate()
    {
        *day = image.at(0x4739a4 + id as u32, 1)?[0] == 0;
        *night = image.at(0x4739cc + id as u32, 1)?[0] != 0;
    }
    Ok(CandidateParameters {
        acquisition_bias: bias,
        acquisition_percent: percent,
        acquisition_whole: whole,
        acquisition_margin: image.f32_at(0x525178)?,
        acquisition_threshold_percent: percent,
        housing_ratio_scale: whole,
        housing_chance_scale: image.f32_at(0x525c94)?,
        housing_threshold_scale: build_threshold,
        housing_threshold_percent: percent,
        housing_threshold_offset: image.f32_at(0x525064)?,
        housing_cash_floor: bias,
        rank_divisor_offset: one,
        rank_multiplier: image.f32_at(0x52516c)?,
        rank_position_offset: one,
        rank_limit_percent: percent,
        fill_start: floor,
        fill_resident_weight: one,
        fill_ratio_scale: whole,
        fill_percent_scale: image.f32_at(0x525048)?,
        fill_prestige_limit: image.f32_at(0x525cb0)?,
        build_gate_scale: whole,
        build_gate_threshold: build_threshold,
        buy_gate_scale: whole,
        buy_gate_threshold: image.f32_at(0x525248)?,
        counts_by_day,
        counts_by_night,
        unnamed_commodity_active: image.at(0x53be8c, 1)?[0] != 0,
        coverage_scale: whole,
    })
}

pub(super) fn templates(image: &PeImage<'_>) -> Result<StrategyTemplates> {
    let mut rows = [[0; 788]; 7];
    for (stage, row) in rows.iter_mut().enumerate() {
        row.copy_from_slice(image.at(0x53db40 + stage as u32 * 788, 788)?);
    }
    Ok(StrategyTemplates { rows })
}

//! Computer-player scoring, liquidation, auction valuation, and resident
//! choice tuning weights, thresholds, caps, and floors.

/// Weights, caps, and thresholds for computer-player liquidation scoring.
#[derive(Clone, Copy, Debug)]
pub struct LiquidationWeights {
    /// Base score when an asset's value covers the cash deficit.
    pub surplus_base: i32,
    /// Maximum penalty subtracted for excess value above the cash deficit.
    pub surplus_excess_cap: i32,
    /// Base score when an asset's value falls short of the cash deficit.
    pub shortfall_base: i32,
    /// Maximum penalty subtracted for the remaining cash shortfall.
    pub shortfall_penalty_cap: i32,
    /// Symmetric bound applied to recent income before subtracting it.
    pub income_clamp: i32,
    /// Upper cap on the housing-mode liquidation bonus.
    pub house_value_cap: i32,
    /// Exclusive upper bound on trouble hours that suppresses block liquidation.
    pub trouble_hours_limit: i32,
    /// Property count threshold below which total rent is added instead of a penalty.
    pub property_rent_threshold: i32,
    /// Multiplier applied to the negated property count in liquidation penalty modes.
    pub property_penalty_scale: i32,
    /// Owned-business count below which a low-portfolio penalty applies.
    pub low_count_threshold: u16,
    /// Per-business step in the low-portfolio penalty formula.
    pub low_count_step: i32,
    /// Constant offset subtracted in the low-portfolio penalty formula.
    pub low_count_offset: i32,
    /// Weight per owned business of the same kind when multiple exist.
    pub owned_kind_weight: i32,
}

/// Default liquidation scoring parameters.
pub const LIQUIDATION: LiquidationWeights = LiquidationWeights {
    surplus_base: 700,
    surplus_excess_cap: 500,
    shortfall_base: 200,
    shortfall_penalty_cap: 200,
    income_clamp: 800,
    house_value_cap: 200,
    trouble_hours_limit: 8,
    property_rent_threshold: 10,
    property_penalty_scale: 2,
    low_count_threshold: 6,
    low_count_step: 10,
    low_count_offset: 60,
    owned_kind_weight: 10,
};

/// Weights and thresholds for developed-property target scoring and filtering.
#[derive(Clone, Copy, Debug)]
pub struct DevelopedTargetWeights {
    /// Opening hour cutoff separating daytime businesses from evening ones.
    pub day_open_hour_cutoff: u8,
    /// Constant demand bias added to catalog priority minus owned count.
    pub demand_offset: i32,
    /// Multiplier for an uncontested business kind on the target block.
    pub empty_slot_weight: i32,
    /// Multiplier when a single city-owned competitor operates that kind.
    pub city_competitor_weight: i32,
    /// Multiplier when a single rival player operates that kind.
    pub rival_competitor_weight: i32,
    /// Flat bonus when the player already owns the target block.
    pub owned_block_bonus: i32,
    /// Bonus per owned block in the same district group.
    pub group_peer_bonus: i32,
    /// Multiplier for businesses matching the active day/night window.
    pub matching_time_weight: i32,
    /// Overall scale applied to the combined time-class business score.
    pub time_class_scale: i32,
    /// Weight per player-owned business on the block during candidate filling.
    pub fill_business_weight: i32,
    /// Weight per unit of owned ground area during candidate filling.
    pub fill_area_weight: i32,
    /// Bonus for owning the block (and penalty if another player owns it) during filling.
    pub fill_ownership_delta: i32,
    /// Weight per owned block in the same district group during filling.
    pub fill_group_weight: i32,
}

/// Default developed-property target scoring parameters.
pub const DEVELOPED_TARGETS: DevelopedTargetWeights = DevelopedTargetWeights {
    day_open_hour_cutoff: 18,
    demand_offset: 10,
    empty_slot_weight: 10,
    city_competitor_weight: 5,
    rival_competitor_weight: 3,
    owned_block_bonus: 250,
    group_peer_bonus: 50,
    matching_time_weight: 6,
    time_class_scale: 25,
    fill_business_weight: 10,
    fill_area_weight: 10,
    fill_ownership_delta: 20,
    fill_group_weight: 10,
};

/// Weights, thresholds, and caps for computer-player strategic stage scoring.
#[derive(Clone, Copy, Debug)]
pub struct StrategicScoringWeights {
    /// Bonus per district group where the player is one block short of a monopoly.
    pub near_monopoly_bonus: i32,
    /// Bonus per utility/transport district group with partial ownership.
    pub partial_utility_group_bonus: i32,
    /// Maximum buildable block area baseline from which occupied area is subtracted.
    pub max_buildable_area: i32,
    /// Bonus for an owned district group with no landscaping yet.
    pub zero_landscape_bonus: i32,
    /// Bonus for an owned district group with one landscape feature.
    pub one_landscape_bonus: i32,
    /// Cash threshold above which a landless player scores an expansion bonus.
    pub landless_cash_threshold: i32,
    /// Cash divisor converting excess cash above threshold into score points.
    pub landless_cash_divisor: i32,
    /// Base expansion bonus when a landless player exceeds the cash threshold.
    pub landless_cash_base_bonus: i32,
    /// Bonus per active rival holding more businesses than the current player.
    pub rival_ahead_bonus: i32,
    /// Score step per unit of rounded income pressure.
    pub income_weight_step: i32,
    /// Upper cap on the income-pressure score contribution.
    pub income_weight_cap: i32,
    /// Initial stage-2 bias applied on the first game day.
    pub first_day_stage2_bias: i32,
    /// Initial stage-1 bias applied on the first game day.
    pub first_day_stage1_bias: i32,
    /// Extra stage-1 weight added in mode 6.
    pub mode6_stage1_bonus: i32,
}

/// Default strategic stage scoring parameters.
pub const STRATEGIC_SCORING: StrategicScoringWeights = StrategicScoringWeights {
    near_monopoly_bonus: 100,
    partial_utility_group_bonus: 60,
    max_buildable_area: 49,
    zero_landscape_bonus: 200,
    one_landscape_bonus: 100,
    landless_cash_threshold: 2000,
    landless_cash_divisor: 1000,
    landless_cash_base_bonus: 50,
    rival_ahead_bonus: 40,
    income_weight_step: 50,
    income_weight_cap: 300,
    first_day_stage2_bias: -50,
    first_day_stage1_bias: 30,
    mode6_stage1_bonus: 100,
};

/// Weights, margins, and caps for computer-player auction valuation stages.
#[derive(Clone, Copy, Debug)]
pub struct AuctionValuationWeights {
    /// Extra cash margin added to character adjustment when contesting a loaned rival.
    pub contest_loan_cash_margin: i32,
    /// Minimum cash margin above character adjustment for a strong position while loaned.
    pub strong_loan_cash_margin: i32,
    /// Minimum lead over the richest rival plus adjustment for a strong loaned position.
    pub strong_loan_rival_margin: i32,
    /// Maximum deficit considered when reducing an unaffordable bid score.
    pub affordability_deficit_cap: i32,
    /// Divisor normalizing the affordability deficit into a percentage.
    pub affordability_deficit_divisor: i32,
    /// Base ceiling before character adjustment for extra budget headroom.
    pub final_budget_extra_base: i32,
    /// Base numerator before character adjustment for the extra-budget weight.
    pub final_budget_weight_base: i32,
    /// Horizon hours from which remaining loan hours are subtracted for loan penalties.
    pub loan_penalty_horizon: i32,
    /// Cash equivalent added per owned business when comparing block cash strength.
    pub business_cash_equivalent: i32,
    /// Owned area threshold below which a block is treated as small for investment scoring.
    pub small_owned_area_threshold: i32,
    /// Horizon hours used to compute loan-driven ownership reserve reductions.
    pub ownership_loan_horizon: i32,
    /// Hourly scale for loan-driven ownership reserve reductions.
    pub ownership_loan_hourly_scale: i32,
    /// Multiplier for negative net ownership during affordability shortfalls.
    pub ownership_deficit_scale: i32,
    /// Floor for the negative ownership affordability penalty.
    pub ownership_deficit_floor: i32,
    /// Penalty when the player owns no businesses on the block and is not the cash leader.
    pub unowned_weaker_cash_penalty: i32,
    /// Multiplier applied to half the category value when investment meets or exceeds it.
    pub desired_budget_half_scale: i32,
    /// Multiplier applied to current investment when it is below half the category value.
    pub desired_budget_investment_scale: i32,
    /// Maximum prestige tier clamped from the category's floating rating.
    pub prestige_tier_cap: i32,
    /// Base score before subtracting the distance from the character's preferred tier.
    pub prestige_match_base: i32,
    /// Maximum cash shortage considered in the liquidity penalty ratio.
    pub liquidity_shortage_cap: i32,
    /// Divisor normalizing the liquidity shortage into a penalty percentage.
    pub liquidity_shortage_divisor: i32,
    /// Initial sentinel value for finding the shortest lease in a district group.
    pub lease_shortest_sentinel: i32,
    /// Exclusive upper bound on remaining lease time that triggers an urgency deduction.
    pub lease_urgency_cutoff: i32,
}

/// Default auction valuation parameters.
pub const AUCTION_VALUATION: AuctionValuationWeights = AuctionValuationWeights {
    contest_loan_cash_margin: 1000,
    strong_loan_cash_margin: 2000,
    strong_loan_rival_margin: 1000,
    affordability_deficit_cap: 1000,
    affordability_deficit_divisor: 1000,
    final_budget_extra_base: 5000,
    final_budget_weight_base: 1000,
    loan_penalty_horizon: 50,
    business_cash_equivalent: 100,
    small_owned_area_threshold: 24,
    ownership_loan_horizon: 28,
    ownership_loan_hourly_scale: 100,
    ownership_deficit_scale: 10,
    ownership_deficit_floor: -60,
    unowned_weaker_cash_penalty: -40,
    desired_budget_half_scale: 4,
    desired_budget_investment_scale: 8,
    prestige_tier_cap: 5,
    prestige_match_base: 2,
    liquidity_shortage_cap: 4000,
    liquidity_shortage_divisor: 6000,
    lease_shortest_sentinel: 120,
    lease_urgency_cutoff: 5,
};

/// Tuning parameters for auction inbox retries and auction phase timeouts.
#[derive(Clone, Copy, Debug)]
pub struct AuctionOfferWeights {
    /// Minimum tick age added to the random auction history age roll.
    pub history_age_base: u32,
    /// Modulus for the retry probability roll (0..=100).
    pub retry_chance_modulus: u32,
    /// Modulus for the scripted retry bid count roll (0..=3).
    pub retry_count_modulus: u32,
    /// Span of the random retry premium factor roll.
    pub retry_factor_span: u32,
    /// Minimum value added to the retry premium factor roll.
    pub retry_factor_base: u32,
    /// Minimum bid increment required above the current high bid on retry.
    pub retry_min_bid_increment: i32,
    /// Tick threshold before closing an auction in phase 3.
    pub phase3_close_ticks: i32,
    /// Tick threshold before closing an auction in phase 4.
    pub phase4_close_ticks: i32,
}

/// Default auction inbox retry and progress timeout parameters.
pub const AUCTION_OFFERS: AuctionOfferWeights = AuctionOfferWeights {
    history_age_base: 20,
    retry_chance_modulus: 101,
    retry_count_modulus: 4,
    retry_factor_span: 31,
    retry_factor_base: 10,
    retry_min_bid_increment: 50,
    phase3_close_ticks: 150,
    phase4_close_ticks: 100,
};

/// Weights, caps, and sentinels for resident housing and purchase scoring.
#[derive(Clone, Copy, Debug)]
pub struct ResidentScoringWeights {
    /// Sentinel returned when no qualifying housing candidate is available.
    pub housing_empty_sentinel: i32,
    /// Multiplier applied to weighted district desirability in housing category scoring.
    pub housing_district_scale: f32,
    /// Bonus added when scoring the resident's current housing category or building.
    pub housing_current_bonus: i32,
    /// Cap on available capacity bonus when scoring a non-current housing category.
    pub housing_capacity_cap: i32,
    /// Ceiling from which relative rent percentage is subtracted in housing scoring.
    pub housing_rent_ceiling: i32,
    /// Floating-point form of the housing rent score ceiling used in fallback clamping.
    pub housing_rent_ceiling_f64: f64,
    /// Scale applied to (building attribute + 1) in both housing and purchase scoring.
    pub building_attribute_scale: i32,
    /// Base score from which scaled travel distance is subtracted in purchase scoring.
    pub purchase_distance_base: f64,
    /// Penalty per unit of travel distance in purchase category adjustment.
    pub purchase_distance_scale: f64,
    /// Multiplier converting spending-to-price ratio into value score points.
    pub purchase_value_ratio_scale: f64,
    /// Minimum scaled value ratio required for a purchase candidate to qualify.
    pub purchase_value_ratio_min: f64,
    /// Multiplier applied to the category factor in purchase candidate scoring.
    pub purchase_category_factor_scale: f64,
    /// Sentinel score returned when a purchase category has no qualifying candidates.
    pub purchase_category_empty_sentinel: f32,
}

/// Default resident housing and purchase scoring parameters.
pub const RESIDENT_SCORING: ResidentScoringWeights = ResidentScoringWeights {
    housing_empty_sentinel: -99_999_999,
    housing_district_scale: 40.0,
    housing_current_bonus: 50,
    housing_capacity_cap: 100,
    housing_rent_ceiling: 200,
    housing_rent_ceiling_f64: 200.0,
    building_attribute_scale: 33,
    purchase_distance_base: 100.0,
    purchase_distance_scale: 0.1,
    purchase_value_ratio_scale: 80.0,
    purchase_value_ratio_min: 80.0,
    purchase_category_factor_scale: 20.0,
    purchase_category_empty_sentinel: -100_000_000.0,
};

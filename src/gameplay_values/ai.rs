//! AI valuation, candidate scoring, controller, finance, construction, offer
//! and character profile parameters.
use crate::game_data::{
    ai::{
        CandidateParameters, NeighborParameters, OfferValuation, TargetParameters,
        ValuationClasses, ValuationLimits, ValuationScores,
    },
    ai_behaviour::{
        ConstructionChoice, ControllerParameters, FactorRow, FinanceParameters,
        MaintenanceParameters, OfferParameters, ProfileFactors,
    },
};

/// Prestige, property and rounding factors used when valuing AI offers.
pub const OFFER_VALUATION: OfferValuation = OfferValuation {
    prestige_scale: 0.5,
    prestige_offset: 1.0,
    property_scale: 375.0,
    value_scale: 0.02,
    rounding_offset: 0.5,
    integer_scale: 50.0,
};

/// Geometry padding and maximum category index for AI neighbor searches.
pub const NEIGHBOR_PARAMETERS: NeighborParameters = NeighborParameters {
    padding: 37.0,
    maximum_category: 51.0,
};

/// Base valuation scores by switch class and property group size (2, 3, 4).
pub const VALUATION_CLASSES: ValuationClasses = ValuationClasses {
    by_class: [
        [0.0, 0.0, 50.0],
        [80.0, 80.0, 100.0],
        [60.0, 60.0, 90.0],
        [0.0, 50.0, 40.0],
        [10.0, 10.0, 50.0],
        [0.0, 0.0, 0.0],
        [15.0, 15.0, 8.0],
        [0.0, 0.0, 30.0],
        [-40.0, -40.0, -20.0],
        [-40.0, -40.0, -40.0],
    ],
    last_class: -30.0,
    fallback: 0.0,
};

/// Affordability reduction, state weights and closing budget caps for valuation.
pub const VALUATION_LIMITS: ValuationLimits = ValuationLimits {
    reduction_percent: 0.01,
    reduced_floor: 0.0,
    budget_weight: 0.0005,
    first_state_scale: 0.5,
    second_state_scale: 0.3,
    budget_cap_scale: 3.3,
    final_percent: 0.01,
};

/// Investment, history, ownership, liquidity, lease and poll scoring weights.
pub const VALUATION_SCORES: ValuationScores = ValuationScores {
    investment_minimum: [250.0, 200.0, 700.0],
    investment_scales: [100.0, 0.00066666666, 40.0, 0.01],
    history_floor: 0.0,
    history_ratio_scale: 100.0,
    history_score_scale: 0.1,
    ownership_area_scales: [100.0, 0.020408163, 30.0, 0.01],
    ownership_rank_offset: 1.0,
    ownership_rank_rounding: 0.999,
    ownership_cost_scale: 0.005,
    ownership_cost_offset: 1.0,
    liquidity_cap: 2000.0,
    liquidity_ratio_scale: 100.0,
    liquidity_cash_scale: 0.0001,
    liquidity_gain_percent: 0.01,
    liquidity_shortage_percent: 0.01,
    lease_urgency: [60.0, 40.0, 20.0, 10.0],
    lease_percent: 0.01,
    poll_scale: 0.2,
};

/// Strategic income weights, target cutoffs and utility/transport category sets.
pub const TARGET_PARAMETERS: TargetParameters = TargetParameters {
    shortfall_base: 500.0,
    income_percent: 0.01,
    income_floor: 0.0,
    surplus_bias: 1000.0,
    cutoff_scale: 0.75,
    history_start: 0.0,
    utility_percent: 0.25,
    utility_categories: [[2, 35, 42, 39], [44, 43, 17, 4]],
};

/// Acquisition, housing, ranking, fill, gate and day/night commodity parameters.
pub const CANDIDATE_PARAMETERS: CandidateParameters = CandidateParameters {
    acquisition_bias: 1000.0,
    acquisition_percent: 0.01,
    acquisition_whole: 100.0,
    acquisition_margin: 200.0,
    acquisition_threshold_percent: 0.01,
    housing_ratio_scale: 100.0,
    housing_chance_scale: 0.0005,
    housing_threshold_scale: 60.0,
    housing_threshold_percent: 0.01,
    housing_threshold_offset: 20.0,
    housing_cash_floor: 1000.0,
    rank_divisor_offset: 1.0,
    rank_multiplier: 3.0,
    rank_position_offset: 1.0,
    rank_limit_percent: 0.01,
    fill_start: 0.0,
    fill_resident_weight: 1.0,
    fill_ratio_scale: 100.0,
    fill_percent_scale: 0.25,
    fill_prestige_limit: 3.9,
    build_gate_scale: 100.0,
    build_gate_threshold: 60.0,
    buy_gate_scale: 100.0,
    buy_gate_threshold: 50.0,
    counts_by_day: [
        true, true, true, true, true, false, true, false, true, false, true, true, true, true,
        true, true, true, true, true, true, true, true, false, true, true, false, false, false,
        false, true, true,
    ],
    counts_by_night: [
        false, false, false, false, false, true, false, true, false, true, false, false, false,
        false, false, false, false, false, false, false, false, false, true, false, false, true,
        true, true, true, false, false,
    ],
    unnamed_commodity_active: true,
    coverage_scale: 100.0,
};

/// Cash thresholds for clearing trouble, retiring a player, and holding cards.
pub const CONTROLLER_PARAMETERS: ControllerParameters = ControllerParameters {
    recovered_cash: 0.0,
    viable_cash: 100.0,
    card_cash: 800.0,
};

/// Hourly income projections, liquidation trim fraction and profit margin.
pub const FINANCE_PARAMETERS: FinanceParameters = FinanceParameters {
    liquidation_income_scale: 0.071428575,
    recovery_income_scale: 0.071428575,
    liquidation_trim: 0.8,
    performance_margin: 0.5,
};

/// Lot weight, failing-business sale chance and removed-business value factors.
pub const MAINTENANCE_PARAMETERS: MaintenanceParameters = MaintenanceParameters {
    portfolio_land_scale: 0.5,
    sale_chance_scale: 0.0005,
    removed_profit_factor: 0.5,
    removed_value_scale: 0.4,
};

/// Demand divisor, cash reserves, housing budget shares and size limit factors.
pub const CONSTRUCTION_CHOICE: ConstructionChoice = ConstructionChoice {
    demand_divisor: 2000.0,
    cash_reserve: 1000.0,
    demolition_margin: 100.0,
    housing_cash: 0.0,
    housing_budget_share: 0.1,
    housing_budget_floor: 1000.0,
    footprint_factors: [100.0, 0.0005, 7.0, 0.01],
    floor_factors: [100.0, 0.0005, 10.0, 0.01],
};

/// Cash gates, auction margin and speculative retry scales for AI offers.
pub const OFFER_PARAMETERS: OfferParameters = OfferParameters {
    auction_cash: 0.0,
    auction_margin: 200.0,
    retry_chance_scale: 0.05,
    retry_premium_scale: 0.01,
    takeover_cash: 0.0,
};

/// Per-character profile multipliers for the seven AI behaviour profile tables.
pub const PROFILE_FACTORS: ProfileFactors = ProfileFactors {
    rows: [
        FactorRow {
            fallback: 0.0,
            characters: [1.1, 1.3, 1.2, 1.0, 1.3, 1.1, 1.3, 1.2, 1.3, 1.1],
        },
        FactorRow {
            fallback: 0.0,
            characters: [0.8, 0.9, 1.5, 1.0, 1.5, 1.1, 1.5, 1.4, 1.3, 1.2],
        },
        FactorRow {
            fallback: 0.0,
            characters: [1.3, 1.2, 0.9, 1.0, 1.5, 1.4, 0.8, 0.9, 0.8, 1.5],
        },
        FactorRow {
            fallback: 0.0,
            characters: [0.8, 0.6, 0.4, 1.0, -0.3, 0.4, 0.4, 0.5, 0.6, 0.3],
        },
        FactorRow {
            fallback: 0.0,
            characters: [0.3, 0.9, 0.5, 0.7, 0.6, 0.5, 0.3, 0.8, 0.6, 0.4],
        },
        FactorRow {
            fallback: 0.0,
            characters: [0.8, 1.4, 1.2, 1.0, 1.0, 1.1, 1.5, 1.4, 1.1, 0.9],
        },
        FactorRow {
            fallback: 0.0,
            characters: [96.0, 90.0, 80.0, 82.0, 85.0, 95.0, 80.0, 88.0, 85.0, 90.0],
        },
    ],
};

// Computer-player character tables and building footprint area lookups.

/// Signed score adjustment per computer character used during candidate
/// valuation.
pub const CHARACTER_ADJUSTMENTS: [i32; 10] =
    [-650, 850, 450, -1000, 900, -400, 600, 250, 1000, -700];

/// Preferred quality or tier index per computer character used in candidate
/// and auction scoring.
pub const CHARACTER_PREFERRED_TIERS: [i32; 10] = [2, 3, 3, 5, 1, 3, 4, 2, 1, 4];

/// Loan multiplier per computer character for retained loan term queries.
pub const CHARACTER_LOAN_MULTIPLIERS: [i32; 10] = [30, 50, 70, 90, 100, 50, 30, 20, 70, 100];

/// Signed cash reserve adjustment per computer character in budget
/// calculations.
pub const CHARACTER_RESERVES: [i32; 10] = [1650, 150, 550, 2000, 100, 1400, 400, 750, 0, 1700];

/// Floor area for each footprint index (rows 0..5) and floor selector
/// (columns 0..10). Entries of -1 mark unsupported footprint/floor pairs.
pub const FOOTPRINT_FLOOR_AREAS: [[i32; 10]; 5] = [
    [1, 2, 3, 4, 4, -1, -1, -1, -1, -1],
    [2, 3, 4, 5, 4, 6, 8, -1, -1, -1],
    [4, 6, 9, -1, -1, -1, -1, -1, -1, -1],
    [6, 8, 10, 9, 12, 15, 16, -1, -1, -1],
    [8, 10, 12, 9, 12, 15, 18, 16, 20, 24],
];

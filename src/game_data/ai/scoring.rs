//! Scalars and tables the AI's property valuation and candidate scoring use.
//! Field names give each input's role; its value comes from the supplied game.
use crate::game_data::{GameItem, ItemKey};

macro_rules! item {
    ($(#[$doc:meta])* $type:ident, $key:ident, $name:literal, { $($field:ident: $ty:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $type { $(pub $field: $ty),* }
        impl GameItem for $type {}
        pub const $key: ItemKey<$type> = ItemKey::new("ai", $name, 1);
    };
}

item!(
    /// The starting base score for a switch class and property group size.
    ValuationClasses, VALUATION_CLASSES, "valuation_classes", {
        // Indexed by class, then group size two, three and four.
        by_class: [[f32; 3]; 10],
        // The last class scores the same at every size.
        last_class: f32,
        fallback: f32,
    }
);
item!(
    /// Affordability, the closing budget and the final product of a valuation.
    ValuationLimits, VALUATION_LIMITS, "valuation_limits", {
        reduction_percent: f32,
        reduced_floor: f32,
        budget_weight: f32,
        first_state_scale: f32,
        second_state_scale: f32,
        budget_cap_scale: f32,
        final_percent: f32,
    }
);
item!(
    /// The scoring stages between the base score and the closing budget.
    ValuationScores, VALUATION_SCORES, "valuation_scores", {
        // For group size two, three and any other, then the scales in order.
        investment_minimum: [f32; 3],
        investment_scales: [f32; 4],
        history_floor: f32,
        history_ratio_scale: f32,
        history_score_scale: f32,
        ownership_area_scales: [f32; 4],
        ownership_rank_offset: f32,
        ownership_rank_rounding: f64,
        ownership_cost_scale: f32,
        ownership_cost_offset: f32,
        liquidity_cap: f32,
        liquidity_ratio_scale: f32,
        liquidity_cash_scale: f32,
        liquidity_gain_percent: f32,
        liquidity_shortage_percent: f32,
        // For a shortest lease of one to four.
        lease_urgency: [f32; 4],
        lease_percent: f32,
        poll_scale: f32,
    }
);
item!(
    /// Strategic income weights, target cutoffs, history and utility totals.
    TargetParameters, TARGET_PARAMETERS, "target_parameters", {
        shortfall_base: f32,
        income_percent: f32,
        income_floor: f32,
        surplus_bias: f32,
        cutoff_scale: f32,
        history_start: f32,
        utility_percent: f32,
        // Category identities for utility totals, then transport totals.
        utility_categories: [[u32; 4]; 2],
    }
);
item!(
    /// Acquisition, business ranking and candidate list inputs.
    CandidateParameters, CANDIDATE_PARAMETERS, "candidate_parameters", {
        acquisition_bias: f32,
        acquisition_percent: f32,
        acquisition_whole: f32,
        acquisition_margin: f32,
        acquisition_threshold_percent: f32,
        housing_ratio_scale: f32,
        housing_chance_scale: f32,
        housing_threshold_scale: f32,
        housing_threshold_percent: f32,
        housing_threshold_offset: f32,
        housing_cash_floor: f32,
        rank_divisor_offset: f32,
        rank_multiplier: f32,
        rank_position_offset: f32,
        rank_limit_percent: f32,
        fill_start: f32,
        fill_resident_weight: f32,
        fill_ratio_scale: f32,
        fill_percent_scale: f32,
        fill_prestige_limit: f32,
        build_gate_scale: f32,
        build_gate_threshold: f32,
        buy_gate_scale: f32,
        buy_gate_threshold: f32,
        // Which of the first commodity rows count by day and by night.
        counts_by_day: [bool; 31],
        counts_by_night: [bool; 31],
        // The activity of a product slot that names no commodity.
        unnamed_commodity_active: bool,
        coverage_scale: f32,
    }
);

/// The player template copied for each strategy stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrategyTemplates {
    pub rows: [[u8; 788]; 7],
}
impl GameItem for StrategyTemplates {}
pub const STRATEGY_TEMPLATES: ItemKey<StrategyTemplates> =
    ItemKey::new("ai", "strategy_templates", 1);

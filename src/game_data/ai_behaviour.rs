//! Constants and tables behind AI decisions outside valuation and candidate
//! scoring. Each item holds the inputs of one behaviour.
use super::{GameItem, ItemKey};

macro_rules! item {
    ($type:ident, $key:ident, $name:literal, {$($(#[$doc:meta])* $field:ident: $ty:ty),* $(,)?}) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct $type { $($(#[$doc])* pub $field: $ty),* }
        impl GameItem for $type {}
        pub const $key: ItemKey<$type> = ItemKey::new("ai", $name, 1);
    };
}

item!(ControllerParameters, CONTROLLER_PARAMETERS, "controller_parameters", {
    /// 466ca0 clears the in-trouble flag once cash reaches this.
    recovered_cash: f32,
    /// 47b8f0 retires a player left below this with nothing owned.
    viable_cash: f32,
    /// 46f020 holds a card back while a flagged player has less cash.
    card_cash: f32,
});

item!(FinanceParameters, FINANCE_PARAMETERS, "finance_parameters", {
    /// 471320's weight for each owned railroad or utility.
    utility_share: f32,
    /// 47b950's projection of hourly income.
    liquidation_income_scale: f32,
    /// 47bed0's projection of hourly income.
    recovery_income_scale: f32,
    /// 474f40 drops targets scoring below this fraction of the best.
    liquidation_trim: f32,
    /// 472420's profit margin as a fraction of cost.
    performance_margin: f32,
});

item!(MaintenanceParameters, MAINTENANCE_PARAMETERS, "maintenance_parameters", {
    /// 4754b0's weight for an owned lot.
    portfolio_land_scale: f32,
    /// 467c30's chance of selling a failing business.
    sale_chance_scale: f32,
    /// 4643e0's weight for a removed business's balance.
    removed_profit_factor: f64,
    removed_value_scale: f32,
});

item!(ConstructionChoice, CONSTRUCTION_CHOICE, "construction_choice", {
    /// 476ee0's residents-per-player divisor.
    demand_divisor: f32,
    /// 476b30 keeps this much cash back from an early building.
    cash_reserve: f32,
    /// 4687e0 requires this much cash beyond a demolition quote.
    demolition_margin: f32,
    /// 468920's minimum cash before building housing.
    housing_cash: f32,
    /// 468920's extra budget as a share of cash.
    housing_budget_share: f32,
    /// 468920's lowest budget above cash.
    housing_budget_floor: f32,
    /// 474080's factors for the housing footprint limit, in order.
    footprint_factors: [f32; 4],
    /// 474100's factors for the housing floor limit, in order.
    floor_factors: [f32; 4],
});

item!(OfferParameters, OFFER_PARAMETERS, "offer_parameters", {
    /// 4779b0: a flagged player joins an auction only with more cash.
    auction_cash: f32,
    /// 4779b0 adds this to a category value before comparing the budget.
    auction_margin: f32,
    /// 477db0's chance of a speculative retry per unit of reserve.
    retry_chance_scale: f32,
    /// 477db0's speculative premium per drawn point.
    retry_premium_scale: f32,
    /// The scale 4779b0's auction evaluation receives.
    evaluation_scale: f32,
    /// 468fc0 buys out tenants only with at least this much cash.
    takeover_cash: f32,
});

/// The profile routines that return one constant per character. Each is named
/// after the retail routine it reproduces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileFactor {
    F47ce90,
    F47cf00,
    F47cf90,
    F47d010,
    F47d090,
    F47d1d0,
    F47d360,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FactorRow {
    /// Returned for a character outside the table.
    pub fallback: f32,
    pub characters: [f32; 10],
}
item!(ProfileFactors, PROFILE_FACTORS, "profile_factors", {
    /// In `ProfileFactor` order.
    rows: [FactorRow; 7],
});
impl ProfileFactors {
    pub fn factor(&self, routine: ProfileFactor, character: u32) -> f32 {
        let row = &self.rows[routine as usize];
        row.characters
            .get(character as usize)
            .copied()
            .unwrap_or(row.fallback)
    }
}

/// Strategy scripts 467220 and the retirement paths start by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrategyScript {
    /// Timetable mode 5, and every retirement to idleness.
    Idle,
    /// Timetable mode 3.
    ModeThree,
    /// Timetable mode 4.
    ModeFour,
}
item!(StrategyScripts, STRATEGY_SCRIPTS, "strategy_scripts", {
    names: [String; 3],
});
impl StrategyScripts {
    pub fn name(&self, script: StrategyScript) -> &str {
        &self.names[script as usize]
    }
}

/// One retained strategy or action record as 47b240 copies it into a player.
pub type PlanRecord = [u8; 264];

item!(PlanRecords, PLAN_RECORDS, "plan_records", {
    /// Strategy records for selectors -1 through 9.
    strategies: [PlanRecord; 11],
    /// Action records for actions -1 through 9.
    actions: [PlanRecord; 11],
});
impl PlanRecords {
    fn row(rows: &[PlanRecord; 11], selector: u32) -> Option<&PlanRecord> {
        rows.get(selector.wrapping_add(1) as usize)
    }
    pub fn strategy(&self, selector: u32) -> Option<&PlanRecord> {
        Self::row(&self.strategies, selector)
    }
    pub fn action(&self, action: u32) -> Option<&PlanRecord> {
        Self::row(&self.actions, action)
    }
}

item!(UtilityProperties, UTILITY_PROPERTIES, "utility_properties", {
    /// Categories of the four railroads and four utilities, in 471320's
    /// traversal order.
    railroads: [u32; 4],
    utilities: [u32; 4],
});

/// The one item `key` from the image's retained store.
pub fn get<'a, T: GameItem>(
    image: &'a crate::pe::PeImage<'_>,
    key: ItemKey<T>,
) -> Result<&'a T, String> {
    image
        .game_data()?
        .get(key)
        .map_err(|error| error.to_string())
}

/// Whether every item here that controller decisions need was extracted.
pub fn available(data: &super::GameDataStore) -> bool {
    data.get(CONTROLLER_PARAMETERS).is_ok()
        && data.get(FINANCE_PARAMETERS).is_ok()
        && data.get(MAINTENANCE_PARAMETERS).is_ok()
        && data.get(CONSTRUCTION_CHOICE).is_ok()
        && data.get(OFFER_PARAMETERS).is_ok()
        && data.get(PROFILE_FACTORS).is_ok()
        && data.get(STRATEGY_SCRIPTS).is_ok()
        && data.get(PLAN_RECORDS).is_ok()
        && data.get(UTILITY_PROPERTIES).is_ok()
        && data.get(super::player::AI_RESET_TEMPLATES).is_ok()
}

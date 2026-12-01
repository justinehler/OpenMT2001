//! Event card targeting, effect, amount and portrait parameters.
use crate::game_data::cards::{
    CardAmounts, CategorySelection, EffectParameters, NoticePortraits, SelectionParameters,
};

/// Multiplier applied to signed card amounts.
pub const AMOUNTS: CardAmounts = CardAmounts { scale: 1.0 };

/// Thresholds and weighting factors used when choosing targets for event cards.
pub const SELECTION_PARAMETERS: SelectionParameters = SelectionParameters {
    external_threshold: 300.0,
    owned_threshold: 200.0,
    category_threshold: 500.0,
    monopoly_floor: 250.0,
    monopoly_retention: 0.8,
    ownership_discount: 0.5,
};

/// Whether each of the 52 world categories is blocked from event card targeting.
pub const CATEGORY_SELECTION: CategorySelection = CategorySelection {
    blocked: [
        false, false, true, true, true, true, false, true, false, false, true, false, false, false,
        true, false, false, true, true, true, false, false, true, false, false, false, false,
        false, true, false, false, true, false, false, false, true, false, false, false, true,
        true, true, true, true, true, true, true, true, true, true, true, true,
    ],
};

/// Cash search bounds, buyout multiplier, and transport/utility category lists
/// used by money and takeover cards.
pub const EFFECT_PARAMETERS: EffectParameters = EffectParameters {
    lowest_cash_start: 100000000.0,
    highest_cash_start: -100000000.0,
    buyout_factor: 0.5,
    transport_categories: [44, 43, 17, 4],
    utility_categories: [2, 35, 42, 39],
};

/// Portrait texture identifiers for each of the ten characters on notice dialogs.
pub const NOTICE_PORTRAITS: NoticePortraits = NoticePortraits {
    textures: [272, 264, 267, 263, 271, 266, 269, 270, 268, 265],
};

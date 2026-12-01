//! Economy, construction, valuation, demolition and business report parameters.
use crate::game_data::economy::{
    BusinessConversion, BusinessInitialization, BusinessValuation, ConstructionAllowance,
    ConstructionParameters, DemolitionParameters, PlacementParameters, PropertyRelease,
    PropertyVolume, ReportGraphParameters,
};

/// Scaling and quality factors applied when quoting construction and rent.
pub const CONSTRUCTION_PARAMETERS: ConstructionParameters = ConstructionParameters {
    volume_scale: 0.6,
    volume_bias: 0.8,
    category_scale: 0.5,
    category_bias: 1.0,
    quality: [1.0, 1.2, 1.5],
    rent_unit: 1.0,
};

/// Grid placement offset and scaling factors for city buildings.
pub const PLACEMENT_PARAMETERS: PlacementParameters = PlacementParameters {
    origin_shift: 35.0,
    grid_scale: 10.0,
    midpoint_scale: 0.5,
};

/// Rent multipliers and price rounding factors used when starting a business.
pub const BUSINESS_INITIALIZATION: BusinessInitialization = BusinessInitialization {
    rent_multiplier: 6.0,
    special_rent_multiplier: 12.0,
    price_bias: 0.09,
    price_scale: 10.0,
    price_inverse_scale: 0.1,
};

/// Scale turning script percentage values into unit fractions.
pub const BUSINESS_CONVERSION: BusinessConversion = BusinessConversion {
    percentage_scale: 0.01,
};

/// Starting building allowance and construction discount factor.
pub const CONSTRUCTION_ALLOWANCE: ConstructionAllowance = ConstructionAllowance {
    amount: 10000,
    discount: 0.5,
};

/// Particle motion and point size constants for demolition dust.
pub const DEMOLITION_PARAMETERS: DemolitionParameters = DemolitionParameters {
    random_scale: 3.0517578e-5,
    velocity_center: 0.5,
    drift: 0.1,
    rise: 0.02,
    point_size: 0.05,
};

/// Profit, prestige, age, monopoly and liquidation factors for business valuation.
pub const BUSINESS_VALUATION: BusinessValuation = BusinessValuation {
    profit_factor: 0.5,
    sale_scale: 0.4,
    prestige_scale: 0.5,
    prestige_offset: 1.0,
    age_scale: 0.01,
    monopoly_scale: 0.6,
    empty_value: 0.0,
    liquidation_cash_goal: 100.0,
};

/// Layout offsets and padding for the business report chart.
pub const REPORT_GRAPH_PARAMETERS: ReportGraphParameters = ReportGraphParameters {
    left: 5.0,
    top: 160.0,
    width_inset: 12.0,
    plot_left: 32.0,
    plot_inset: 36.0,
    padding: 0.25,
};

/// Scale factor converting property dimensions into volume.
pub const PROPERTY_VOLUME: PropertyVolume = PropertyVolume { scale: 0.1 };

/// Sale offer fraction and city release price on the property report.
pub const PROPERTY_RELEASE: PropertyRelease = PropertyRelease {
    sale_scale: 0.5,
    city_price: 0.0,
};

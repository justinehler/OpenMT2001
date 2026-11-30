//! Owned economy products. No source addresses or native pointers reach callers.
use super::{GameItem, ItemKey};

macro_rules! item {
    ($type:ident, $key:ident, $name:literal, {$($field:ident: $ty:ty),* $(,)?}) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct $type { $(pub $field: $ty),* }
        impl GameItem for $type {}
        pub const $key: ItemKey<$type> = ItemKey::new("economy", $name, 1);
    };
}
item!(ConstructionParameters, CONSTRUCTION_PARAMETERS, "construction_parameters", {
    volume_scale: f64, volume_bias: f64, category_scale: f32, category_bias: f32,
    quality: [f32; 3], rent_unit: f64,
});
item!(BuildingDefaults, BUILDING_DEFAULTS, "building_defaults", {
    names: [Vec<u8>; 3], rows: [[u16; 3]; 3],
});
item!(PlacementParameters, PLACEMENT_PARAMETERS, "placement_parameters", {
    origin_shift: f32, grid_scale: f32, midpoint_scale: f32,
});
item!(BusinessInitialization, BUSINESS_INITIALIZATION, "business_initialization", {
    rent_multiplier: f32, special_rent_multiplier: f32,
    price_bias: f64, price_scale: f32, price_inverse_scale: f32,
});
item!(BusinessConversion, BUSINESS_CONVERSION, "business_conversion", { percentage_scale: f64 });
// Label fields at bytes 4..12 are omitted (zero); BusinessCatalog fills them
// from the shared text-entry product after obtaining the mechanics.
item!(BusinessDefinitions, BUSINESS_DEFINITIONS, "business_definitions", {
    rows: [[u8; 116]; 45],
});
// Shared by startup, quoting and affordability; live script overrides remain state.
item!(ConstructionAllowance, CONSTRUCTION_ALLOWANCE, "construction_allowance", {
    amount: i32, discount: f32,
});
item!(DemolitionParameters, DEMOLITION_PARAMETERS, "demolition_parameters", {
    random_scale: f32, velocity_center: f32, drift: f32, rise: f32, point_size: f32,
});

item!(BusinessValuation, BUSINESS_VALUATION, "business_valuation", {
    profit_factor: f64, sale_scale: f32, prestige_scale: f32, prestige_offset: f32,
    age_scale: f32, monopoly_scale: f32, empty_value: f32, liquidation_cash_goal: f32,
});
item!(ReportGraphParameters, REPORT_GRAPH_PARAMETERS, "report_graph_parameters", {
    left: f32, top: f32, width_inset: f32, plot_left: f32, plot_inset: f32, padding: f32,
});
item!(PropertyVolume, PROPERTY_VOLUME, "property_volume", { scale: f32 });
// The property report's sale offer, and the price of a City release.
item!(PropertyRelease, PROPERTY_RELEASE, "property_release", {
    sale_scale: f32, city_price: f32,
});

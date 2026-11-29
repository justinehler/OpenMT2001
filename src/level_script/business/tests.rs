use super::*;
use crate::player_manager::put;

struct Fixture {
    businesses: Vec<[u8; 544]>,
    buildings: Vec<[u8; 916]>,
    categories: [[u8; 380]; 52],
    catalog: crate::business_script::State,
    commodities: crate::commodity_script::State,
}
impl Fixture {
    fn new() -> Self {
        let mut fixture = Self {
            businesses: vec![[0; 544]; 600],
            buildings: vec![[0; 916]; 2],
            categories: [[0; 380]; 52],
            catalog: crate::business_script::State {
                info: crate::business_pool::BusinessCatalog::from_rows([[0; 116]; 45]),
                products: [[[u32::MAX, 0]; 6]; 45],
            },
            commodities: crate::commodity_script::State {
                rows: [[0; 28]; 32],
                memberships: [0; 5],
            },
        };
        // Catalog keys, commodity row keys and physical slots deliberately differ.
        fixture.catalog.info.row_mut(3).unwrap()[0x4c] = 3;
        fixture.catalog.products[3][..3].copy_from_slice(&[[7, 0], [2, 0], [9, 0]]);
        put(&mut fixture.commodities.rows[7], 0, 19);
        put(&mut fixture.commodities.rows[2], 0, 24);
        put(&mut fixture.commodities.rows[9], 0, 5);
        for slot in [0, 599] {
            let business = &mut fixture.businesses[slot];
            put(business, 4, 3);
            business[10] = 1;
            business[0x209] = 2;
            business[0x21c] = 1;
            put(business, 0x210, slot as u32);
            for (i, (stock, sold, price)) in [
                (65530u16, 40000u16, 3.25f32),
                (9, 30000, 7.5),
                (12, 20000, 11.),
            ]
            .into_iter()
            .enumerate()
            {
                let at = 0x80 + i * 0x34;
                business[at..at + 2].copy_from_slice(&stock.to_le_bytes());
                business[at + 6..at + 8].copy_from_slice(&sold.to_le_bytes());
                put(business, 0x1c4 + i * 4, price.to_bits());
                put(business, 0x1ec + i * 4, price.to_bits());
            }
            put(business, 0x24, 16777216f32.to_bits());
            put(business, 0x28, 1.25f32.to_bits());
            put(business, 0x2c, (-16777216f32).to_bits());
            put(business, 0x54, (-0.5f32).to_bits());
            put(business, 0x1c0, 91.5f32.to_bits());
        }
        put(&mut fixture.buildings[0], 0x40, 0x617628 + 4 * 380);
        fixture.categories[4][..2].copy_from_slice(&(-123i16).to_le_bytes());
        fixture
    }
    fn run(&mut self, vm: &mut Runtime, source: &str) -> Result<(), String> {
        vm.execute(
            "ordinary Business methods",
            source.as_bytes(),
            &mut |id, args| {
                handle(
                    id,
                    args,
                    &mut World {
                        businesses: &mut self.businesses,
                        buildings: &self.buildings,
                        categories: &self.categories,
                        catalog: &self.catalog,
                        commodities: &self.commodities,
                        category_base: 0x617628,
                        precision: Precision::Pc64,
                    },
                )
            },
        )
    }
}
fn vm() -> Runtime {
    let mut vm = Runtime::new().unwrap();
    register(&mut vm).unwrap();
    vm
}
fn observed(vm: &mut Runtime, expected: f64) {
    assert_eq!(vm.number("observed").unwrap(), Some(expected));
}

#[test]
fn getters_read_live_records_and_resolve_receiver_and_catalog_keys() {
    let mut fixture = Fixture::new();
    let mut vm = vm();
    for (expression, expected) in [
        ("Business[0]:GetOwner()", 1.),
        ("Business[0]:GetTotalSales()", 90000.),
        ("Business[0]:GetProfit()", 0.75),
        ("Business[0]:GetType()", 3.),
        ("Business[0]:GetPropertyAddress()", -123.),
        ("Business[0]:GetCommodityPriceByType('24.9')", 7.5),
        ("Business[0]:GetCommodityPriceByIndex('1.9')", 7.5),
        ("Business[0]:GetCommodityStockByType(19)", 65530.),
        ("Business[0]:GetCommodityStockByIndex(0)", 65530.),
        ("Business[599]:GetCommodityPriceByType(5)", 11.),
    ] {
        fixture
            .run(&mut vm, &format!("observed={expression}"))
            .unwrap();
        observed(&mut vm, expected);
    }
    fixture.businesses[599][10] = 255;
    fixture
        .run(&mut vm, "observed=Business[0].GetOwner(Business[599], {})")
        .unwrap();
    observed(&mut vm, -1.);
    fixture
        .run(
            &mut vm,
            "alias={this=Business[599].this}; observed=Business[0].GetType(alias)",
        )
        .unwrap();
    observed(&mut vm, 3.);
    fixture.businesses[0][0x21c] = 0; // Methods do not test the active byte.
    fixture.businesses[0][10] = 4;
    fixture
        .run(&mut vm, "observed=Business[0]:GetOwner()")
        .unwrap();
    observed(&mut vm, 4.);
    fixture.catalog.products[3][1][0] = u32::MAX;
    fixture
        .run(&mut vm, "observed=Business[0]:GetTotalSales()")
        .unwrap();
    observed(&mut vm, 40000.);
    fixture.businesses[0][8..10].copy_from_slice(&(-1i16).to_le_bytes());
    fixture
        .run(&mut vm, "observed=Business[0]:GetPropertyAddress()")
        .unwrap();
    observed(&mut vm, -1.);
    // Preserve the extended intermediate: binary64 accumulation loses this 1.
    fixture.businesses[0][0x24..0x58].fill(0);
    put(&mut fixture.businesses[0], 0x24, (2f32.powi(60)).to_bits());
    put(&mut fixture.businesses[0], 0x28, 1f32.to_bits());
    put(&mut fixture.businesses[0], 0x2c, (-2f32.powi(60)).to_bits());
    fixture
        .run(&mut vm, "observed=Business[0]:GetProfit()")
        .unwrap();
    observed(&mut vm, 1.);
}

#[test]
fn price_setters_write_pending_terms_and_preserve_current_prices_until_command() {
    let mut fixture = Fixture::new();
    let mut vm = vm();
    let before = fixture.businesses[0];
    fixture.run(&mut vm, "observed=Business[0]:SetCommodityPriceByType('24.8','8.125', {}); current=Business[0]:GetCommodityPriceByType(24)").unwrap();
    assert_eq!(vm.number("observed").unwrap(), None);
    assert_eq!(vm.number("current").unwrap(), Some(7.5));
    let mut expected = before;
    put(&mut expected, 0x1f0, 8.125f32.to_bits());
    expected[0x208] = 1;
    assert_eq!(fixture.businesses[0], expected);
    for value in ["-2", "nil", "'bad'", "{}", "0/0"] {
        fixture
            .run(
                &mut vm,
                &format!("Business[0]:SetCommodityPriceByIndex(0,{value})"),
            )
            .unwrap();
        assert_eq!(word(&fixture.businesses[0], 0x1ec), 0.1f32.to_bits());
    }
    fixture.run(&mut vm, "Business[0]:SetCommodityPriceByIndex(2, 0.100000002); Business[0]:SetCommodityPriceByType(5, 12.75)").unwrap();
    // The session's existing producer consumes these exact pending fields.
    let mut commands = Vec::new();
    crate::economy::submit_business_terms(&mut fixture.businesses, 0, |command, _| {
        commands.push(command);
        Ok(())
    })
    .unwrap();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].terms.prices[..3], [0.1, 8.125, 12.75]);
    assert_eq!(fixture.businesses[0][0x208], 0);
    let mut residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: Vec::new(),
        accounts: Vec::new(),
    };
    let categories = std::array::from_fn(|_| crate::housing::Category {
        buildings: Vec::new(),
        value: 0.,
        center: None,
        resident_counter: 0,
    });
    let welfare = crate::resident::Welfare {
        amounts: [[0.; 5]; 3],
    };
    let settings = crate::housing::Settings {
        affordability_factor: 0.,
        weights: [[0.; 3]; 3],
    };
    let mut average = |_: &[[u8; 544]]| Err("no rent query expected".into());
    let mut housing = crate::housing::World {
        demand: None,
        buildings: &[],
        categories: &categories,
        category_values: &[0.; 52],
        businesses: &mut fixture.businesses,
        available: &mut Vec::new(),
        players: &mut [],
        welfare: &welfare,
        settings: &settings,
        average_rent: &mut average,
    };
    crate::housing::apply_business_terms(
        &mut residents,
        &mut housing,
        0,
        &commands[0].terms,
        &crate::resident::DailyObjectives::from_timetable(
            "Add_Daily_Objective 0 ADULT\nAdd_Daily_Objective 0 UNHOUSED\nAdd_Daily_Objective 0 SENIOR_CITIZENS\nAdd_Daily_Objective 0 CHILDREN_SCHOOL\nAdd_Daily_Objective 0 TEENAGER_UNI\nAdd_Daily_Objective 0 TOURIST"
        ).unwrap(),
        &mut 0,
    )
    .unwrap();
    fixture
        .run(&mut vm, "observed=Business[0]:GetCommodityPriceByType(24)")
        .unwrap();
    observed(&mut vm, 8.125);
    fixture
        .run(&mut vm, "observed=Business[0]:GetCommodityPriceByIndex(2)")
        .unwrap();
    observed(&mut vm, 12.75);
}

#[test]
fn conversions_defaults_and_invalid_accesses_follow_native_record_contract() {
    let mut fixture = Fixture::new();
    let mut vm = vm();
    for selector in ["", "nil", "'bad'", "{}", "4294967296", "-0.9"] {
        fixture
            .run(
                &mut vm,
                &format!("observed=Business[0]:GetCommodityPriceByIndex({selector})"),
            )
            .unwrap();
        observed(&mut vm, 3.25);
    }
    for expression in [
        "Business[0]:GetCommodityPriceByType(31)",
        "Business[0]:GetCommodityPriceByIndex(-1)",
    ] {
        fixture
            .run(&mut vm, &format!("observed={expression}"))
            .unwrap();
        observed(&mut vm, 91.5);
    }
    fixture.businesses[0][0x4c..0x4e].copy_from_slice(&60000u16.to_le_bytes());
    fixture
        .run(&mut vm, "observed=Business[0]:GetCommodityStockByType(31)")
        .unwrap();
    observed(&mut vm, 60000.); // Missing type -> slot -1 -> record+4c.
    fixture
        .run(&mut vm, "Business[0]:SetCommodityPriceByType(31,4.5)")
        .unwrap();
    assert_eq!(word(&fixture.businesses[0], 0x1e8), 4.5f32.to_bits());
    for source in [
        "Business[0].GetOwner()",
        "Business[0].GetOwner(0)",
        "Business[0].GetOwner({})",
        "Business[0].GetOwner({this=0})",
        "Business[0]:GetCommodityStockByIndex(3)",
        "Business[0]:GetCommodityStockByIndex(100000)",
        "Business[0]:GetCommodityStockByIndex(-100000)",
        "Business[0]:GetCommodityPriceByIndex(100000)",
        "Business[0]:SetCommodityPriceByIndex(100000,1)",
    ] {
        let before = fixture.businesses.clone();
        assert!(fixture.run(&mut vm, source).is_err(), "{source}");
        assert_eq!(fixture.businesses, before, "failed access {source}");
    }
    fixture
        .run(&mut vm, "observed=Business[599]:GetOwner()")
        .unwrap();
    observed(&mut vm, 1.);
    fixture
        .run(
            &mut vm,
            "Business[0].SetOwner(); Business[0].SetOwner(0,1); Business[0].SetOwner({},1)",
        )
        .unwrap();
}

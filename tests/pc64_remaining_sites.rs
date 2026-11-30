//! Computed witnesses for #311; these inputs were not run in the original.
use openmt2001::{
    building_pool, business_initialize,
    economy::{self, RestockLine},
    pe::PeImage,
    x87::Precision,
};

#[path = "support/building_image.rs"]
mod building_image;

fn pricing_image() -> Vec<u8> {
    let mut bytes = building_image::fixture();
    for (address, value) in [
        (0x525c38, 0.09_f64.to_le_bytes().to_vec()),
        (0x52524c, 0.1_f32.to_le_bytes().to_vec()),
    ] {
        let at = 0x200 + address - 0x525000;
        bytes[at..at + value.len()].copy_from_slice(&value);
    }
    bytes
}

#[test]
fn restocking_quote_retains_each_product_until_the_slot_store() {
    let lines = [
        RestockLine {
            stock: 0,
            target: 1,
            unit_cost: 2_f32.powi(-42),
        },
        RestockLine {
            stock: 0,
            target: 4097,
            unit_cost: 1. + 2_f32.powi(-12),
        },
    ];
    // Exact second product is 4098 + 2^-12, an f32 midpoint. The first
    // slot's 2^-42 survives PC64 FADD and selects the upper f32 0x45801001.
    // Binary64 loses 2^-42 (its ulp here is 2^-40), then ties to even below.
    assert_eq!(economy::restocking_cost(&lines).to_bits(), 0x4580_1001);
    let binary64 = lines.iter().fold(0_f32, |total, line| {
        (f64::from(line.unit_cost) * f64::from(line.target) + f64::from(total)) as f32
    });
    assert_eq!(binary64.to_bits(), 0x4580_1000);

    // The f32 store occurs on every slot: 2^24 + 1 ties downward twice.
    // Retaining a single extended accumulator across all three yields 2^24+2.
    let lines = [2_f32.powi(24), 1., 1.].map(|unit_cost| RestockLine {
        stock: 0,
        target: 1,
        unit_cost,
    });
    assert_eq!(economy::restocking_cost(&lines), 16_777_216.);
    assert_eq!(economy::restocking_cost(&[]), 0.);
    assert_eq!(
        economy::restocking_cost(&[RestockLine {
            stock: 2,
            target: 1,
            unit_cost: f32::NAN,
        }]),
        0.
    );
    for unit_cost in [f32::INFINITY, f32::NAN] {
        let result = economy::restocking_cost(&[RestockLine {
            stock: 0,
            target: 1,
            unit_cost,
        }]);
        assert!(result == unit_cost || (result.is_nan() && unit_cost.is_nan()));
    }
}

#[test]
fn initial_retail_price_keeps_the_bias_through_ftol_in_each_context() {
    let bytes = pricing_image();
    let image = PeImage::parse(&bytes).unwrap();
    let mut info = [0; 0x74];
    info[0x4c] = 1;
    for (value, pc64, pc53) in [(2_f32.powi(49), 0_f32, 0.1_f32), (1., 1., 1.)] {
        let products = [business_initialize::Product {
            value,
            markup: 1.,
            fraction: 1.,
        }];
        // Exact rounding of stored binary64 0.09 at 2^49 gives
        // 2^49 + 1475/16384 in PC64; multiplication by 10 then gives
        // 10*2^49 + 461/512. FTOL truncates to 10*2^49, low word zero.
        // PC53 instead adds 1/8, then rounds *10 to 10*2^49+1; low word one.
        let binary64 = (f64::from(value) + 0.09) * 10.;
        assert_eq!(
            binary64.trunc() as i64 as i32,
            if value == 1. { 10 } else { 1 }
        );
        for (precision, expected) in [(Precision::Pc64, pc64), (Precision::Pc53, pc53)] {
            let mut business = [0; 0x220];
            let mut building = [0; building_pool::RECORD_SIZE];
            building[8] = 1;
            let mut charges = 0;
            business_initialize::initialize(
                &mut business,
                &mut building,
                &business_initialize::Inputs {
                    precision,
                    hour: 0,
                    timestamp: 100,
                    initializer: 1,
                    info: &info,
                    products: &products,
                },
                &image,
                &mut |_, _| {
                    charges += 1;
                    Ok(())
                },
            )
            .unwrap();
            for at in [0x1c4, 0x1ec] {
                assert_eq!(word(&business, at), expected.to_bits());
            }
            assert_eq!(charges, 0);
            assert_eq!(word(&business, 0x214), 100);
            assert_eq!(word(&business, 0x218), 0);
        }
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
fn initial_margin_keeps_the_product_through_each_slot_store() {
    let bytes = pricing_image();
    let image = PeImage::parse(&bytes).unwrap();
    // Markup zero makes both stored prices zero. The second margin product
    // is -(4098 + 2^-12), exactly an f32 midpoint; the preceding -2^-42
    // survives PC64 addition and selects 0xc5801001. PC53 loses that term.
    // The three-slot case separately pins the f32 store after every slot.
    for (values, stocks, pc64, pc53) in [
        (
            vec![2_f32.powi(-42), 1. + 2_f32.powi(-12)],
            vec![1_u16, 4097],
            0xc580_1001,
            0xc580_1000,
        ),
        (
            vec![2_f32.powi(24), 1., 1.],
            vec![1, 1, 1],
            (-16_777_216_f32).to_bits(),
            (-16_777_216_f32).to_bits(),
        ),
    ] {
        let mut info = [0; 0x74];
        info[0x4c] = values.len() as u8;
        let products: Vec<_> = values
            .iter()
            .map(|&value| business_initialize::Product {
                value,
                markup: 0.,
                fraction: 1.,
            })
            .collect();
        let binary64 = values
            .iter()
            .zip(&stocks)
            .fold(0_f32, |previous, (&value, &stock)| {
                (-f64::from(value) * f64::from(stock) + f64::from(previous)) as f32
            });
        assert_eq!(binary64.to_bits(), pc53);
        for (precision, expected) in [(Precision::Pc64, pc64), (Precision::Pc53, pc53)] {
            let mut business = [0; 0x220];
            // initialize clears the economic value before the first slot.
            business[0x20..0x24].copy_from_slice(&123_f32.to_le_bytes());
            for (slot, stock) in stocks.iter().enumerate() {
                let at = 0x80 + slot * 0x34;
                business[at..at + 2].copy_from_slice(&stock.to_le_bytes());
            }
            let mut building = [0; building_pool::RECORD_SIZE];
            building[8] = 1;
            business_initialize::initialize(
                &mut business,
                &mut building,
                &business_initialize::Inputs {
                    precision,
                    hour: 0,
                    timestamp: 100,
                    initializer: 1,
                    info: &info,
                    products: &products,
                },
                &image,
                &mut |_, _| panic!("no stock charge before hour six"),
            )
            .unwrap();
            assert_eq!(word(&business, 0x20), expected);
            assert_eq!(
                word(&business, 0x218),
                stocks.iter().map(|&s| u32::from(s)).sum::<u32>()
            );
            for slot in 0..values.len() {
                assert_eq!(word(&business, 0x1c4 + slot * 4), 0);
                assert_eq!(word(&business, 0x1ec + slot * 4), 0);
            }
        }
    }
}

#[test]
fn people_capacity_retains_density_plus_bias_through_ftol() {
    let mut building = [0; building_pool::RECORD_SIZE];
    building[8] = 1;
    let density = 2_f32.powi(52);
    // Adding stored binary64 0.999 to 2^52 rounds at PC64 to
    // 2^52 + 1023/1024.
    // FTOL therefore gives 2^52 (low word zero). Binary64 instead rounds
    // the addition to 2^52+1, whose low word is one.
    assert_eq!(building_pool::capacity(&building, density), 0);
    assert_eq!(
        building_pool::capacity_with_precision(&building, density, Precision::Pc53),
        1
    );
    assert_eq!((f64::from(density) + 0.999).trunc() as i64 as i32, 1);
    for precision in [Precision::Pc53, Precision::Pc64] {
        for (rate, expected) in [(0.5, 1), (-1.5, 0), (f32::INFINITY, 0), (f32::NAN, 0)] {
            assert_eq!(
                building_pool::capacity_with_precision(&building, rate, precision),
                expected
            );
        }
        building[4..9].copy_from_slice(&[0, 2, 0, 0, 1]);
        // Reversed inclusive rectangle gives signed volume -1, not zero.
        assert_eq!(
            building_pool::capacity_with_precision(&building, 2., precision),
            -1
        );
        building[4..9].copy_from_slice(&[0, 0, 0, 0, 1]);
    }
}

#[cfg(feature = "lua4")]
#[test]
fn map_business_attachment_forwards_precision_to_capacity_and_retail_price() {
    use openmt2001::{
        building_parameters::BuildingKinds, business_binding, business_pool, map_script,
    };

    struct Hooks;
    impl business_pool::BusinessPoolHooks for Hooks {
        fn owner_transfer(
            &mut self,
            _: usize,
            record: &mut [u8; 544],
            owner: u32,
        ) -> Result<(), String> {
            assert_eq!(owner, 0);
            record[0xa] = 0;
            Ok(())
        }
        fn notify(&mut self) -> Result<(), String> {
            Ok(())
        }
    }
    impl map_script::Hooks for Hooks {
        fn building_appearance(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
            panic!("unexpected appearance")
        }
        fn building_created(&mut self, _: usize) -> Result<(), String> {
            panic!("unexpected building creation")
        }
        fn binding_call(
            &mut self,
            call: business_binding::Call,
            _: &mut business_binding::World<'_>,
        ) -> Result<(), String> {
            assert_eq!(
                call,
                business_binding::Call::RefreshBuilding { building: 0 }
            );
            Ok(())
        }
        fn stock_charge(&mut self, _: &mut [u8; 544], _: f32) -> Result<(), String> {
            panic!("no stock charge before hour six")
        }
    }

    let bytes = pricing_image();
    let image = PeImage::parse(&bytes).unwrap();
    let mut rows = [[0; 0x74]; 45];
    rows[0][0x4c] = 1;
    rows[0][0x34..0x38].copy_from_slice(&2_f32.powi(52).to_le_bytes());
    let catalog = business_pool::BusinessCatalog::from_rows(rows);
    let mut products = [[[0; 2]; 6]; 45];
    products[0][0] = [0, 1_f32.to_bits()];
    let mut commodities = [[0; 28]; 32];
    commodities[0][0x14..0x18].copy_from_slice(&2_f32.powi(49).to_le_bytes());
    commodities[0][0x18..0x1c].copy_from_slice(&1_f32.to_le_bytes());

    for (precision, capacity, price) in
        [(Precision::Pc53, 1_u16, 0.1_f32), (Precision::Pc64, 0, 0.)]
    {
        let mut buildings = vec![[0; 916]; 600];
        buildings[0][8] = 1;
        buildings[0][0x1c..0x20].fill(255);
        buildings[0][0x40..0x44].copy_from_slice(&0x617628_u32.to_le_bytes());
        let mut categories = [[0; 380]; 52];
        categories[0][0x15c..0x160].copy_from_slice(&0x591318_u32.to_le_bytes());
        let mut businesses = vec![[0; 544]; 600];
        let mut available = vec![];
        let mut cursor = None;
        let mut state = map_script::State {
            precision,
            building_parameters: BuildingKinds::from_image(&image).unwrap(),
            world: business_binding::World {
                buildings: &mut buildings,
                businesses: &mut businesses,
                categories: &mut categories,
                category_base: 0x617628,
                catalog: &catalog,
                available: &mut available,
                availability_cursor: &mut cursor,
                players: &[],
                resident_count: 0,
            },
            runtime: business_binding::Runtime {
                building_base: 0x591318,
                products: &products,
                commodities: &commodities,
                residents: &mut [],
                timestamp: 100,
            },
            image: &image,
            hour: 0,
            discount: 0.,
            date: [0; 2],
            ownership_timestamp: 0,
            utility_owners: [0; 4],
            notifications: false,
            construction_components: [0.; 4],
        };
        state
            .add_business(
                &map_script::Business {
                    building: 0,
                    kind: 0,
                },
                &mut Hooks,
            )
            .unwrap();
        let business = &state.world.businesses[0];
        assert_eq!(
            u16::from_le_bytes(business[0xe..0x10].try_into().unwrap()),
            capacity
        );
        for at in [0x1c4, 0x1ec] {
            assert_eq!(word(business, at), price.to_bits());
        }
        assert_eq!(word(business, 0x214), 100);
        assert_eq!(word(&state.world.categories[0], 0x70), 1);
    }
}

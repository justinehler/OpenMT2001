use super::*;
use crate::{business_binding, business_pool, lua4::Value, pe::PeImage};

fn observe_people_creation(runtime: &mut crate::lua4::Runtime) {
    runtime
        .execute(
            "population observer",
            b"function ObservePeople(n,a,b,c) observed_people=n end",
            &mut |_, _| Err("unexpected observer callback".into()),
        )
        .unwrap();
    // People is a tagged property table (original registration 0x4dcfb0).
    // Ordinary Lua assignment reaches its scalar setter; replace only this
    // test's Create closure through the raw member-registration bridge.
    runtime
        .alias_function("People", "Create", "ObservePeople")
        .unwrap();
}

#[test]
fn population_observer_preserves_live_people_properties() {
    let mut runtime = crate::lua4::Runtime::new().unwrap();
    let bindings = crate::startup_settings::Bindings::register(&mut runtime, 600).unwrap();
    crate::population_script::register(&mut runtime, 6).unwrap();
    observe_people_creation(&mut runtime);
    let mut settings = crate::startup_settings::State::fresh();
    runtime
        .execute(
            "observed population call",
            b"People.itchycounter=7; People.Create(800,-1,-1,-1); itchy=People.itchycounter",
            &mut |id, args| bindings.handle(id, args, &mut settings),
        )
        .unwrap();
    assert_eq!(runtime.number("observed_people").unwrap(), Some(800.));
    assert_eq!(runtime.number("itchy").unwrap(), Some(7.));
    assert_eq!(settings.itchy_counter, 7);
}

fn put(row: &mut [u8], at: usize, value: u32) {
    row[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn definition() -> [u8; 0x58] {
    let mut row = [0; 0x58];
    row[4] = 1;
    for (i, n) in [12f32, 10., 0., 4., 6., 0.].into_iter().enumerate() {
        put(&mut row, 0x2c + 4 * i, n.to_bits());
    }
    put(&mut row, 0x44, 75f32.to_bits());
    row
}
fn catalog() -> BusinessCatalog {
    let mut rows = [[0; 0x74]; 45];
    for (i, row) in rows.iter_mut().enumerate() {
        put(row, 0, i as u32);
        put(row, 0xc, u32::from(i == 42));
        row[0x30] = 1;
        put(row, 0x34, 1f32.to_bits());
        put(row, 0x38, 3);
        put(row, 0x3c, 6);
    }
    BusinessCatalog::from_rows(rows)
}
fn image_bytes() -> Vec<u8> {
    let mut b = vec![0; 0x200200];
    b[..2].copy_from_slice(b"MZ");
    put(&mut b, 0x3c, 0x80);
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    b[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    b[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    b[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut b, 0xb4, 0x400000);
    put(&mut b, 0xc8, 0x200000);
    put(&mut b, 0xcc, 0x200);
    for (addr, n) in [
        (0x525098, 35f32),
        (0x5250a0, 10.),
        (0x52502c, 0.5),
        (0x525034, 1.),
        (0x525214, 1.),
    ] {
        put(&mut b, addr - 0x400000 + 0x200, n.to_bits());
    }
    b[0x125e40..0x125e48].copy_from_slice(&1f64.to_le_bytes());
    synthetic_economy::complete_defaults(&mut b);
    b
}
#[derive(Default)]
struct Geometry {
    calls: usize,
}
impl building_pool::GeometryBinding for Geometry {
    fn prepare(&mut self, _: usize, row: &mut [u8; 0x394]) -> Result<(), String> {
        self.calls += 1;
        put(row, 0x4c, 1);
        Ok(())
    }
    fn model_height(&mut self, _: u32) -> Result<f32, String> {
        Ok(10.)
    }
}
struct TestHooks {
    created: Vec<usize>,
    appearances: usize,
    notifications: usize,
    fail_at: Option<usize>,
    frequency: crate::timers::CalendarFrequency,
    timers: Vec<crate::timers::Task>,
}
impl Default for TestHooks {
    fn default() -> Self {
        Self {
            created: vec![],
            appearances: 0,
            notifications: 0,
            fail_at: None,
            frequency: crate::timers::CalendarFrequency {
                frequency: 0.,
                calendar_timer: None,
                logic_timer: None,
            },
            timers: vec![],
        }
    }
}
impl business_pool::BusinessPoolHooks for TestHooks {
    fn owner_transfer(
        &mut self,
        _: usize,
        row: &mut [u8; 0x220],
        owner: u32,
    ) -> Result<(), String> {
        row[10] = owner as u8;
        Ok(())
    }
    fn notify(&mut self) -> Result<(), String> {
        self.notifications += 1;
        Ok(())
    }
}
impl Hooks for TestHooks {
    fn building_appearance(&mut self, _: usize, _: &mut [u8; 0x394]) -> Result<(), String> {
        self.appearances += 1;
        Ok(())
    }
    fn building_created(&mut self, slot: usize) -> Result<(), String> {
        self.created.push(slot);
        if self.fail_at == Some(slot) {
            Err("forced presentation failure".into())
        } else {
            Ok(())
        }
    }
    fn binding_call(
        &mut self,
        call: business_binding::Call,
        _: &mut business_binding::World<'_>,
    ) -> Result<(), String> {
        match call {
            business_binding::Call::ChargeUtilities { .. }
            | business_binding::Call::PayUtilityOwners
            | business_binding::Call::RefreshBuilding { .. } => Ok(()),
            _ => Err(format!("unexpected {call:?}")),
        }
    }
    fn stock_charge(&mut self, _: &mut [u8; 0x220], _: f32) -> Result<(), String> {
        Err("unexpected charge".into())
    }
}
impl crate::level_script::Hooks for TestHooks {
    fn calendar_timers(
        &mut self,
    ) -> (
        &mut crate::timers::CalendarFrequency,
        &mut [crate::timers::Task],
    ) {
        (&mut self.frequency, &mut self.timers)
    }
    fn pause_timers(&mut self, _: crate::pause::Timers) -> Result<(), String> {
        Ok(())
    }
    fn command(&mut self, _: crate::level_script::Command, _: &[Value]) -> Result<(), String> {
        Err("unexpected presentation".into())
    }
}
fn with_state(
    image: &PeImage<'_>,
    run: impl FnOnce(&mut State<'_, '_>, &Definitions, &mut Geometry, &mut TestHooks),
) {
    let mut buildings = vec![[0; 0x394]; 600];
    building_pool::reset(&mut buildings, &mut [0; 0x394]).unwrap();
    let mut businesses = vec![[0; 0x220]; 600];
    for (i, b) in businesses.iter_mut().enumerate() {
        business_pool::reset_record(b, i as u32);
    }
    let mut categories = [[0; 0x17c]; 52];
    categories[0][4] = 1;
    let mut definitions = Definitions {
        rows: [[0; 0x58]; 52],
    };
    definitions.rows[0] = definition();
    let catalog = catalog();
    let mut available = vec![];
    let mut cursor = None;
    let mut residents = vec![];
    let mut state = State {
        precision: Precision::Pc64,
        building_parameters: crate::building_parameters::BuildingKinds::from_image(image).unwrap(),
        world: business_binding::World {
            buildings: &mut buildings,
            businesses: &mut businesses,
            categories: &mut categories,
            category_base: 0x617628,
            catalog: &catalog,
            available: &mut available,
            availability_cursor: &mut cursor,
            players: &[None; 6],
            resident_count: 0,
        },
        runtime: business_binding::Runtime {
            building_base: 0x591318,
            products: &[[[0; 2]; 6]; 45],
            commodities: &[[0; 0x1c]; 32],
            residents: &mut residents,
            timestamp: 123,
        },
        image,
        hour: 9,
        discount: 1.,
        date: [0, 0],
        ownership_timestamp: 456,
        utility_owners: [0; 4],
        notifications: false,
        construction_components: [9.; 4],
    };
    run(
        &mut state,
        &definitions,
        &mut Geometry::default(),
        &mut TestHooks::default(),
    );
}
fn generated(state: &State<'_, '_>) -> Vec<[u32; 8]> {
    state
        .world
        .buildings
        .iter()
        .filter(|b| b[0x3f] != 0)
        .map(|b| {
            let business = word(b, 0x1c);
            [
                u32::from(b[4]),
                u32::from(b[5]),
                u32::from(b[6]),
                u32::from(b[7]),
                u32::from(b[8]),
                word(b, 0x24),
                word(b, 0x20),
                if business == u32::MAX {
                    business
                } else {
                    word(&state.world.businesses[business as usize], 4)
                },
            ]
        })
        .collect()
}
// Independently obtained by executing mc.exe 0x4462a0 in Unicorn at PC64.
// Inputs are wholly synthetic: one empty property, the definition and catalog
// above, seed12345678. Native dimension/RNG/packing code ran unchanged; only
// the building constructor and business allocator/attachment were intercepted.
fn expected(era: usize) -> &'static [[u32; 8]] {
    match era {
        0 => &[
            [0, 0, 2, 1, 2, 1, 215682256, 42],
            [3, 0, 3, 0, 2, 1, 1579834912, 42],
            [4, 0, 5, 0, 4, 1, 975714848, 4294967295],
            [5, 1, 6, 1, 2, 0, 676931664, 37],
            [2, 2, 6, 2, 1, 0, 16646384, 17],
            [3, 3, 6, 3, 2, 0, 932460432, 6],
            [2, 4, 6, 4, 1, 0, 508042816, 4294967295],
        ],
        1 => &[
            [0, 0, 2, 2, 2, 1, 1026112800, 42],
            [3, 0, 3, 0, 1, 1, 1567251808, 42],
            [4, 0, 4, 2, 3, 1, 781069952, 4294967295],
            [5, 0, 5, 0, 2, 1, 887305440, 4294967295],
            [4, 3, 6, 4, 1, 0, 893596992, 26],
            [6, 0, 6, 0, 5, 0, 1231243616, 1],
            [4, 5, 6, 5, 2, 0, 402200560, 41],
            [5, 1, 6, 1, 3, 0, 1455511232, 3],
            [6, 2, 6, 2, 5, 0, 769600976, 4294967295],
            [6, 6, 6, 6, 2, 0, 255528752, 4294967295],
        ],
        2 => &[
            [0, 0, 2, 2, 2, 1, 1455511232, 42],
            [3, 0, 6, 0, 2, 1, 769600976, 42],
            [5, 1, 6, 2, 1, 1, 255528752, 4294967295],
            [6, 3, 6, 4, 5, 1, 1774414272, 4294967295],
            [4, 5, 6, 5, 2, 0, 532291504, 17],
            [5, 6, 6, 6, 3, 0, 544874608, 1],
            [0, 4, 1, 4, 3, 0, 1230522704, 4],
            [0, 5, 2, 6, 1, 0, 243469952, 39],
            [0, 3, 0, 3, 4, 0, 874460176, 4294967295],
        ],
        3 => &[
            [0, 0, 2, 2, 2, 1, 874460176, 42],
            [3, 0, 6, 0, 2, 1, 1625776352, 42],
            [4, 1, 6, 1, 1, 1, 1595105040, 42],
            [2, 3, 6, 3, 2, 1, 1164133728, 4294967295],
            [5, 2, 6, 2, 3, 1, 1366511984, 4294967295],
            [6, 4, 6, 4, 1, 1, 1170818496, 4294967295],
            [5, 5, 6, 5, 3, 0, 1899852080, 1],
            [6, 6, 6, 6, 5, 0, 1923379872, 6],
            [0, 4, 1, 4, 3, 0, 586162928, 4],
            [0, 5, 2, 6, 1, 0, 555426064, 39],
            [0, 3, 0, 3, 4, 0, 378869392, 24],
        ],
        4 => &[
            [0, 0, 2, 2, 2, 1, 1366511984, 42],
            [3, 0, 6, 1, 2, 1, 1170818496, 42],
            [5, 2, 6, 3, 1, 1, 1899852080, 4294967295],
            [6, 4, 6, 6, 5, 1, 1923379872, 4294967295],
            [0, 6, 0, 6, 1, 1, 586162928, 4294967295],
            [0, 3, 2, 4, 1, 0, 555426064, 21],
            [1, 6, 5, 6, 1, 0, 378869392, 15],
            [0, 5, 2, 5, 2, 0, 1075331088, 4294967295],
        ],
        5 => &[
            [0, 0, 2, 2, 2, 1, 1083916432, 42],
            [3, 0, 6, 1, 2, 1, 1290292448, 42],
            [5, 2, 6, 3, 1, 1, 658712384, 42],
            [6, 4, 6, 4, 1, 1, 1773824432, 42],
            [4, 5, 6, 6, 1, 1, 800862128, 4294967295],
            [0, 5, 0, 5, 2, 1, 1221085376, 4294967295],
            [0, 3, 2, 4, 1, 0, 1032666496, 10],
        ],
        6 => &[
            [0, 0, 2, 2, 2, 1, 1855221392, 42],
            [3, 0, 6, 2, 2, 1, 1587699360, 42],
            [6, 3, 6, 3, 2, 1, 835269056, 42],
            [3, 4, 6, 4, 1, 1, 479337616, 4294967295],
            [4, 5, 6, 6, 1, 1, 164694480, 4294967295],
            [0, 6, 0, 6, 1, 1, 2099150096, 4294967295],
            [0, 3, 2, 4, 1, 0, 168888848, 10],
            [0, 5, 3, 5, 2, 0, 242159200, 16],
        ],
        7 => &[
            [0, 0, 2, 2, 2, 1, 777858640, 42],
            [3, 0, 6, 2, 2, 1, 1976595920, 42],
            [5, 3, 6, 4, 1, 1, 1739155360, 42],
            [6, 5, 6, 5, 2, 1, 1842245056, 42],
            [0, 3, 2, 5, 1, 1, 2072083328, 4294967295],
            [6, 6, 6, 6, 5, 1, 1219643568, 4294967295],
            [0, 6, 4, 6, 1, 0, 1832676656, 15],
        ],
        _ => panic!("era outside fixture"),
    }
}
#[test]
fn each_calendar_era_matches_native_counts_dimensions_types_variations_and_draws() {
    let bytes = image_bytes();
    let image = PeImage::parse(&bytes).unwrap();
    let draws = [49, 68, 80, 100, 102, 111, 128, 137];
    for (era, draw_count) in draws.into_iter().enumerate() {
        with_state(&image, |state, definitions, geometry, hooks| {
            let mut random = 0x12345678;
            let mut selected = [0x591318, 0x1234];
            build_random_city(
                state,
                definitions,
                era as i32,
                &mut Context {
                    random: &mut random,
                    selected: &mut selected,
                },
                geometry,
                hooks,
            )
            .unwrap();
            assert_eq!(generated(state), expected(era), "era {era}");
            let mut independently_advanced = 0x12345678u32;
            for _ in 0..draw_count {
                independently_advanced = independently_advanced
                    .wrapping_mul(214013)
                    .wrapping_add(2531011);
            }
            assert_eq!(random, independently_advanced, "draw count, era {era}");
            assert_eq!(selected, [0, 0x1234]);
            assert_eq!(hooks.created.len(), expected(era).len());
            assert_eq!(hooks.appearances, expected(era).len());
            assert_eq!(geometry.calls, expected(era).len());
            assert_eq!(state.construction_components, [9.; 4]);
            for b in state.world.buildings.iter().filter(|b| b[0x3f] != 0) {
                assert_eq!(word(b, 0x38), 0);
                assert_eq!(b[0x2c], 0);
                assert_eq!(word(b, 0x30), 456);
                for x in b[4]..=b[6] {
                    for y in b[5]..=b[7] {
                        assert_eq!(
                            state.world.categories[0][0x9c + usize::from(x) * 7 + usize::from(y)],
                            b[8]
                        );
                    }
                }
                let business = word(b, 0x1c);
                if business != u32::MAX {
                    let row = &state.world.businesses[business as usize];
                    assert_eq!(row[0x21c], 1);
                    assert_eq!(row[10], 0);
                    assert_eq!(
                        u16::from_le_bytes(row[8..10].try_into().unwrap()) as u32,
                        word(b, 0)
                    );
                }
            }
        });
    }
}
#[test]
fn failed_later_allocation_keeps_prefix_and_consumed_random() {
    let bytes = image_bytes();
    let image = PeImage::parse(&bytes).unwrap();
    with_state(&image, |state, definitions, geometry, hooks| {
        // Only two free original pool slots. Native still draws variation for
        // the third attempt, then cannot construct it. Do not restart/reseed.
        for b in &mut state.world.buildings[2..] {
            b[0x3f] = 1;
        }
        let mut random = 0x12345678;
        let mut selected = [0x591318, 99];
        let error = build_random_city(
            state,
            definitions,
            0,
            &mut Context {
                random: &mut random,
                selected: &mut selected,
            },
            geometry,
            hooks,
        )
        .unwrap_err();
        assert!(error.contains("building pool exhausted"));
        assert_eq!(hooks.created, [0, 1]);
        assert_eq!(&generated(state)[..2], &expected(0)[..2]);
        assert_eq!(selected, [0x591318, 99]);
        let mut advanced = 0x12345678u32;
        for _ in 0..41 {
            advanced = advanced.wrapping_mul(214013).wrapping_add(2531011);
        }
        assert_eq!(random, advanced);
    });
}
#[test]
fn failed_presentation_keeps_real_building_and_skips_later_attachment() {
    let bytes = image_bytes();
    let image = PeImage::parse(&bytes).unwrap();
    with_state(&image, |state, definitions, geometry, hooks| {
        hooks.fail_at = Some(1);
        let mut random = 0x12345678;
        let mut selected = [0x591318, 99];
        assert!(
            build_random_city(
                state,
                definitions,
                0,
                &mut Context {
                    random: &mut random,
                    selected: &mut selected
                },
                geometry,
                hooks
            )
            .is_err()
        );
        assert_eq!(hooks.created, [0, 1]);
        assert_eq!(word(&state.world.buildings[0], 0x1c), 0);
        assert_eq!(word(&state.world.buildings[1], 0x1c), u32::MAX);
        assert_eq!(hooks.notifications, 1);
        assert_eq!(selected, [0x591318, 99]);
        assert_eq!(generated(state).len(), 2);
    });
}
#[test]
fn demand_ftol_preserves_original_extended_precision() {
    let mut row = definition();
    for i in 0..6 {
        put(&mut row, 0x2c + 4 * i, 100f32.to_bits());
    }
    assert_eq!(demand_counts(&row, 0, Precision::Pc64).unwrap(), [146; 6]);
}

#[test]
#[ignore = "requires original EXE and SCRIPTS/RANDOMLEVEL/hub.lua"]
fn original_randomlevel_initializer_and_retained_vm_match_independent_native_city() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(original_randomlevel_contract)
        .unwrap()
        .join()
        .unwrap();
}
fn original_randomlevel_contract() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let source =
        std::fs::read(crate::fixtures::path("SCRIPTS").join("RANDOMLEVEL/hub.lua")).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let timetable = [
        "ADULT",
        "UNHOUSED",
        "SENIOR_CITIZENS",
        "CHILDREN_SCHOOL",
        "TEENAGER_UNI",
        "TOURIST",
    ]
    .map(|name| format!("Add_Daily_Objective 0 {name}\n"))
    .concat();
    let configuration =
        crate::resident::Configuration::before_defaults("", &timetable, &image).unwrap();
    let creation = crate::startup_rng::Snapshot::from_seed(17)
        .resident_creation(crate::resident::AuxiliaryPool::for_residents());
    let mut world =
        crate::level_startup::World::fresh(&image, &board, configuration, creation).unwrap();
    // Hold the same synthetic inputs as the independently executed native
    // generator. This compares generation, not DEFAULT script configuration,
    // resident creation, the native allocator, GPU output or whole-map fidelity.
    world.categories = [[0; 0x17c]; 52];
    world.categories[0][4] = 1;
    world.definitions.rows = [[0; 0x58]; 52];
    world.definitions.rows[0] = definition();
    world.catalog.info = catalog();
    world.catalog.products = [[[0; 2]; 6]; 45];
    let models = std::array::from_fn(|_| crate::economy::ResidentModelBinding {
        reference: 0,
        definition: [0; 0x74],
    });
    let mut random = 0x12345678;
    let mut selected = [0x591318, 99];
    let owner = std::cell::RefCell::new(Context {
        random: &mut random,
        selected: &mut selected,
    });
    let mut context = world
        .script_context(
            &image,
            &models,
            crate::level_startup::HostContext {
                precision: Precision::Pc64,
                difficulty: 0,
                notifications: false,
                accounting_enabled: false,
                auxiliary_template: [0; 0x11c],
                category_base: 0x617628,
                building_base: 0x591318,
            },
        )
        .unwrap();
    context.procedural = Some(&owner);
    let mut scripts = crate::level_startup::Scripts::new(&image).unwrap();
    observe_people_creation(&mut scripts.runtime);
    let mut geometry = Geometry::default();
    let mut hooks = TestHooks::default();
    // Observe the unrelated People.Create call, so this isolated generator
    // test does not claim to compare 800 residents with a native oracle.
    scripts
        .initialize(
            crate::level_startup::Sources {
                default_hub: b"",
                scenario_name: "RANDOMLEVEL",
                scenario_hub: &source,
            },
            &mut world.script_state(&[None; 6]),
            &context,
            &mut geometry,
            &mut hooks,
        )
        .unwrap();
    assert_eq!(
        scripts.runtime.number("observed_people").unwrap(),
        Some(800.)
    );
    assert_eq!(world.settings.num_cars, 100);
    let actual: Vec<_> = world
        .buildings
        .iter()
        .filter(|b| b[0x3f] != 0)
        .map(|b| {
            let bus = word(b, 0x1c);
            [
                u32::from(b[4]),
                u32::from(b[5]),
                u32::from(b[6]),
                u32::from(b[7]),
                u32::from(b[8]),
                word(b, 0x24),
                word(b, 0x20),
                if bus == u32::MAX {
                    bus
                } else {
                    word(&world.ledgers.businesses[bus as usize], 4)
                },
            ]
        })
        .collect();
    assert_eq!(actual, expected(0));
    assert_eq!(*owner.borrow().random, 0x1e489a4b);
    assert_eq!(*owner.borrow().selected, [0, 99]);
    // The SAME VM's scheduled event reaches the registered function, ignores
    // arguments, consumes no draws for disabled properties, and clears only
    // selected-building. It neither reloads nor replays the initializer.
    for category in &mut world.categories {
        category[4] = 0;
    }
    owner.borrow_mut().selected[0] = 0x592000;
    scripts
        .runtime
        .execute(
            "retained generator",
            b"function EVENT_Generate() C_BuildRandomCity('ignored',{}) end",
            &mut |_, _| Err("unexpected top-level callback".into()),
        )
        .unwrap();
    scripts
        .trigger_event(
            ("Generate", 1, 0),
            &mut world.script_state(&[None; 6]),
            &context,
            &mut geometry,
            &mut hooks,
        )
        .unwrap();
    scripts
        .tick_events(
            &mut world.script_state(&[None; 6]),
            &context,
            &mut geometry,
            &mut hooks,
        )
        .unwrap();
    assert_eq!(*owner.borrow().random, 0x1e489a4b);
    assert_eq!(*owner.borrow().selected, [0, 99]);
    assert_eq!(hooks.created.len(), expected(0).len());
}

#[cfg(test)]
mod synthetic_economy {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/economy_code.rs"
    ));
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/economy_defaults.rs"
    ));
}

use super::{AiScript, Initialization, planning, selection};
use crate::{
    business_pool::BusinessCatalog,
    player_manager::{Manager, Player, put, word},
    script_events::Host,
};

struct State {
    script: AiScript,
    manager: Manager,
    profiles: [[u8; 0x650]; 10],
    catalog: BusinessCatalog,
    products: [[[u32; 2]; 6]; 45],
    buildings: Vec<[u8; 916]>,
    businesses: Vec<[u8; 544]>,
    ownership: crate::ai_ownership::Storage,
}
impl State {
    fn new() -> Self {
        let mut manager = Manager::initialize([0; 40]);
        for (character, reference) in [(7, 0x2000), (2, 0x1000)] {
            let mut bytes = vec![0; 0x2400];
            put(&mut bytes, 0x150, character);
            put(&mut bytes, 0x224, 7);
            put(&mut bytes, 0x228, 0x343fd);
            put(&mut bytes, 0x22c, 0x269ec3);
            bytes[0x1bc] = manager.players.len() as u8;
            manager.players.push(Player {
                reference,
                bytes,
                auxiliaries: vec![],
            });
        }
        let mut profiles = [[0; 0x650]; 10];
        put(&mut profiles[7], 0, 0x2000);
        put(&mut profiles[2], 0, 0x1000);
        Self {
            script: AiScript::new().unwrap(),
            manager,
            profiles,
            catalog: BusinessCatalog::from_rows([[0; 116]; 45]),
            products: [[[u32::MAX, 0]; 6]; 45],
            buildings: vec![[0; 916]; 2],
            businesses: vec![[0; 544]; 2],
            ownership: Default::default(),
        }
    }
    fn execute(&mut self, source: &[u8]) {
        let mut world = selection::World {
            planner: None,
            catalog: &self.catalog,
            products: &self.products,
            ownership: &self.ownership,
            buildings: &self.buildings,
            businesses: &mut self.businesses,
        };
        self.script
            .load_with_precision_in(
                crate::x87::Precision::Pc64,
                &mut self.profiles,
                &mut self.manager.players,
                source,
                None,
                0,
                Some(&mut world),
            )
            .unwrap();
    }
    fn stock(&mut self) {
        // 2 x 3 x 2 = 12 units; truncate(12 * 2.3f32) = 27.
        self.buildings[0][6] = 1;
        self.buildings[0][7] = 2;
        self.buildings[0][8] = 2;
        let info = self.catalog.row_mut(3).unwrap();
        put(info, 0x58, 2.3f32.to_bits());
        info[0x4c] = 2;
        self.products[3][0] = [0, 0.5f32.to_bits()];
        self.products[3][1] = [1, 0.5f32.to_bits()];
        put(&mut self.businesses[0], 4, 3);
        self.businesses[0][0x1e0..0x1e2].copy_from_slice(&2i16.to_le_bytes());
        self.businesses[0][0x1e2..0x1e4].copy_from_slice(&4i16.to_le_bytes());
        self.businesses[0][0x10..0x30].fill(17);
        self.businesses[1].fill(19); // Inactive assignment must not resolve this record.
        let mut active = [0; 28];
        active[0] = 1;
        let mut inactive = [0; 28];
        put(&mut inactive, 4, u32::MAX);
        let mut beyond_capacity = active;
        put(&mut beyond_capacity, 4, 1);
        self.ownership
            .lists
            .insert(0x3000, vec![inactive, active, beyond_capacity]);
        put(&mut self.manager.players[0].bytes, 0xb3c, 0x3000);
        self.manager.players[0].bytes[0xb44..0xb46].copy_from_slice(&1u16.to_le_bytes());
        self.manager.players[0].bytes[0xb46..0xb48].copy_from_slice(&2u16.to_le_bytes());
    }
}

#[test]
fn random_business_uses_selected_player_stream_and_live_ascending_catalog() {
    let mut s = State::new();
    for kind in [2, 8, 44] {
        s.catalog.row_mut(kind).unwrap()[0x30] = 255;
    }
    let peer = s.manager.players[1].bytes.clone();
    s.execute(b"result=AiChars[7]:GetRandomBusiness()");
    assert_eq!(s.script.runtime().number("result").unwrap(), Some(8.)); // 61 % 3 = 1
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0x003d7aae);
    assert_eq!(s.manager.players[1].bytes, peer);
    for kind in [2, 8] {
        s.catalog.row_mut(kind).unwrap()[0x30] = 0;
    }
    s.execute(b"result=AiChars[7]:GetRandomBusiness()");
    assert_eq!(s.script.runtime().number("result").unwrap(), Some(44.));
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0xc40e66b9);
    s.catalog.row_mut(44).unwrap()[0x30] = 0;
    let before = s.manager.players[0].bytes.clone();
    // The native empty branch does not even dereference the linked player.
    put(&mut s.profiles[7], 0, 0);
    s.execute(b"result=AiChars[7]:GetRandomBusiness()");
    assert_eq!(s.script.runtime().number("result").unwrap(), Some(-1.));
    assert_eq!(s.manager.players[0].bytes, before);
}

#[test]
fn stock_requests_change_pending_channel_zero_with_native_clamps_and_no_rng() {
    let mut s = State::new();
    s.stock();
    let mut expected = s.businesses.clone();
    expected[0][0x1e0..0x1e2].copy_from_slice(&13i16.to_le_bytes()); // truncate(27 * .5)
    expected[0][0x208] = 1;
    let players: Vec<_> = s.manager.players.iter().map(|p| p.bytes.clone()).collect();
    s.execute(
        br#"function capture(...) result_count=arg.n end
        capture(AiChars[7]:SetAllStockLevels("2.9",99))"#,
    );
    assert_eq!(s.script.runtime().number("result_count").unwrap(), Some(0.));
    assert_eq!(s.businesses, expected);
    assert_eq!(
        s.manager
            .players
            .iter()
            .map(|p| p.bytes.clone())
            .collect::<Vec<_>>(),
        players
    );
    s.businesses[0][0x208] = 0;
    s.execute(b"AiChars[7]:SetAllStockLevels(0.99)");
    expected[0][0x1e0..0x1e2].copy_from_slice(&0i16.to_le_bytes());
    assert_eq!(s.businesses, expected);
    s.businesses[0][0x208] = 0;
    s.execute(b"AiChars[7]:SetAllStockLevels(nil)");
    expected[0][0x208] = 0;
    assert_eq!(
        s.businesses, expected,
        "unchanged targets do not dirty the business"
    );
    s.execute(b"AiChars[7]:SetAllStockLevels(-2)");
    assert_eq!(
        s.businesses, expected,
        "negative signed-word requests return unchanged"
    );
    put(s.catalog.row_mut(3).unwrap(), 0x58, 20000f32.to_bits());
    s.buildings[0][6] = 0;
    s.buildings[0][7] = 0;
    s.buildings[0][8] = 1;
    s.execute(b"AiChars[7]:SetAllStockLevels(2)");
    assert_eq!(
        s.businesses, expected,
        "40000 wraps to a negative signed word"
    );
}

#[test]
fn world_bindings_work_during_load_bootstrap_and_split_sync_and_deferred_events() {
    let mut s = State::new();
    s.stock();
    s.profiles[7][4] = 1;
    s.catalog.row_mut(8).unwrap()[0x30] = 1;
    s.script
        .initialize(
            &mut Initialization {
                precision: crate::x87::Precision::Pc64,
                profiles: &mut s.profiles,
                manager: &mut s.manager,
                category_counts: &mut [0; 52 * 45],
                chains: &std::array::from_fn(|_| vec![]),
                buildings: &s.buildings,
                businesses: &mut s.businesses,
                catalog: &s.catalog,
                products: &s.products,
                ownership: &s.ownership,
                planner: None,
                difficulty: 0,
                current_hour: 0,
                count_tick: None,
            },
            br#"
        loaded=AiChars[7]:GetRandomBusiness(); AiChars[7]:SetAllStockLevels(2)
        function EVENT_LoadHseKeepingTimetable(a) initialized=AiChars[a]:GetRandomBusiness() end
        function EVENT_LoadBuyBlockTimetable(a) end
        function EVENT_LoadDifficultyVariables(a) end
        function EVENT_LoadBuildTimes(a) end
        function EVENT_LoadScoreData(a) AiChars[7]:SetAllStockLevels(.5) end
        function EVENT_Run(a)
          result=AiChars[a]:GetRandomBusiness(); AiChars[a]:SetAllStockLevels(2)
          C_TriggerEvent('Child',3,a)
          return 2
        end
        function EVENT_Child(a) AiChars[a]:SetAllStockLevels(1) end
    "#,
            None,
        )
        .unwrap();
    assert_eq!(s.script.runtime().number("loaded").unwrap(), Some(8.));
    assert_eq!(s.script.runtime().number("initialized").unwrap(), Some(8.));
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0xc40e66b9);
    assert_eq!(&s.businesses[0][0x1e0..0x1e2], &[0; 2]);
    let mut events = crate::script_events::Events::default();
    {
        let (before, after) = s.manager.players.split_at_mut(1);
        let mut players = crate::player_messages::SplitPlayers {
            before,
            current: &mut after[0],
            after: &mut [],
        };
        let mut world = selection::World {
            planner: None,
            catalog: &s.catalog,
            products: &s.products,
            ownership: &s.ownership,
            buildings: &s.buildings,
            businesses: &mut s.businesses,
        };
        s.script
            .trigger_timetable_in(
                &mut events,
                &mut s.profiles,
                &mut players,
                "Run",
                7,
                0,
                Some(&mut world),
            )
            .unwrap();
    }
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0xbb6f8e98);
    s.catalog.row_mut(8).unwrap()[0x30] = 0;
    s.catalog.row_mut(44).unwrap()[0x30] = 1;
    // Nested C_TriggerEvent admissions precede the timetable's own return,
    // and both retain references in the AI VM alongside the live world.
    assert_eq!(events.pending().len(), 2);
    assert!(
        events
            .pending_owned()
            .iter()
            .all(|(owner, _)| *owner == crate::script_events::Owner::Ai)
    );
    assert_eq!(events.pending()[0].remaining, 3);
    assert_eq!(events.pending()[1].remaining, 2);
    let pending = events.pending()[1];
    let mut world = selection::World {
        planner: None,
        catalog: &s.catalog,
        products: &s.products,
        ownership: &s.ownership,
        buildings: &s.buildings,
        businesses: &mut s.businesses,
    };
    s.script
        .event_host_in(&mut s.profiles, &mut s.manager.players, 0, Some(&mut world))
        .invoke(pending, &mut events)
        .unwrap();
    assert_eq!(s.script.runtime().number("result").unwrap(), Some(44.));
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0x1b8052fb);
    assert_eq!(&s.businesses[0][0x1e0..0x1e2], &13i16.to_le_bytes());
}

fn planning_image(kinds: &[(usize, u8)]) -> Vec<u8> {
    let mut bytes = vec![0; 0x150100];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x40);
    bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
    bytes[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0x74, 0x400000);
    put(&mut bytes, 0x84, 0);
    put(&mut bytes, 0x88, 0x150000);
    put(&mut bytes, 0x8c, 0x100);
    for &(id, kind) in kinds {
        bytes[0x100 + 0x1385a4 + id * 88] = kind;
    }
    for (address, value) in [
        (0x525034, 1f32),
        (0x525b10, 1.2),
        (0x5251e8, 1.5),
        (0x52502c, 0.5),
        (0x525ca0, 1000.),
        (0x525058, 100.),
        (0x525c94, 0.0005),
        (0x525030, 7.),
        (0x5250a0, 10.),
        (0x5250e0, 0.01),
    ] {
        put(&mut bytes, 0x100 + address - 0x400000, value.to_bits());
    }
    synthetic_economy::complete_defaults(&mut bytes);
    bytes
}
/// The fixture's planning constants, supplied as authored named inputs.
fn planning_inputs(bytes: &[u8]) -> crate::pe::PeImage<'_> {
    let data = crate::game_data::testing::authored_ai(bytes).unwrap();
    crate::pe::PeImage::with_test_game_data(bytes, data).unwrap()
}
fn prepare_planning(s: &mut State) {
    let p = &mut s.manager.players[0].bytes;
    put(p, 4, 100000f32.to_bits());
    put(p, 0xb68, 37);
    put(p, 0xb90, 5);
    p[0xb44..0xb46].copy_from_slice(&6u16.to_le_bytes());
    s.profiles[7][0x36..0x40].fill(1);
    s.profiles[7][0x41] = 1;
    s.profiles[7][0x42] = 12;
    for (i, value) in (1..=10).enumerate() {
        s.profiles[7][0x44 + i * 3] = value;
    }
    let info = s.catalog.row_mut(44).unwrap();
    put(info, 0xc, 2);
    put(info, 0x44, 1);
    put(info, 0x48, 1);
}

#[test]
fn random_block_matches_ordered_real_planner_probes_and_final_player_draw() {
    use planning::Planner;
    use selection::Context;
    let mut s = State::new();
    prepare_planning(&mut s);
    let bytes = planning_image(&[
        (3, 1),
        (7, 2),
        (8, 3),
        (9, 4),
        (10, 5),
        (11, 6),
        (12, 10),
        (13, 11),
        (51, 9),
    ]);
    let image = planning_inputs(&bytes);
    let parameters = crate::building_parameters::BuildingKinds::from_image(&image).unwrap();
    let mut categories = [[0; 380]; 52];
    for id in [3, 51] {
        put(&mut categories[id], 0x78, 2);
    }
    for (id, owner) in [(7, 2), (8, 1), (11, 0)] {
        put(&mut categories[id], 0x78, 1);
        categories[id][5] = owner;
    }
    put(&mut categories[10], 0x78, 2);
    categories[10][0x6c] = 1;
    // These would otherwise be eligible, but kinds 0/10/11 must skip planning.
    for id in [0, 12, 13] {
        put(&mut categories[id], 0x78, 2);
    }
    let residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: vec![],
        accounts: vec![],
    };
    let commodities = [[0; 28]; 32];
    let references = [0x2000, 0x1000];
    let mut manual = Player {
        reference: s.manager.players[0].reference,
        bytes: s.manager.players[0].bytes.clone(),
        auxiliaries: vec![],
    };
    let mut profiles = s.profiles;
    let mut components = [0.; 4];
    let mut counts = [19; 52 * 45];
    let mut identity = 117;
    let mut world = crate::ai_actions::retained::World {
        building_parameters: parameters,
        categories: &categories,
        buildings: &s.buildings,
        catalog: &s.catalog,
        products: &s.products,
        commodities: &commodities,
        residents: &residents,
        player_references: &references,
        player_count: 2,
        category_counts: &mut counts,
        proposal_identity: &mut identity,
        construction_components: &mut components,
        hour: 0,
        mode: 0,
        allowance: 10000,
        affordability_override: false,
        discount: 0.,
        proposal_prior: [0; 104],
    };
    for id in [3, 7, 8, 9, 10, 11, 51] {
        put(&mut manual.bytes, 0xb68, id);
        put(&mut manual.bytes, 0xb90, 44);
        let success = crate::ai_actions::retained::choose(
            &mut manual,
            &mut profiles,
            &image,
            crate::ai_actions::Input {
                execute: 0,
                style_override: 0,
                style: 0,
            },
            &mut crate::ai_actions::Planning::default(),
            &mut world,
            |_, _, _| panic!("unexpected diagnostic"),
        )
        .unwrap();
        assert_eq!(success, id != 10);
        put(&mut manual.bytes, 0xb68, 37);
    }
    assert_eq!(counts, [19; 52 * 45]);
    assert_eq!(identity, 117);
    assert_eq!(
        word(&manual.bytes, 0x224),
        0xcb42a1f3,
        "28 planner draws including cached-edge initialization"
    );
    let seed = word(&manual.bytes, 0x224)
        .wrapping_mul(0x343fd)
        .wrapping_add(0x269ec3);
    put(&mut manual.bytes, 0x224, seed);
    assert_eq!(seed, 0x373c44ea);
    assert_eq!([3, 8, 51][((seed >> 16) & 0x7fff) as usize % 3], 8);
    let mut live_components = [0.; 4];
    {
        let mut planner = planning::World {
            image: &image,
            parameters,
            categories: &categories,
            buildings: &s.buildings,
            catalog: &s.catalog,
            products: &s.products,
            commodities: &commodities,
            residents: &residents,
            components: &mut live_components,
            hour: 0,
            mode: 0,
            allowance: 10000,
            discount: 0.,
            affordability_override: false,
        };
        let mut context = selection::World {
            planner: Some(&mut planner),
            catalog: &s.catalog,
            products: &s.products,
            ownership: &s.ownership,
            buildings: &s.buildings,
            businesses: &mut s.businesses,
        };
        s.script
            .load_with_precision_in(
                crate::x87::Precision::Pc64,
                &mut s.profiles,
                &mut s.manager.players,
                b"result=AiChars[7]:GetRandomBlock(\"44.9\")",
                None,
                0,
                Some(&mut context),
            )
            .unwrap();
        assert_eq!(s.script.runtime().number("result").unwrap(), Some(8.));
        assert_eq!(s.manager.players[0].bytes, manual.bytes);
        put(&mut s.manager.players[0].bytes, 0x224, 7);
        put(&mut s.manager.players[0].bytes, 0x13fc, 0);
        assert_eq!(
            context
                .random_block(
                    &mut s.manager.players[0],
                    &mut s.profiles,
                    &[(0x1000, 1, 0), (0x2000, 0, 0)],
                    44
                )
                .unwrap(),
            8,
            "native owner slots are independent of roster storage order"
        );
        assert_eq!(s.manager.players[0].bytes, manual.bytes);
    }
    assert_eq!(live_components, components);
    assert_eq!(s.profiles, profiles);
    assert_eq!(
        s.businesses,
        vec![[0; 544]; 2],
        "dry runs do not create businesses"
    );

    // Ownership is checked after planning: an empty result still costs all 28 draws.
    for category in &mut categories {
        put(category, 0x78, 0);
    }
    put(&mut s.manager.players[0].bytes, 0x224, 7);
    put(&mut s.manager.players[0].bytes, 0x13fc, 0);
    let mut planner = planning::World {
        image: &image,
        parameters,
        categories: &categories,
        buildings: &s.buildings,
        catalog: &s.catalog,
        products: &s.products,
        commodities: &commodities,
        residents: &residents,
        components: &mut live_components,
        hour: 0,
        mode: 0,
        allowance: 10000,
        discount: 0.,
        affordability_override: false,
    };
    assert_eq!(
        planner
            .random_block(
                &mut s.manager.players[0],
                &mut s.profiles,
                &[(0x2000, 0, 0), (0x1000, 1, 0)],
                44
            )
            .unwrap(),
        -1
    );
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0xcb42a1f3);
    assert_eq!(word(&s.manager.players[0].bytes, 0xb68), 37);
}

#[test]
fn blocked_map_has_no_draws_and_planning_errors_restore_selection() {
    use planning::Planner;
    let mut s = State::new();
    prepare_planning(&mut s);
    let bytes = planning_image(&[]);
    let image = planning_inputs(&bytes);
    let parameters = crate::building_parameters::BuildingKinds::from_image(&image).unwrap();
    let residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: vec![],
        accounts: vec![],
    };
    let categories = [[0; 380]; 52];
    let commodities = [[0; 28]; 32];
    let mut components = [0.; 4];
    {
        let mut planner = planning::World {
            image: &image,
            parameters,
            categories: &categories,
            buildings: &s.buildings,
            catalog: &s.catalog,
            products: &s.products,
            commodities: &commodities,
            residents: &residents,
            components: &mut components,
            hour: 0,
            mode: 0,
            allowance: 10000,
            discount: 0.,
            affordability_override: false,
        };
        assert_eq!(
            planner
                .random_block(
                    &mut s.manager.players[0],
                    &mut s.profiles,
                    &[(0x2000, 0, 0)],
                    44
                )
                .unwrap(),
            -1
        );
        assert_eq!(word(&s.manager.players[0].bytes, 0x224), 7);
        assert_eq!(word(&s.manager.players[0].bytes, 0xb90), 5);
    }
    // Unsupported building kind causes a real quote error after sizing/placement.
    let bytes = planning_image(&[(3, 1)]);
    let image = planning_inputs(&bytes);
    put(s.catalog.row_mut(44).unwrap(), 0xc, 99);
    let mut planner = planning::World {
        image: &image,
        parameters,
        categories: &categories,
        buildings: &s.buildings,
        catalog: &s.catalog,
        products: &s.products,
        commodities: &commodities,
        residents: &residents,
        components: &mut components,
        hour: 0,
        mode: 0,
        allowance: 10000,
        discount: 0.,
        affordability_override: false,
    };
    assert!(
        planner
            .random_block(
                &mut s.manager.players[0],
                &mut s.profiles,
                &[(0x2000, 0, 0)],
                44
            )
            .is_err()
    );
    assert_eq!(word(&s.manager.players[0].bytes, 0xb68), 37);
    assert_eq!(word(&s.manager.players[0].bytes, 0xb90), 44);
}

#[test]
fn housing_selector_runs_during_bootstrap_sync_and_deferred_callbacks() {
    let mut s = State::new();
    prepare_planning(&mut s);
    s.profiles[7][4] = 1;
    let info = s.catalog.row_mut(42).unwrap();
    put(info, 0xc, 1);
    put(info, 0x44, 1);
    put(info, 0x48, 1);
    let bytes = planning_image(&[(3, 1)]);
    let image = planning_inputs(&bytes);
    let parameters = crate::building_parameters::BuildingKinds::from_image(&image).unwrap();
    let mut categories = [[0; 380]; 52];
    put(&mut categories[3], 0x78, 2);
    let residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: vec![],
        accounts: vec![],
    };
    let commodities = [[0; 28]; 32];
    let mut components = [0.; 4];
    let mut planner = planning::World {
        image: &image,
        parameters,
        categories: &categories,
        buildings: &s.buildings,
        catalog: &s.catalog,
        products: &s.products,
        commodities: &commodities,
        residents: &residents,
        components: &mut components,
        hour: 0,
        mode: 0,
        allowance: 10000,
        discount: 0.,
        affordability_override: false,
    };
    s.script
        .initialize(
            &mut Initialization {
                precision: crate::x87::Precision::Pc64,
                profiles: &mut s.profiles,
                manager: &mut s.manager,
                category_counts: &mut [0; 52 * 45],
                chains: &std::array::from_fn(|_| vec![]),
                buildings: &s.buildings,
                businesses: &mut s.businesses,
                catalog: &s.catalog,
                products: &s.products,
                ownership: &s.ownership,
                planner: Some(&mut planner),
                difficulty: 0,
                current_hour: 0,
                count_tick: None,
            },
            br#"
        loaded=AiChars[7]:GetRandomBlock(42)
        function EVENT_LoadHseKeepingTimetable(a) initialized=AiChars[a]:GetRandomBlock(42) end
        function EVENT_LoadBuyBlockTimetable(a) end
        function EVENT_LoadDifficultyVariables(a) end
        function EVENT_LoadBuildTimes(a) end
        function EVENT_LoadScoreData(a) scored=AiChars[7]:GetRandomBlock(42) end
        function EVENTINITIALISE_Run(a) synchronous_init=AiChars[a]:GetRandomBlock(42) end
        function EVENT_Run(a) result=AiChars[a]:GetRandomBlock(42); return 2 end
    "#,
            None,
        )
        .unwrap();
    for name in ["loaded", "initialized", "scored"] {
        assert_eq!(s.script.runtime().number(name).unwrap(), Some(3.));
    }
    // First housing call draws style, cached edge and singleton choice. Later
    // calls draw style and choice only; no weighted-floor draws are made.
    assert_eq!(word(&s.manager.players[0].bytes, 0x224), 0x75c8bedc); // seven draws
    let mut events = crate::script_events::Events::default();
    let mut context = selection::World {
        planner: Some(&mut planner),
        catalog: &s.catalog,
        products: &s.products,
        ownership: &s.ownership,
        buildings: &s.buildings,
        businesses: &mut s.businesses,
    };
    let (before, rest) = s.manager.players.split_at_mut(1);
    let mut players = crate::player_messages::SplitPlayers {
        before,
        current: &mut rest[0],
        after: &mut [],
    };
    s.script
        .trigger_timetable_in(
            &mut events,
            &mut s.profiles,
            &mut players,
            "Run",
            7,
            0,
            Some(&mut context),
        )
        .unwrap();
    assert_eq!(
        s.script.runtime().number("synchronous_init").unwrap(),
        Some(3.)
    );
    assert_eq!(word(&players.before[0].bytes, 0x224), 0x12d24460); // eleven draws
    let pending = events.pending()[0];
    s.script
        .event_host_in(&mut s.profiles, &mut players, 0, Some(&mut context))
        .invoke(pending, &mut events)
        .unwrap();
    assert_eq!(s.script.runtime().number("result").unwrap(), Some(3.));
    assert_eq!(word(&players.before[0].bytes, 0x224), 0xe1d2f5da); // thirteen draws
    assert_eq!(word(&players.before[0].bytes, 0xb68), 37);
    assert_eq!(word(&players.before[0].bytes, 0xb90), 42);
}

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

//! Synthetic queued commands through Runtime::apply and the live Host modal adapter.
use super::*;
use openmt2001::{
    board::Board,
    economy,
    game_data::{
        presentation::{CHARACTER_ART, CharacterArt},
        test_support,
    },
    level_runtime, level_startup, live_commands,
    outcome_notice::{Argument, Call, Field},
    pe::PeImage,
};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn image_bytes() -> Vec<u8> {
    // Inert authored data covering the constructors' tables.
    let mut bytes = vec![0; 0x200200];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    put(&mut bytes, 0xc8, 0x200000);
    put(&mut bytes, 0xcc, 0x200);
    for y in 1..4 {
        for x in 1..3 {
            bytes[0x1368b8 + y * 113 + x] = b'+';
        }
    }
    synthetic_economy::complete_defaults(&mut bytes);
    openmt2001::executable::world::testing::write_catalogs(&mut bytes, 0x1387a0, 0x139980);
    openmt2001::executable::world::testing::write_city_inputs(&mut bytes, 0x1368b8);
    openmt2001::executable::resident_testing::add_inputs(&mut bytes);
    bytes
}

struct Geometry;
impl openmt2001::building_pool::GeometryBinding for Geometry {
    fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
        panic!("outcome must not prepare geometry")
    }
    fn model_height(&mut self, _: u32) -> Result<f32, String> {
        panic!("outcome must not query geometry")
    }
}

fn city(
    image: &PeImage<'_>,
    board: &Board,
) -> (
    level_startup::World,
    level_startup::Roster,
    level_runtime::Population,
) {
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
        openmt2001::resident::Configuration::before_defaults("", &timetable, image).unwrap();
    let creation = openmt2001::startup_rng::Snapshot::from_seed(17)
        .resident_creation(openmt2001::resident::AuxiliaryPool::for_residents());
    let mut world = level_startup::World::fresh(image, board, configuration, creation).unwrap();
    world.objective.kind = 3;
    world.objective.target = 250.;
    let mut roster = level_startup::Roster::new([0; 40]).unwrap();
    for slot in 0..2 {
        let mut bytes = vec![0; 0x224];
        bytes[0x10] = 1;
        bytes[0x1bc] = slot;
        bytes[0x158..0x15b].copy_from_slice(b"Pat");
        roster
            .manager
            .players
            .push(openmt2001::player_manager::Player {
                reference: 0x1000 + u32::from(slot) * 0x1000,
                bytes,
                auxiliaries: vec![],
            });
    }
    roster.status.current_player = 0x1000;
    roster.collect_accounts(&mut world.city).unwrap();
    let population = level_runtime::Population {
        shopping: openmt2001::shopping::Topology::from_runtime(
            &world.buildings,
            &world.categories,
            0x591318,
            board,
        )
        .unwrap(),
        housing: openmt2001::housing::Topology::from_runtime(
            &world.buildings,
            &world.categories,
            0x591318,
        )
        .unwrap(),
        settings: openmt2001::shopping::Settings::from_runtime(
            &world.catalog,
            &world.commodities,
            &world.configuration,
        )
        .unwrap(),
        housing_settings: openmt2001::housing::Settings::from_parameters("", image).unwrap(),
        routes: world.category_routes(board),
        bindings: vec![],
        binding_index: Default::default(),
        chains_scratch: std::array::from_fn(|_| Vec::new()),
        animations: Default::default(),
        animation_settings: openmt2001::resident::ResidentAnimationSettings::from_image(image)
            .unwrap(),
        properties: economy::PropertyIncome {
            owners: [0; 4],
            totals: [0.; 4],
        },
        market: openmt2001::market::Cache {
            dirty: true,
            prices: [0.; 32],
            rent: 0.,
        },
        business_counts: openmt2001::player_metrics::BusinessCounts {
            age: 0,
            values: [0; 6],
        },
    };
    (world, roster, population)
}

fn exercise(player: i32) {
    let bytes = image_bytes();
    // The portrait comes from named data: authored here, first character 302.
    let source = PeImage::parse(&bytes).unwrap();
    let mut data = test_support::session_defaults_for_image(&source);
    test_support::author(
        &mut data,
        CHARACTER_ART,
        CharacterArt {
            badges: [0; 10],
            portraits: [0; 10],
            outcome_portraits: std::array::from_fn(|character| 302 + character as u32),
        },
    );
    let image = PeImage::with_test_game_data(&bytes, data).unwrap();
    let board = Board::from_v14(&image).unwrap();
    let (mut world, mut roster, mut population) = city(&image, &board);
    let mut host = Host::new([0.; 3]);
    host.running = true;
    host.game_active = true;
    host.outcome_callback_seen = true;
    host.outcome_context = Some(10);
    // A retained prompt must not be replaced, cleared or reconfigured on failure.
    human_dialog_ui(&mut host.pending_prompts, 0x43be20, [0; 4], 0, None).unwrap();
    host.pending_prompts[0].dialog.as_mut().unwrap().title = 77;
    let prompts_before = host.pending_prompts.clone();
    let pause_before = world.pause.clone();
    let players_before: Vec<_> = roster
        .manager
        .players
        .iter()
        .map(|p| p.bytes.clone())
        .collect();
    let manager_before = roster.manager.bytes;
    let mut timers = openmt2001::timers::startup_tasks([0; 20]);
    let timers_before = timers.clone();
    let mut queue = live_commands::Queue::default();
    queue
        .submit(
            live_commands::Command::OutcomeNotice { player, reason: 2 },
            100,
            true,
            |_| panic!("outcome must be queued"),
        )
        .unwrap();
    if player < 0 || player >= roster.manager.players.len() as i32 {
        queue
            .submit(
                live_commands::Command::Eliminate { slot: 0 },
                100,
                true,
                |_| panic!("elimination must be queued"),
            )
            .unwrap();
    }
    let mut deck = openmt2001::event_cards::Deck::new([1, 2, 3]);
    let mut utilities = economy::Utilities::new([0; 4]);
    let mut messages = openmt2001::player_messages::Context {
        arena: openmt2001::player_messages::Arena { next: 0x30000000 },
        current_player: roster.status.current_player,
        network: [false; 2],
        prior: [0; 48],
    };
    let mut seen = vec![];
    let mut clocks = [125, 125];
    let mut dispatch = || {
        let mut runtime = live_commands::Runtime {
            city: &mut world.city,
            roster: &mut roster,
            population: &mut population,
            utilities: &mut utilities,
            board: &board,
            event_cards: &mut deck,
            message_context: &mut messages,
        };
        let mut context = live_commands::CommandContext {
            image: &image,
            clock: &mut world.clock,
            accounting_enabled: true,
            notifications: true,
            tutorial_state: 0,
            network_enabled: false,
            network_override: false,
            utility_factor: 1.,
        };
        queue.drain(&mut clocks, |command| {
            runtime.apply(command, &mut context, &mut Geometry, |event| {
                seen.push(event);
                match event {
                    live_commands::Event::OutcomeNotice { .. } => Ok(()),
                    live_commands::Event::Outcome(Call::Timers(change)) => {
                        change.apply(&mut timers);
                        Ok(())
                    }
                    live_commands::Event::Outcome(call) => outcome_ui(
                        call,
                        &mut host.pending_prompts,
                        &mut host.outcome_callback_seen,
                        &mut host.outcome_context,
                    ),
                    other => panic!("unexpected side effect {other:?}"),
                }
            })
        })
    };
    let result = dispatch();
    if !(0..2).contains(&player) {
        let error = result.unwrap_err();
        // A retry reaches the same signed identity and still has no side effects.
        assert_eq!(dispatch().unwrap_err(), error);
        assert!(seen.is_empty());
        host.fail(error.clone());
        assert_eq!(host.failure.as_deref(), Some(error.as_str()));
        assert!(error.contains(&format!("winner {player}, reason 2, roster length 2")));
        assert!(error.contains("objective kind 3, target bits 0x437a0000"));
        assert!(!host.running);
        assert_eq!(host.pending_prompts, prompts_before);
        assert_eq!(host.outcome_context, Some(10));
        assert!(host.outcome_callback_seen);
        assert_eq!(world.pause, pause_before);
        assert!(!world.result_notice);
        assert_eq!(timers, timers_before);
        let snapshot = queue.snapshot().unwrap();
        assert_eq!(snapshot.len(), 2);
        assert_eq!(
            (snapshot[0].1, snapshot[0].2, snapshot[0].3),
            (125, 125, false)
        );
        assert!(
            matches!(snapshot[0].4, live_commands::Command::OutcomeNotice {
            player: retained, reason: 2,
        } if *retained == player)
        );
        assert!(matches!(
            snapshot[1].4,
            live_commands::Command::Eliminate { slot: 0 }
        ));
    } else {
        result.unwrap();
        let own = player == 0;
        let mut name = [0; 96];
        name[..3].copy_from_slice(b"Pat");
        let calls = [
            Call::Show,
            Call::Timeout(30),
            Call::Clear(Field::Title),
            Call::Clear(Field::Body),
            Call::Portrait(302),
            Call::Buttons(1),
            Call::Button {
                index: 0,
                language: 1435,
            },
            Call::Text {
                field: Field::Title,
                language: if own { 0x724 } else { 0x72a },
                argument: Argument::Currency(250),
            },
            Call::Text {
                field: Field::Body,
                language: if own { 0x730 } else { 0x736 },
                argument: if own {
                    Argument::None
                } else {
                    Argument::Name(name)
                },
            },
            Call::Handler {
                callback: Some(0x48b490),
                context: None,
            },
            Call::Handler {
                callback: None,
                context: Some(player as u32),
            },
            Call::Timers(openmt2001::pause::Timers::Suspend),
        ];
        let expected: Vec<_> =
            std::iter::once(live_commands::Event::OutcomeNotice { player, reason: 2 })
                .chain(calls.into_iter().map(live_commands::Event::Outcome))
                .collect();
        assert_eq!(seen, expected);
        assert!(queue.snapshot().unwrap().is_empty());
        assert!(host.failure.is_none());
        assert!(host.running);
        assert_eq!(host.pending_prompts.len(), 2);
        assert_eq!(host.pending_prompts[0], prompts_before[0]);
        let dialog = host.pending_prompts[1].dialog.unwrap();
        assert_eq!(
            (dialog.title, dialog.body),
            if own { (0x724, 0x730) } else { (0x72a, 0x736) }
        );
        assert_eq!((dialog.callback, dialog.context), (0x48b490, player as u32));
        assert_eq!(dialog.timeout_ticks, Some(1500));
        assert_eq!(host.outcome_context, Some(player as u32));
        assert!(host.outcome_callback_seen);
        assert_eq!(world.pause.bytes, [1, 0, 0, 0, 0, 0, 0, 0, 1]);
        assert!(world.result_notice);
        // The terminal callback is armed, but the ending has not started.
        // A stale Options request must not acquire another pause or offer Save.
        let held = world.pause.clone();
        host.options(&mut world.pause, &mut timers, true).unwrap();
        assert_eq!(world.pause, held);
        assert!(host.options_resume.is_none());
        assert!(!host.options_save_allowed(&world.pause, &timers));
        assert_ne!(timers, timers_before);
    }
    assert_eq!(roster.manager.bytes, manager_before);
    assert_eq!(
        roster
            .manager
            .players
            .iter()
            .map(|p| p.bytes.clone())
            .collect::<Vec<_>>(),
        players_before
    );
    assert!(host.game_active);
    assert!(host.result_request.is_none());
    assert!(!host.result_applied && !host.result_completed);
}

#[test]
fn unresolved_tie_command_retains_identity_and_host_dialog() {
    exercise(-1);
}

#[test]
fn out_of_roster_command_retains_identity_and_host_dialog() {
    // 2 is a native slot but outside this live roster; 6 and MAX are outside both.
    for player in [2, 6, i32::MAX, -2] {
        exercise(player);
    }
}

#[test]
fn valid_outcome_command_preserves_host_presentation_order() {
    for player in [0, 1] {
        exercise(player);
    }
}

mod synthetic_economy {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/economy_code.rs"
    ));
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/economy_defaults.rs"
    ));
}

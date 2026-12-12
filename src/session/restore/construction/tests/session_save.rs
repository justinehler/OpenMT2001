//! Synthetic coverage of the shared manual/autosave encoder and load consumers.
use super::*;
use crate::session_save::{
    AutosaveRequest, Input, Output, SaveProjection, SaveRequest, restore_ai_runtime,
    restore_command_queue, verified_modern_presentation_queue,
};

impl crate::traffic::road::runtime::VehicleModels for Geometry {
    fn bind(&mut self, _: u32, _: &mut [u8; 284]) -> Result<(), String> {
        Ok(())
    }
    fn extent(&self, _: &[u8; 284]) -> Result<crate::traffic::road::ModelExtent, String> {
        Ok(crate::traffic::road::ModelExtent { low: 0., high: 1. })
    }
}

fn population(
    city: &crate::level_startup::City,
    image: &crate::pe::PeImage<'_>,
) -> Result<crate::level_runtime::Population, String> {
    let board = crate::board::Board::from_v14(image)?;
    Ok(crate::level_runtime::Population {
        shopping: crate::shopping::Topology::from_runtime(
            &city.buildings,
            &city.categories,
            0x591318,
            &board,
        )?,
        housing: crate::housing::Topology::from_runtime(
            &city.buildings,
            &city.categories,
            0x591318,
        )?,
        settings: crate::shopping::Settings::from_runtime(
            &city.catalog,
            &city.commodities,
            &city.configuration,
        )?,
        housing_settings: crate::housing::Settings::from_parameters("", image)?,
        routes: city.category_routes(&board),
        bindings: vec![],
        binding_index: Default::default(),
        chains_scratch: std::array::from_fn(|_| Vec::new()),
        animations: Default::default(),
        animation_settings: crate::resident::ResidentAnimationSettings::from_image(image)?,
        properties: economy::PropertyIncome {
            owners: [0; 4],
            totals: [0.; 4],
        },
        market: crate::market::Cache {
            dirty: true,
            prices: [0.; 32],
            rent: 0.,
        },
        business_counts: crate::player_metrics::BusinessCounts {
            age: 0,
            values: [0; 6],
        },
    })
}

fn encode(
    world: &mut level_startup::World,
    roster: &mut level_startup::Roster,
    queue: &live_commands::Queue,
    image: &crate::pe::PeImage<'_>,
    autosave: bool,
) -> Result<Vec<u8>, String> {
    encode_with_cards(
        world,
        roster,
        queue,
        image,
        autosave,
        &crate::event_cards::Deck::new([1, 2, 3]),
        None,
    )
}

fn encode_with_cards(
    world: &mut level_startup::World,
    roster: &mut level_startup::Roster,
    queue: &live_commands::Queue,
    image: &crate::pe::PeImage<'_>,
    autosave: bool,
    cards: &crate::event_cards::Deck,
    script_camera: Option<&crate::camera::script_api::State>,
) -> Result<Vec<u8>, String> {
    let population = population(&world.city, image)?;
    let city = &mut world.city;
    let mut runtime = crate::lua4::Runtime::new()?;
    let events = crate::script_events::Events::default();
    let mut catalog = crate::level_catalog::Catalog::default();
    catalog.register(
        crate::level_catalog::Registration {
            id: 200001,
            directory: b"synthetic".to_vec(),
            checksum: 0,
            labels: crate::level_catalog::Labels::Localized {
                title: 0,
                description: 0,
            },
        },
        false,
        true,
    )?;
    let roads = crate::traffic::road::runtime::RoadTraffic::fresh(
        image,
        0,
        [1, 2, 3],
        &mut [0; 284],
        0x100000,
        &mut Geometry,
    )?;
    let transport = crate::traffic::scene::Scene::fresh(image, [1, 2, 3])?;
    let mut lights = [0; 96];
    for i in 0..4 {
        put(&mut lights, i * 24 + 4, 1);
    }
    let mut saved_player_metadata = [[0; 48]; 6];
    for (metadata, player) in saved_player_metadata
        .iter_mut()
        .zip(&roster.manager.players)
    {
        metadata[4..8].copy_from_slice(&player.bytes[0x154..0x158]);
    }
    let projection = SaveProjection {
        script_camera,
        live_commands: queue,
        city,
        clock: &world.clock,
        utilities: &economy::Utilities {
            owners: [0; 4],
            enabled: [false; 4],
            totals: [0.; 4],
        },
        frequency: &crate::timers::CalendarFrequency {
            frequency: 1.,
            calendar_timer: None,
            logic_timer: None,
        },
        timers: &[],
        script_runtime: &mut runtime,
        script_events: &events,
        roster,
        population: &population,
        road_traffic: &roads,
        transport: &transport,
        catalog: &catalog,
        campaign_profile: &None,
        skirmish_map: &None,
        saved_player_metadata: &saved_player_metadata,
        history: &Default::default(),
        random_registry: &crate::player_manager::RandomRegistry {
            process: [1, 2, 3],
            head: 0,
            tail: 0,
        },
        event_cards: cards,
        pulse_lights: &crate::pulse_lights::PulseLights::from_bytes(&lights)?,
        demolition_effects: &crate::demolition_effect::Manager::new(17),
        policy: &crate::session::Policy {
            seed: 17,
            auxiliary_prior_bytes: [0; 284],
        },
        session_option_word: 0,
        difficulty: 0,
        tutorial_state: 0,
        result_present: false,
        script_random_state: 0,
        procedural_random_state: 0,
        credit_random_state: 0,
        particle_random_state: 0,
        allocation_next: 0x100000,
        static_rng_tail_next: 0,
        build_random_state: 17,
        building_selection: [u32::MAX; 2],
    };
    if autosave {
        let mut request = SaveRequest {
            projection: Some(projection),
            image,
        };
        let bytes = request.encode_once([[0; 196]; 2], 1, None, 0)?;
        assert!(request.encode_once([[0; 196]; 2], 1, None, 0).is_err());
        Ok(bytes)
    } else {
        projection.encode(image, [[0; 196]; 2], 1, None, 0)
    }
}

#[test]
fn no_script_camera_activity_keeps_main_save_bytes() -> Result<(), String> {
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes)?,
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named)?;
    for autosave in [false, true] {
        let encode_state = |state: Option<&crate::camera::script_api::State>| {
            let (mut world, mut roster) = world(&image);
            encode_with_cards(
                &mut world,
                &mut roster,
                &live_commands::Queue::default(),
                &image,
                autosave,
                &crate::event_cards::Deck::new([1, 2, 3]),
                state,
            )
        };
        // None is main's existing SaveProjection path; readonly Camera access
        // must not add a field, extension or alter either raw camera record.
        let main = encode_state(None)?;
        let mut state = crate::camera::script_api::State::default();
        state.apply(crate::camera::script_api::Request::Get(
            crate::camera::script_api::Property::X,
        ))?;
        assert_eq!(encode_state(Some(&state))?, main);
    }
    Ok(())
}

#[test]
fn headless_camera_writes_reach_manual_and_autosave_records() -> Result<(), String> {
    use crate::camera::{
        bank::Capture,
        script_api::{Property, Request, State},
    };
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes)?,
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named)?;
    let mut state = State::default();
    state.apply(Request::Set(Property::X, 42.5f32.to_bits()))?;
    state.apply(Request::Set(Property::TargetInertia, 1))?;
    for autosave in [false, true] {
        let (mut world, mut roster) = world(&image);
        let bytes = encode_with_cards(
            &mut world,
            &mut roster,
            &live_commands::Queue::default(),
            &image,
            autosave,
            &crate::event_cards::Deck::new([1, 2, 3]),
            Some(&state),
        )?;
        let saved = SaveFile::parse(&bytes)?.cameras()?.map(|record| *record);
        let mut expected = [[0; 196]; 2];
        expected[0][0x34..0x38].copy_from_slice(&42.5f32.to_le_bytes());
        expected[0][0x71] = 1;
        assert_eq!(saved, expected);
        let mut restored = State::default();
        restored.restore_values(Capture::from_records(saved));
        assert_eq!(restored.apply(Request::Get(Property::X))?, Some(42.5));
        assert_eq!(
            restored.apply(Request::Get(Property::TargetInertia))?,
            Some(1.)
        );
    }
    Ok(())
}

fn late_game_ai_allocations_round_trip(
    ownership_rows: usize,
    liquidation_rows: u32,
) -> Result<(), String> {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named)?;
    for autosave in [false, true] {
        for has_auction in [false, true] {
            let (mut world, mut roster) = world(&image);
            // List1 may contain repeated business IDs: the original insertion
            // guard checks list0, even for secondary-list insertions.
            let rows = (0..ownership_rows)
                .map(|i| {
                    let mut row = [0; 28];
                    row[0] = 1;
                    put(&mut row, 4, (i % 600) as u32);
                    put(&mut row, 8, i as u32);
                    put(&mut row, 24, !(i as u32));
                    row
                })
                .collect();
            roster.ai_ownership.lists.insert(0x200000, rows);
            for i in 0..liquidation_rows {
                let mut row = [0; 12];
                put(&mut row, 0, 100 + i);
                put(&mut row, 4, 1);
                put(&mut row, 8, i);
                roster.liquidation_targets.insert(0x100000 + i * 12, row);
            }
            world.city.ai_demand.rows[32][263] = 0xa5;
            world.city.ai_demand.ready = 1;
            let bytes = encode(
                &mut world,
                &mut roster,
                &live_commands::Queue::default(),
                &image,
                autosave,
            )?;
            let save = SaveFile::parse(&bytes)?;
            let extension = crate::save::extension::Extension::parse(&save)?
                .ok_or("synthetic save missing extension")?;
            let mut loaded = level_startup::Roster::new([0; 40])?;
            let mut demand = crate::ai_demand::State::default();
            // Ordinary loads must accept the same bytes before rebuilding AI
            // state; auction continuations also retain the exact allocations.
            restore_ai_runtime(
                &mut loaded,
                &mut demand,
                extension.required(6)?,
                has_auction,
            )?;
            if has_auction {
                assert_eq!(loaded.ai_ownership.lists, roster.ai_ownership.lists);
                assert_eq!(loaded.liquidation_targets, roster.liquidation_targets);
                assert_eq!(demand.rows, world.city.ai_demand.rows);
                assert_eq!(demand.ready, world.city.ai_demand.ready);
            } else {
                assert!(loaded.ai_ownership.lists.is_empty());
                assert!(loaded.liquidation_targets.is_empty());
                assert_eq!(demand.rows, [[0; 264]; 33]);
                assert_eq!(demand.ready, 0);
            }
        }
    }
    Ok(())
}

#[test]
fn late_game_liquidation_allocations_round_trip_through_manual_and_autosave() -> Result<(), String>
{
    // Keep the two reported bounds independent: ownership is read first and
    // could otherwise mask a regression in the liquidation count validation.
    late_game_ai_allocations_round_trip(0, 13)
}

#[test]
fn late_game_ownership_allocations_round_trip_through_manual_and_autosave() -> Result<(), String> {
    for count in [601, usize::from(u16::MAX)] {
        late_game_ai_allocations_round_trip(count, 0)?;
    }
    Ok(())
}

#[test]
fn late_game_ai_allocations_round_trip_through_manual_and_autosave() -> Result<(), String> {
    late_game_ai_allocations_round_trip(601, 13)
}

#[test]
fn malformed_ai_allocations_remain_load_errors() -> Result<(), String> {
    let mut roster = level_startup::Roster::new([0; 40])?;
    let mut demand = crate::ai_demand::State::default();
    let mut prefix = Output(vec![]);
    prefix.blob(&vec![0; roster.profiles.len() * 0x650])?;
    prefix.blob(&vec![0; roster.category_counts.len() * 4])?;
    prefix.word(0);
    let record = |lists: &[(u32, &[u8])], targets: &[(u32, [u8; 12])]| {
        let mut out = Output(prefix.0.clone());
        out.word(lists.len() as u32);
        for (reference, bytes) in lists {
            out.word(*reference);
            out.blob(bytes)?;
        }
        out.word(targets.len() as u32);
        for (reference, row) in targets {
            out.word(*reference);
            out.0.extend_from_slice(row);
        }
        out.0.extend_from_slice(&[0; 33 * 264 + 4]);
        Ok::<_, String>(out.0)
    };
    let too_many = vec![0; (usize::from(u16::MAX) + 1) * 28];
    for (bytes, error) in [
        (
            record(&[(1, &[0; 27])], &[])?,
            "V2 AI ownership list invalid",
        ),
        (
            record(&[(1, &too_many)], &[])?,
            "V2 AI ownership list invalid",
        ),
        (
            record(&[(1, &[0; 28]), (1, &[0; 28])], &[])?,
            "duplicate V2 ownership reference",
        ),
        (
            record(&[], &[(1, [0; 12]), (1, [0; 12])])?,
            "duplicate V2 liquidation reference",
        ),
    ] {
        for has_auction in [false, true] {
            assert_eq!(
                restore_ai_runtime(&mut roster, &mut demand, &bytes, has_auction),
                Err(error.into()),
            );
        }
    }
    let mut bytes = record(&[], &[])?;
    let mut input = Input::new(&bytes);
    input.blob()?;
    input.blob()?;
    input.word()?;
    input.word()?;
    let count_at = input.position();
    put(&mut bytes, count_at, u32::MAX);
    assert_eq!(
        restore_ai_runtime(&mut roster, &mut demand, &bytes, true),
        Err("V2 liquidation target count invalid".into()),
    );
    let bytes = record(&[(1, &[0; 28])], &[(2, [0; 12])])?;
    // Every partial payload, including partial rows, must be rejected.
    for end in 0..bytes.len() {
        assert!(restore_ai_runtime(&mut roster, &mut demand, &bytes[..end], true).is_err());
    }
    Ok(())
}

#[test]
fn manual_and_autosave_resume_due_construction_once_in_saved_order() {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named).unwrap();
    for autosave in [false, true] {
        for (domain, outer, inner) in [
            (ClockDomain::Total, 100, 100),
            (ClockDomain::Normal, 79, 90),
            (ClockDomain::Total, u32::MAX, 0),
        ] {
            for reverse in [false, true] {
                let (mut world, mut roster) = world(&image);
                let mut commands = vec![build(), demolish()];
                if reverse {
                    commands.reverse();
                }
                let mut queue = live_commands::Queue::default();
                for command in commands {
                    queue.restore_queued(command, domain, outer, inner, false);
                }
                queue.restore_queued(build(), ClockDomain::Total, 200, 200, false);
                // Save publication is independent of ordinary pause owners.
                world.pause.bytes[0] = 1;
                let bytes = encode(&mut world, &mut roster, &queue, &image, autosave).unwrap();
                assert_eq!(
                    world.pending_world.count, 0,
                    "encoding must not execute work"
                );
                assert_eq!(world.ledgers.players[0].cash, 10000.);
                assert_eq!(world.pause.bytes[0], 1);
                let save = SaveFile::parse(&bytes).unwrap();
                let deferred = verified_modern_presentation_queue(&save).unwrap();
                let clock = save.clock().unwrap();
                let mut native_queue = live_commands::Queue::default();
                for ((event, section), defer) in save
                    .scheduled()
                    .unwrap()
                    .iter()
                    .zip(save.sections.iter().filter(|s| s.tag == 0x4000))
                    .zip(deferred)
                {
                    // Use the same native decoder and queue restoration as
                    // Session load; no construction callback may run here.
                    decode(&save, event, section.offset, &clock, defer)
                        .unwrap()
                        .unwrap()
                        .restore(&mut native_queue, |_| {
                            panic!("modern action applied during native preparation")
                        })
                        .unwrap();
                }
                assert_eq!(native_queue.snapshot().unwrap().len(), 3);
                let extension = crate::save::extension::Extension::parse(&save)
                    .unwrap()
                    .unwrap();
                // Same replacement used by Session::restore_v2_extension.
                native_queue = restore_command_queue(extension.required(9).unwrap()).unwrap();
                let snapshot = native_queue.snapshot().unwrap();
                assert_eq!(
                    snapshot.iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(),
                    if matches!(domain, ClockDomain::Normal) {
                        vec![(200, 200), (outer, inner), (outer, inner)]
                    } else {
                        vec![(outer, inner), (outer, inner), (200, 200)]
                    }
                );
                let mut postings = Vec::new();
                let mut count = 0;
                native_queue
                    .drain(&mut [100, 80], |command| {
                        count += 1;
                        apply(
                            command,
                            &mut world.city,
                            &mut roster,
                            &world.clock,
                            &image,
                            &mut Geometry,
                            Some(&mut postings),
                        )
                    })
                    .unwrap();
                assert_eq!(count, 2);
                assert_eq!(world.pending_world.count, 2);
                assert_eq!(world.ledgers.players[0].cash, 9900.);
                assert_eq!(
                    postings
                        .iter()
                        .filter_map(crate::session::restore::Presentation::posting)
                        .map(|p| p.amount)
                        .collect::<Vec<_>>(),
                    [-10., -30., -20., -40.]
                );
                let pending: Vec<_> = world
                    .pending_world
                    .records
                    .iter()
                    .filter(|r| r[2] != 0)
                    .map(|r| (r[1], r[2]))
                    .collect();
                assert_eq!(
                    pending,
                    if reverse {
                        vec![(0, 2), (1, 1)]
                    } else {
                        vec![(1, 1), (0, 2)]
                    }
                );
                native_queue
                    .drain(&mut [101, 81], |_| panic!("due action replayed"))
                    .unwrap();
                assert_eq!(native_queue.snapshot().unwrap().len(), 1);
            }
        }
    }
}

#[test]
fn manual_and_autosave_resume_due_business_actions_once_in_saved_order() {
    let image_bytes = business_image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named).unwrap();
    for autosave in [false, true] {
        for kind in [0x11, 0x12, 0x15] {
            for (domain, outer, inner) in [
                (ClockDomain::Total, 100, 100),
                (ClockDomain::Normal, 79, 90),
                (ClockDomain::Total, u32::MAX, 0),
            ] {
                for reverse in [false, true] {
                    let (mut world, mut roster) = world(&image);
                    let info = world.catalog.info.row_mut(42).unwrap();
                    put(info, 0xc, 1);
                    put(info, 0x54, 3);
                    put(&mut world.buildings[0], 0x24, 1);
                    // The live consumer rebuilds topology from bound entrances.
                    put(&mut world.buildings[0], 0x220, 1);
                    if kind == 0x15 {
                        let mut buyer = crate::player_manager::Player {
                            reference: 0x2000,
                            bytes: roster.manager.players[0].bytes.clone(),
                            auxiliaries: vec![],
                        };
                        buyer.bytes[0x1bc] = 1;
                        roster.manager.players.push(buyer);
                        roster.collect_accounts(&mut world.city).unwrap();
                        world.categories[0][5] = 2;
                        put(&mut world.buildings[0], 0x1c, 0);
                        put(&mut world.buildings[0], 0x38, 11f32.to_bits());
                        world.buildings[0][0x2d] = 1;
                        let business = &mut world.ledgers.businesses[0];
                        put(business, 0, 1);
                        business[8..10].copy_from_slice(&0u16.to_le_bytes());
                        business[10] = 1;
                        business[0x21c] = 1;
                    }
                    let action = match kind {
                        0x11 => Command::Open(crate::business_open::Command {
                            kind: 42,
                            building: 0,
                            owner: 1,
                            stock_argument: 0,
                        }),
                        0x12 => convert(42),
                        _ => Command::Takeover(crate::business_takeover::Command { building: 0 }),
                    };
                    let mut commands = vec![action.clone(), build()];
                    if reverse {
                        commands.reverse();
                    }
                    let mut queue = live_commands::Queue::default();
                    for command in commands {
                        queue.restore_queued(command, domain, outer, inner, false);
                    }
                    queue.restore_queued(action, ClockDomain::Total, 200, 200, false);
                    world.pause.bytes[0] = 1;
                    let bytes = encode(&mut world, &mut roster, &queue, &image, autosave).unwrap();
                    assert_eq!(world.ledgers.players[0].cash, 10000.);
                    assert_eq!(world.pending_world.count, 0);
                    assert_eq!(world.pause.bytes[0], 1);
                    let save = SaveFile::parse(&bytes).unwrap();
                    let deferred = verified_modern_presentation_queue(&save).unwrap();
                    assert_eq!(deferred.iter().filter(|&&defer| defer).count(), 2);
                    let clock = save.clock().unwrap();
                    let mut restored = live_commands::Queue::default();
                    for ((event, section), defer) in save
                        .scheduled()
                        .unwrap()
                        .iter()
                        .zip(save.sections.iter().filter(|s| s.tag == 0x4000))
                        .zip(deferred)
                    {
                        decode(&save, event, section.offset, &clock, defer)
                            .unwrap()
                            .unwrap()
                            .restore(&mut restored, |_| {
                                panic!("modern business action ran during native preparation")
                            })
                            .unwrap();
                    }
                    assert_eq!(restored.snapshot().unwrap().len(), 3);
                    let extension = crate::save::extension::Extension::parse(&save)
                        .unwrap()
                        .unwrap();
                    // Session::restore_v2_extension replaces the native queue.
                    restored = restore_command_queue(extension.required(9).unwrap()).unwrap();
                    let snapshot = restored.snapshot().unwrap();
                    let due = snapshot
                        .iter()
                        .filter(|row| row.1 != 200)
                        .map(|row| (row.1, row.2))
                        .collect::<Vec<_>>();
                    assert_eq!(due, [(outer, inner); 2]);
                    let board = crate::board::Board::from_v14(&image).unwrap();
                    let mut population = population(&world.city, &image).unwrap();
                    let mut utilities = economy::Utilities::new([0; 4]);
                    let mut messages = crate::player_messages::Context {
                        arena: crate::player_messages::Arena { next: 0x30000000 },
                        current_player: roster.status.current_player,
                        network: [false; 2],
                        prior: [0; 48],
                    };
                    let mut cards = crate::event_cards::Deck::new([1, 2, 3]);
                    let mut runtime = live_commands::Runtime {
                        city: &mut world.city,
                        roster: &mut roster,
                        population: &mut population,
                        utilities: &mut utilities,
                        message_context: &mut messages,
                        event_cards: &mut cards,
                        board: &board,
                    };
                    let mut context = live_commands::CommandContext {
                        image: &image,
                        clock: &mut world.clock,
                        accounting_enabled: false,
                        notifications: false,
                        tutorial_state: 0,
                        network_enabled: false,
                        network_override: false,
                        utility_factor: 0.,
                    };
                    let mut postings = vec![];
                    let mut pending_counts = vec![];
                    restored
                        .drain(&mut [100, 80], |command| {
                            runtime.apply(command, &mut context, &mut Geometry, |event| {
                                if let Event::AccountPosted(posting) = event
                                    && posting.player == 0
                                    && posting.amount != 0.
                                {
                                    postings.push(posting.amount);
                                }
                                Ok(())
                            })?;
                            pending_counts.push(runtime.city.pending_world.count);
                            Ok(())
                        })
                        .unwrap();
                    assert_eq!(pending_counts, if reverse { [1, 1] } else { [0, 1] });
                    assert_eq!(runtime.population.business_counts.age, 100);
                    let mut expected = vec![-10., -30., -20., -40.];
                    let action_amount = match kind {
                        0x11 => 0.,
                        0x12 => -conversion_quote(3),
                        _ => 11.,
                    };
                    if action_amount != 0. {
                        expected.insert(if reverse { 4 } else { 0 }, action_amount);
                    }
                    assert_eq!(postings, expected);
                    assert_eq!(runtime.city.ledgers.players[0].cash, 9900. + action_amount);
                    let business = crate::player_manager::word(&runtime.city.buildings[0], 0x1c);
                    if kind == 0x15 {
                        assert_eq!(runtime.city.buildings[0][0x2d], 2);
                        assert_eq!(runtime.city.ledgers.businesses[business as usize][10], 2);
                        assert_eq!(runtime.city.ledgers.players[1].cash, 9989.);
                    } else {
                        assert_eq!(
                            crate::player_manager::word(
                                &runtime.city.ledgers.businesses[business as usize],
                                4
                            ),
                            42
                        );
                    }
                    restored
                        .drain(&mut [101, 81], |_| panic!("business action replayed"))
                        .unwrap();
                    assert_eq!(restored.snapshot().unwrap().len(), 1);
                    assert_eq!(runtime.population.business_counts.age, 100);
                }
            }
        }
    }
}

#[test]
fn unsupported_due_outcomes_elimination_and_auction_commands_stay_save_errors() {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named).unwrap();
    for autosave in [false, true] {
        let (mut world, mut roster) = world(&image);
        for kind in [0x09, 0x0a, 0x1d, 0x1e, 0x1f, 0x20, 0x27, 0x28, 0x29, 0x2a] {
            let command = match kind {
                0x09 => Command::OutcomeNotice {
                    player: 0,
                    reason: 0,
                },
                0x0a => Command::Eliminate { slot: 0 },
                _ => {
                    let mut descriptor = [0; 52];
                    put(&mut descriptor, 4, kind);
                    Command::Auction { descriptor }
                }
            };
            for due in [100, 200] {
                let mut queue = live_commands::Queue::default();
                queue.restore_queued(command.clone(), ClockDomain::Total, due, due, false);
                let result = encode(&mut world, &mut roster, &queue, &image, autosave);
                if due == 100 {
                    assert!(
                        result
                            .unwrap_err()
                            .contains(&format!("Cannot save due-now command {kind:02x}"))
                    );
                } else {
                    assert_eq!(
                        verified_modern_presentation_queue(
                            &SaveFile::parse(&result.unwrap()).unwrap()
                        )
                        .unwrap(),
                        [false]
                    );
                }
            }
        }
    }
}

#[test]
fn event_cards_keep_runtime_admission_for_manual_and_autosave() {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named).unwrap();
    for autosave in [false, true] {
        let (mut world, mut roster) = world(&image);
        for due in [100, 200] {
            let mut queue = live_commands::Queue::default();
            queue.restore_queued(
                Command::EventCard(crate::event_cards::lifecycle::Command {
                    card: 0,
                    player: 0,
                    target: -1,
                }),
                ClockDomain::Total,
                due,
                due,
                false,
            );
            let bytes = encode(&mut world, &mut roster, &queue, &image, autosave).unwrap();
            assert_eq!(
                verified_modern_presentation_queue(&SaveFile::parse(&bytes).unwrap()).unwrap(),
                [due == 100]
            );
        }
    }
}

mod continuation;

#[test]
fn ended_local_player_cannot_write_manual_or_autosave() -> Result<(), String> {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes)?,
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named)?;
    for autosave in [false, true] {
        for size in [0x224, 0x1e50] {
            let (mut world, mut roster) = world(&image);
            let player = &mut roster.manager.players[0];
            player.bytes.resize(size, 0);
            player.bytes[0x10] = 0;
            put(&mut player.bytes, 0x154, 2);
            let Err(error) = encode(
                &mut world,
                &mut roster,
                &live_commands::Queue::default(),
                &image,
                autosave,
            ) else {
                panic!("an ended local game must not produce a save");
            };
            assert_eq!(
                error,
                "Saving after the local player's game has ended is unavailable"
            );
        }
    }
    Ok(())
}

#[test]
fn result_notice_blocks_save_before_the_ending_or_local_elimination() -> Result<(), String> {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes)?,
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named)?;
    for autosave in [false, true] {
        let (mut world, mut roster) = world(&image);
        world.city.result_notice = true;
        assert_eq!(
            encode(
                &mut world,
                &mut roster,
                &live_commands::Queue::default(),
                &image,
                autosave
            ),
            Err(crate::session_save::ENDED_GAME_SAVE_ERROR.into())
        );
    }
    Ok(())
}

//! A held local planner node through the live scheduler and population passes.
use super::*;

fn autosave(
    city: &mut level_startup::City,
    clock: &crate::clock::Clock,
    population: &level_runtime::Population,
    roster: &mut level_startup::Roster,
    queue: &live_commands::Queue,
    image: &crate::pe::PeImage<'_>,
    interface_mode: u32,
) -> std::result::Result<Vec<u8>, String> {
    use crate::session_save::{AutosaveRequest, SaveProjection, SaveRequest};
    let mut script_runtime = crate::lua4::Runtime::new()?;
    let mut catalog = crate::level_catalog::Catalog::default();
    catalog.register(
        crate::level_catalog::Registration {
            id: 0,
            directory: b"SYNTHETIC".to_vec(),
            checksum: 0,
            labels: crate::level_catalog::Labels::Literal {
                title: vec![],
                description: vec![],
            },
        },
        false,
        true,
    )?;
    let roads = empty_roads(image);
    let transport = crate::traffic::scene::Scene::fresh(image, [0; 3])?;
    let mut light_bytes = [0; 96];
    for row in light_bytes.as_chunks_mut::<24>().0 {
        put(row, 4, 1);
    }
    let lights = crate::pulse_lights::PulseLights::from_bytes(&light_bytes)?;
    let mut request = SaveRequest {
        image,
        projection: Some(SaveProjection {
            script_camera: None,
            city,
            clock,
            population,
            roster,
            live_commands: queue,
            script_events: &crate::script_events::Events::default(),
            script_runtime: &mut script_runtime,
            utilities: &economy::Utilities::new([0; 4]),
            frequency: &crate::timers::CalendarFrequency {
                frequency: 1.,
                calendar_timer: None,
                logic_timer: None,
            },
            timers: &[],
            road_traffic: &roads,
            transport: &transport,
            catalog: &catalog,
            campaign_profile: &None,
            skirmish_map: &None,
            saved_player_metadata: &[[0; 48]; 6],
            history: &crate::player_history::State::default(),
            random_registry: &player_manager::RandomRegistry {
                process: [0; 3],
                head: 0,
                tail: 0,
            },
            event_cards: &crate::event_cards::Deck::new([17, 214013, 2531011]),
            pulse_lights: &lights,
            demolition_effects: &crate::demolition_effect::Manager::new(0),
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
            allocation_next: 0x10000,
            static_rng_tail_next: 0,
            build_random_state: 0,
            building_selection: [0; 2],
        }),
    };
    request.encode_once([[0; 196]; 2], 1, None, interface_mode)
}

#[test]
fn held_preview_survives_two_days_of_session_ticks_without_adding_population_or_businesses() {
    let mut bytes = image_bytes();
    // An authored developable category makes the saved vacant-area cache
    // distinguish the editing footprint from the indexed city.
    bytes[0x5385a4 - 0x400000 + 0x200] = 1;
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.world.settings.itchy_counter = 1;
    ready_building(&mut session, 0, 1);
    put(&mut session.world.buildings[0], 0x1c, 0);
    put(&mut session.world.buildings[0], 0x24, 1);
    put(&mut session.world.buildings[0], 0x220, 1);
    crate::building_pool::append_category(
        &mut session.world.city.categories[7],
        &mut session.world.city.buildings,
        0,
        0x591318,
    )
    .unwrap();
    let residence = &mut session.world.ledgers.businesses[0];
    put(residence, 0, 1);
    put(residence, 4, 1);
    put(residence, 0x20c, u32::MAX);
    residence[8..10].fill(0);
    residence[0xa] = 1;
    residence[0xe..0x10].copy_from_slice(&4u16.to_le_bytes());
    residence[0x21c] = 1;
    session.controls.network_enabled = false;
    session.world.clock.calendar = [23, 0, 0, 23, 0];
    session.world.clock.timing = [624, 624, 624, 14999, 0, 1];
    let command = crate::construction::Command {
        category: 0,
        rectangle: [0, 0, 1, 1],
        height: 3,
        kind: 1,
        business: 1,
        variation: 0,
        quality: 0,
        owner: 1,
        components: [0.; 4],
    };
    let vacant_range = crate::ai_space::area_range(&session.world.categories[0]);
    crate::construction_preview::reserve(
        &mut session.world.city.categories,
        &mut session.world.city.buildings,
        &command,
        35.,
    )
    .unwrap();
    crate::ai_space::refresh_all(
        &mut session.world.city.category_footprints,
        &session.world.city.categories,
        &image,
    )
    .unwrap();
    assert_ne!(session.world.category_footprints[0], vacant_range);
    session
        .population
        .refresh_city(&session.world.city, &board)
        .unwrap();
    let residents = session.world.ledgers.residents.active_count;
    let business_count = |city: &level_startup::City| {
        city.ledgers
            .businesses
            .iter()
            .filter(|row| row[0x21c] != 0)
            .count()
    };
    let businesses = business_count(&session.world.city);
    assert_eq!(businesses, 1);
    let mut hours = 0;
    let mut autosaves = 0;
    let mut daily_passes = 0;
    let mut utilities = economy::Utilities::new([0; 4]);
    for _ in 0..(48 * 625) {
        let world = &mut session.world;
        let population = &mut session.population;
        let roster = &mut session.roster;
        let queue = &session.queue;
        scheduler::advance(
            &mut world.clock,
            &mut session.controls,
            |event, clock, _| {
                match event {
                    scheduler::Event::Residents => population.tick_residents(
                        &mut world.city,
                        clock.timing[0],
                        clock.hour(),
                        false,
                        &mut Vec::new(),
                        |_, _, _, _| Err("unexpected synthetic resident helper".into()),
                    )?,
                    scheduler::Event::Animations => population
                        .advance_animations(&mut world.city, |_, _, _| {
                            Err("unexpected synthetic animation".into())
                        })?,
                    scheduler::Event::AdvanceHour => {
                        hours += 1;
                        population.advance_hour(
                            clock,
                            &mut world.city,
                            &mut level_runtime::HourlyContext {
                                board: &board,
                                calendar: crate::clock::Controls {
                                    years_per_day: 0,
                                    suppress_rollover_query: false,
                                    rollover_events_enabled: false,
                                    autosave_disabled: false,
                                },
                                hourly: crate::hourly::Controls {
                                    suppressed: false,
                                    world_mode: 1,
                                    before_six_sound: 0,
                                    network_enabled: false,
                                    network_override: false,
                                },
                                utilities: &mut utilities,
                            },
                            |event, clock, city, population, _| {
                                if event
                                    == level_runtime::CalendarEvent::Clock(
                                        crate::clock::Event::Autosave,
                                    )
                                {
                                    autosaves += 1;
                                    let before = city.buildings.clone();
                                    let categories = city.categories;
                                    let ranges = city.category_footprints;
                                    let bytes = autosave(
                                        city, clock, population, roster, queue, &image, 0,
                                    )?;
                                    let saved = crate::save::SaveFile::parse(&bytes)?;
                                    assert_eq!(saved.buildings()?.len(), 1);
                                    let extension =
                                        crate::save::extension::Extension::parse(&saved)?.unwrap();
                                    assert_eq!(extension.required(4)?.len(), 600 * 916);
                                    let economy = extension.required(12)?;
                                    let saved_ranges = &economy[economy.len() - 52 * 8..];
                                    assert_eq!(&saved_ranges[..4], &vacant_range[0].to_le_bytes());
                                    assert_eq!(&saved_ranges[4..8], &vacant_range[1].to_le_bytes());
                                    assert_eq!(city.buildings, before);
                                    assert_eq!(city.category_footprints, ranges);
                                    // Native serialization updates category ID scratch words.
                                    assert_eq!(&city.categories[0][..12], &categories[0][..12]);
                                    assert_eq!(&city.categories[0][0x9c..], &categories[0][0x9c..]);
                                    assert!(
                                        autosave(city, clock, population, roster, queue, &image, 1)
                                            .is_err()
                                    );
                                    assert_eq!(city.buildings, before);
                                    assert_eq!(city.category_footprints, ranges);
                                }
                                if event
                                    == level_runtime::CalendarEvent::Hourly(
                                        crate::hourly::Event::Script {
                                            name: crate::game_data::ai::HourlyCallback::Day,
                                            argument: 0,
                                        },
                                    )
                                {
                                    daily_passes += 1;
                                }
                                Ok(false)
                            },
                        )?;
                    }
                    _ => {}
                }
                Ok(0)
            },
        )
        .unwrap();
        assert_eq!(world.buildings.len(), 601);
        assert_eq!(world.ledgers.residents.active_count, residents);
        assert_eq!(business_count(&world.city), businesses);
        assert_eq!(crate::player_manager::word(&world.categories[0], 8), 1);
    }
    assert_eq!(hours, 48);
    assert_eq!(autosaves, 2);
    assert_eq!(session.world.clock.calendar[4], 2);
    // Both morning finance and evening housing must have run with the node held.
    assert_eq!(session.world.clock.hour(), 23);
    assert_eq!(daily_passes, 2);
    crate::construction_preview::take(
        &mut session.world.city.categories,
        &mut session.world.city.buildings,
    )
    .unwrap();
    session
        .population
        .refresh_city(&session.world.city, &board)
        .unwrap();
    assert_eq!(session.world.buildings.len(), 600);
}

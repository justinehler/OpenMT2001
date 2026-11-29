//! A held local planner node through the live scheduler and population passes.
use super::*;

#[test]
fn held_preview_survives_two_days_of_session_ticks_without_adding_population_or_businesses() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    crate::construction_preview::reserve(
        &mut session.world.city.categories,
        &mut session.world.city.buildings,
        &command,
        35.,
    )
    .unwrap();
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
                            |event, _, _, _, _| {
                                if event
                                    == level_runtime::CalendarEvent::Clock(
                                        crate::clock::Event::Autosave,
                                    )
                                {
                                    autosaves += 1;
                                }
                                if event
                                    == level_runtime::CalendarEvent::Hourly(
                                        crate::hourly::Event::Script {
                                            name: 0x5414f0,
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

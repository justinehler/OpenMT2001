//! Synthetic coverage of the shared manual/autosave encoder and load consumers.
use super::*;
use crate::session_save::{
    AutosaveRequest, SaveProjection, SaveRequest, restore_command_queue,
    verified_modern_presentation_queue,
};

impl crate::traffic::road::runtime::VehicleModels for Geometry {
    fn bind(&mut self, _: u32, _: &mut [u8; 284]) -> Result<(), String> {
        Ok(())
    }
    fn extent(&self, _: &[u8; 284]) -> Result<crate::traffic::road::ModelExtent, String> {
        Ok(crate::traffic::road::ModelExtent { low: 0., high: 1. })
    }
}

fn encode(
    world: &mut level_startup::World,
    roster: &mut level_startup::Roster,
    queue: &live_commands::Queue,
    image: &crate::pe::PeImage<'_>,
    autosave: bool,
) -> Result<Vec<u8>, String> {
    let board = crate::board::Board::from_v14(image)?;
    let city = &mut world.city;
    let population = crate::level_runtime::Population {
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
    };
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
    let projection = SaveProjection {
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
        saved_player_metadata: &[[0; 48]; 6],
        history: &Default::default(),
        random_registry: &crate::player_manager::RandomRegistry {
            process: [1, 2, 3],
            head: 0,
            tail: 0,
        },
        event_cards: &crate::event_cards::Deck::new([1, 2, 3]),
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
fn manual_and_autosave_resume_due_construction_once_in_saved_order() {
    let image_bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&image_bytes).unwrap();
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
                    postings.iter().map(|p| p.amount).collect::<Vec<_>>(),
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
fn event_card_stays_an_explicit_save_error_but_future_card_is_retained() {
    let image_bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&image_bytes).unwrap();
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
            let result = encode(&mut world, &mut roster, &queue, &image, autosave);
            if due == 100 {
                assert!(
                    result
                        .unwrap_err()
                        .contains("Cannot save due-now command 1a")
                );
            } else {
                assert_eq!(
                    verified_modern_presentation_queue(&SaveFile::parse(&result.unwrap()).unwrap())
                        .unwrap(),
                    [false]
                );
            }
        }
    }
}

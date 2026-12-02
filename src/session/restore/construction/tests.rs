use super::*;
use crate::{economy, level_startup, resident, save::writer};

pub(in crate::session::restore) fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

pub(in crate::session::restore) fn image_bytes() -> Vec<u8> {
    let mut bytes = vec![0; 0x200200];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    put(&mut bytes, 0xb8 + 16, 0x200000);
    put(&mut bytes, 0xb8 + 20, 0x200);
    // A synthetic intersection permits the normal World constructor. No
    // original map data or price tables are retained. Discovery instructions
    // are authored below, one instruction at a time.
    for y in 1..4 {
        for x in 1..3 {
            bytes[0x1368b8 + y * 113 + x] = b'+';
        }
    }
    synthetic_economy::complete_defaults(&mut bytes);
    crate::executable::world::testing::write_catalogs(&mut bytes, 0x1387a0, 0x139980);
    crate::game_data::cards::seed_fixture(&mut bytes, 0x134408);
    crate::executable::world::testing::write_city_inputs(&mut bytes, 0x1368b8);
    crate::executable::resident_testing::add_inputs(&mut bytes);
    bytes
}

struct Geometry;
impl crate::building_pool::GeometryBinding for Geometry {
    fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
        Ok(())
    }
    fn model_height(&mut self, _: u32) -> Result<f32, String> {
        Ok(10.)
    }
}

pub(in crate::session::restore) fn world(
    image: &crate::pe::PeImage<'_>,
) -> (level_startup::World, level_startup::Roster) {
    let board = crate::board::Board::from_v14(image).unwrap();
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
    let configuration = resident::Configuration::before_defaults("", &timetable, image).unwrap();
    let creation = crate::startup_rng::Snapshot::from_seed(17)
        .resident_creation(resident::AuxiliaryPool::for_residents());
    let mut world = level_startup::World::fresh(image, &board, configuration, creation).unwrap();
    let mut roster = level_startup::Roster::new([0; 40]).unwrap();
    let mut bytes = vec![0; 0x224];
    put(&mut bytes, 4, 10000f32.to_bits());
    bytes[0x10] = 1;
    roster.manager.players.push(crate::player_manager::Player {
        reference: 0x1000,
        bytes,
        auxiliaries: vec![],
    });
    roster.status.current_player = 0x1000;
    roster.collect_accounts(&mut world.city).unwrap();
    world.clock.timing = [100, 80, 0, 0, 0, 1];
    // One completed vacant building; the due construction will get slot1.
    world.buildings[0][0x3f] = 1;
    world.buildings[0][8] = 1;
    put(&mut world.buildings[0], 0x14, 4);
    put(&mut world.buildings[0], 0x1c, u32::MAX);
    put(&mut world.buildings[0], 0x40, 0x617628);
    put(&mut world.categories[0], 8, 1);
    put(&mut world.categories[0], 0x15c, 0x591318);
    put(&mut world.categories[0], 0x160, 0x591318);
    // The original producer reserved this footprint before the save. Loading
    // must bypass producer admission rather than drop this occupied command.
    world.categories[0][0x9c..0xcd].fill(3);
    (world, roster)
}

pub(in crate::session::restore) fn build() -> Command {
    Command::Build(crate::construction::Command {
        category: 0,
        rectangle: [1, 1, 1, 1],
        height: 3,
        kind: 0,
        business: 7,
        variation: 0,
        quality: 1,
        owner: 1,
        components: [10., 20., 30., 40.],
    })
}
fn demolish() -> Command {
    Command::Demolish(crate::demolition::Command {
        category: 0,
        building: 0,
        amount: 9.,
    })
}

pub(in crate::session::restore) fn save(
    world: &mut level_startup::World,
    roster: &level_startup::Roster,
    entries: &[(Command, ClockDomain, u32, u32)],
) -> Vec<u8> {
    let records: Vec<_> = entries
        .iter()
        .map(|(command, domain, outer, inner)| {
            crate::session_save::scheduled_record(*domain, *outer, *inner, false, command).unwrap()
        })
        .collect();
    let scheduled: Vec<_> = records
        .iter()
        .map(|(header, packet)| writer::Scheduled {
            header,
            packet: Some(packet),
        })
        .collect();
    let metadata: Vec<_> = roster
        .manager
        .players
        .iter()
        .map(|player| {
            let mut metadata = [0; 48];
            metadata[4..8].copy_from_slice(&player.bytes[0x154..0x158]);
            metadata
        })
        .collect();
    let players: Vec<_> = roster
        .manager
        .players
        .iter()
        .zip(&metadata)
        .map(|(player, metadata)| writer::Player {
            metadata,
            prefix: player.bytes[4..444].try_into().unwrap(),
        })
        .collect();
    let residents: Vec<_> = (0..2000)
        .map(|_| writer::Resident {
            prefix: &[0; 330],
            active: 0,
        })
        .collect();
    let pending: [u8; 3588] = world.pending_world.to_bytes().try_into().unwrap();
    let resident_accounts = vec![[0; 144]; 2000];
    let city = &mut world.city;
    writer::encode(
        &mut writer::State {
            compatibility: &[0; 40],
            level: 0,
            difficulty: 0,
            current_cash: 10000.,
            players: &players,
            businesses: &city.ledgers.businesses,
            buildings: &city.buildings,
            building_base: 0x591318,
            building_sentinel_next: 0,
            categories: &mut city.categories,
            residents: &residents,
            cameras: &[[0; 196]; 2],
            calendar: world.clock.calendar,
            timing: world.clock.timing,
            pending: &pending,
            resident_accounts: &resident_accounts,
            scheduled: &scheduled,
            auction: None,
            objective: &[0; 60],
            business_info: &[[0; 116]; 45],
            commodities: &[[0; 28]; 32],
            history: &[0; 0x10f44],
            session_option_word: 0,
        },
        u32::MAX,
        [0; 4],
    )
    .unwrap()
}

pub(in crate::session::restore) fn restore(
    bytes: &[u8],
    world: &mut level_startup::World,
    roster: &mut level_startup::Roster,
    image: &crate::pe::PeImage<'_>,
) -> Result<
    (
        live_commands::Queue,
        Vec<crate::session::restore::Presentation>,
    ),
    String,
> {
    let save = SaveFile::parse(bytes)?;
    let clock = save.clock()?;
    let mut queue = live_commands::Queue::default();
    let mut postings = Vec::new();
    let mut counts = crate::player_metrics::BusinessCounts {
        age: 0,
        values: [0; 6],
    };
    let mut utilities = economy::Utilities::new([0; 4]);
    let mut cards = crate::event_cards::Deck::new([1, 2, 3]);
    let mut messages = crate::player_messages::Context {
        arena: crate::player_messages::Arena { next: 0x30000000 },
        current_player: roster.status.current_player,
        network: [false; 2],
        prior: [0; 48],
    };
    // These are the production decoder, admission gate and synchronous live
    // consumer used by restore_original_state before its derived-state pass.
    for (event, section) in save
        .scheduled()?
        .iter()
        .zip(save.sections.iter().filter(|s| s.tag == 0x4000))
    {
        decode(&save, event, section.offset, &clock, false)?
            .unwrap()
            .restore(&mut queue, |command| {
                if let Command::EventCard(command) = command {
                    return super::super::event_cards::apply(
                        command,
                        &mut cards,
                        &mut world.city,
                        roster,
                        &mut counts,
                        &mut utilities,
                        &mut messages,
                        &world.clock,
                        image,
                        Some(&mut postings),
                        |_, _| Ok(()),
                    );
                }
                if matches!(command, Command::Convert(_) | Command::Takeover(_)) {
                    return super::super::business_actions::apply(
                        command,
                        &mut world.city,
                        roster,
                        &mut counts,
                        &mut utilities,
                        &mut messages,
                        &world.clock,
                        image,
                        Some(&mut postings),
                        |building, row| {
                            super::super::business_actions::appearance(
                                &crate::building_models::Models::default(),
                                building,
                                row,
                            )
                        },
                    );
                }
                apply(
                    command,
                    &mut world.city,
                    roster,
                    &world.clock,
                    image,
                    &mut Geometry,
                    Some(&mut postings),
                )
            })?;
    }
    Ok((queue, postings))
}

fn business_image_bytes() -> Vec<u8> {
    let mut bytes = image_bytes();
    for (address, value) in [(0x525034, 1f32), (0x525af4, 1.), (0x5251e8, 1.)] {
        put(&mut bytes, address - 0x400000 + 0x200, value.to_bits());
    }
    bytes
}

fn conversion_quote(cost: i32) -> f32 {
    let params = crate::gameplay_values::economy::CONSTRUCTION_PARAMETERS;
    ((params.volume_scale + params.volume_bias)
        * f64::from(params.category_bias)
        * f64::from(cost)
        * f64::from(params.quality[0])) as f32
}

fn convert(kind: u32) -> Command {
    Command::Convert(crate::business_conversion::Command {
        kind,
        building: 0,
        owner: 1,
    })
}

#[test]
fn native_load_converts_once_in_saved_order_around_construction() {
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    let quote_42 = conversion_quote(3);
    let quote_43 = conversion_quote(7);
    let expected_cash = 9900. - quote_42 - quote_43;
    for (reverse, domain, outer) in [
        (false, ClockDomain::Total, 100),
        (true, ClockDomain::Total, 100),
        (false, ClockDomain::Normal, 79),
        (true, ClockDomain::Normal, 79),
    ] {
        let (mut world, mut roster) = world(&image);
        for (kind, cost) in [(42, 3), (43, 7)] {
            let info = world.catalog.info.row_mut(kind).unwrap();
            put(info, 0x0c, 1);
            put(info, 0x54, cost);
        }
        put(&mut world.buildings[0], 0x24, 1);
        let kinds = if reverse { [43, 42] } else { [42, 43] };
        let bytes = save(
            &mut world,
            &roster,
            &[
                (convert(kinds[0]), domain, outer, 100),
                (build(), ClockDomain::Normal, 79, 90),
                (convert(kinds[1]), ClockDomain::Total, u32::MAX, 0),
                (convert(42), ClockDomain::Total, 200, 200),
            ],
        );
        let (mut queue, postings) = restore(&bytes, &mut world, &mut roster, &image).unwrap();
        let amounts: Vec<_> = postings
            .iter()
            .filter_map(crate::session::restore::Presentation::posting)
            .map(|p| p.amount)
            .collect();
        assert_eq!(
            amounts,
            if reverse {
                vec![-quote_43, -10., -30., -20., -40., -quote_42]
            } else {
                vec![-quote_42, -10., -30., -20., -40., -quote_43]
            }
        );
        assert_eq!(world.ledgers.players[0].cash, expected_cash);
        let business = crate::player_manager::word(&world.buildings[0], 0x1c) as usize;
        assert_eq!(
            crate::player_manager::word(&world.ledgers.businesses[business], 4),
            kinds[1]
        );
        assert_eq!(
            crate::player_manager::word(&roster.manager.players[0].bytes, 0x214),
            2
        );
        assert_eq!(world.pending_world.count, 1);
        assert_eq!(queue.snapshot().unwrap().len(), 1);
        queue
            .drain(&mut [101, 81], |_| panic!("conversion ran twice"))
            .unwrap();
        assert_eq!(world.ledgers.players[0].cash, expected_cash);
    }
}

#[test]
fn native_load_takes_over_once_in_saved_order_around_construction() {
    let bytes = business_image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    for (reverse, domain, outer) in [
        (false, ClockDomain::Total, 100),
        (true, ClockDomain::Total, 100),
        (false, ClockDomain::Normal, 79),
        (true, ClockDomain::Normal, 79),
    ] {
        let (mut world, mut roster) = world(&image);
        let mut buyer = crate::player_manager::Player {
            reference: 0x2000,
            bytes: roster.manager.players[0].bytes.clone(),
            auxiliaries: vec![],
        };
        buyer.bytes[0x1bc] = 1;
        roster.manager.players.push(buyer);
        roster.collect_accounts(&mut world.city).unwrap();
        world.categories[0][5] = 2;
        for (building, business, price) in [(0, 0, 11f32), (2, 1, 19f32)] {
            world.buildings[building] = world.buildings[0];
            put(&mut world.buildings[building], 0x1c, business as u32);
            put(&mut world.buildings[building], 0x38, price.to_bits());
            world.buildings[building][0x2d] = 1;
            let row = &mut world.ledgers.businesses[business];
            put(row, 0, 1);
            row[8..10].copy_from_slice(&(building as u16).to_le_bytes());
            row[10] = 1;
            row[0x21c] = 1;
        }
        let ids = if reverse { [2, 0] } else { [0, 2] };
        let takeover = |building| Command::Takeover(crate::business_takeover::Command { building });
        let bytes = save(
            &mut world,
            &roster,
            &[
                (takeover(ids[0]), domain, outer, 90),
                (build(), ClockDomain::Total, 100, 100),
                (takeover(ids[1]), ClockDomain::Total, u32::MAX, 0),
                (takeover(0), ClockDomain::Total, 200, 200),
            ],
        );
        let (mut queue, postings) = restore(&bytes, &mut world, &mut roster, &image).unwrap();
        assert_eq!(
            postings
                .iter()
                .filter_map(crate::session::restore::Presentation::posting)
                .map(|p| p.amount)
                .collect::<Vec<_>>(),
            if reverse {
                vec![19., -10., -30., -20., -40., 11.]
            } else {
                vec![11., -10., -30., -20., -40., 19.]
            }
        );
        assert_eq!(world.ledgers.players[0].cash, 9930.);
        assert_eq!(world.ledgers.players[1].cash, 9970.);
        for business in 0..2 {
            assert_eq!(world.ledgers.businesses[business][10], 2);
        }
        for building in [0, 2] {
            assert_eq!(world.buildings[building][0x2d], 2);
            assert_eq!(
                crate::player_manager::word(&world.buildings[building], 0x30),
                80
            );
        }
        assert_eq!(
            crate::player_manager::word(&roster.manager.players[0].bytes, 0x214),
            2
        );
        assert_eq!(queue.snapshot().unwrap().len(), 1);
        queue
            .drain(&mut [101, 81], |_| panic!("takeover ran twice"))
            .unwrap();
        assert_eq!(world.ledgers.players[0].cash, 9930.);
    }
}

#[test]
fn native_load_applies_construction_and_demolition_once_in_saved_order() {
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    for reverse in [false, true] {
        let (mut world, mut roster) = world(&image);
        let mut entries = vec![
            (build(), ClockDomain::Total, 100, 100),
            (demolish(), ClockDomain::Total, 100, 100),
        ];
        if reverse {
            entries.reverse();
        }
        entries.push((build(), ClockDomain::Total, 200, 200));
        let bytes = save(&mut world, &roster, &entries);
        let (mut queue, postings) = restore(&bytes, &mut world, &mut roster, &image).unwrap();
        assert_eq!(world.pending_world.count, 2);
        let actual: Vec<_> = world
            .pending_world
            .records
            .iter()
            .filter(|r| r[2] != 0)
            .map(|r| (r[1], r[2]))
            .collect();
        assert_eq!(
            actual,
            if reverse {
                vec![(0, 2), (1, 1)]
            } else {
                vec![(1, 1), (0, 2)]
            }
        );
        assert_eq!(world.ledgers.players[0].cash, 9900.);
        assert_eq!(
            postings
                .iter()
                .filter_map(crate::session::restore::Presentation::posting)
                .map(|p| p.amount)
                .collect::<Vec<_>>(),
            [-10., -30., -20., -40.]
        );
        assert_eq!(
            f32::from_le_bytes(roster.manager.players[0].bytes[4..8].try_into().unwrap()),
            9900.
        );
        assert_eq!(queue.snapshot().unwrap().len(), 1);
        queue
            .drain(&mut [101, 81], |_| panic!("load-stage action ran twice"))
            .unwrap();
        assert_eq!(world.pending_world.count, 2);
        assert_eq!(queue.snapshot().unwrap()[0].1, 200);
        assert_eq!(
            world.categories[0][0x9c], 3,
            "producer reservations were not reconsidered"
        );
    }
}

#[test]
fn native_load_handles_overdue_normal_and_outer_immediate_sentinel() {
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    let (mut world, mut roster) = world(&image);
    let bytes = save(
        &mut world,
        &roster,
        &[
            (build(), ClockDomain::Normal, 79, 90),
            (demolish(), ClockDomain::Total, u32::MAX, 0),
        ],
    );
    let (queue, _) = restore(&bytes, &mut world, &mut roster, &image).unwrap();
    assert_eq!(world.pending_world.count, 2);
    assert!(queue.snapshot().unwrap().is_empty());
}

#[test]
fn native_load_keeps_future_actions_and_readmits_future_inner_deadlines() {
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    for command in [
        build(),
        convert(42),
        Command::Takeover(crate::business_takeover::Command { building: 0 }),
    ] {
        for (domain, outer, inner, expected_domain, expected_due) in [
            (ClockDomain::Total, 101, 101, ClockDomain::Total, 101),
            (ClockDomain::Total, 99, 90, ClockDomain::Total, 99),
            (ClockDomain::Normal, 81, 90, ClockDomain::Normal, 81),
            (ClockDomain::Normal, 79, 120, ClockDomain::Total, 120),
            (ClockDomain::Total, u32::MAX, 120, ClockDomain::Total, 120),
        ] {
            let (mut world, mut roster) = world(&image);
            let bytes = save(
                &mut world,
                &roster,
                &[(command.clone(), domain, outer, inner)],
            );
            let (queue, postings) = restore(&bytes, &mut world, &mut roster, &image).unwrap();
            assert_eq!(world.pending_world.count, 0);
            assert_eq!(world.ledgers.players[0].cash, 10000.);
            assert!(postings.is_empty());
            let queued = queue.snapshot().unwrap();
            assert_eq!(queued.len(), 1);
            assert_eq!(
                (
                    matches!(queued[0].0, ClockDomain::Normal),
                    queued[0].1,
                    queued[0].2
                ),
                (
                    matches!(expected_domain, ClockDomain::Normal),
                    expected_due,
                    inner
                )
            );
        }
    }
}

#[test]
fn native_load_rejects_invalid_targets_and_recursive_inner_sentinel() {
    let bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&bytes, &named).unwrap();
    for (command, inner) in [
        (
            Command::Demolish(crate::demolition::Command {
                category: 0,
                building: 600,
                amount: 0.,
            }),
            100,
        ),
        (build(), u32::MAX),
        (convert(42), u32::MAX),
        (
            Command::Takeover(crate::business_takeover::Command { building: 0 }),
            u32::MAX,
        ),
        (
            Command::Convert(crate::business_conversion::Command {
                kind: 42,
                building: 600,
                owner: 1,
            }),
            100,
        ),
        (
            Command::Takeover(crate::business_takeover::Command { building: 600 }),
            100,
        ),
    ] {
        let (mut world, mut roster) = world(&image);
        let bytes = save(
            &mut world,
            &roster,
            &[(command, ClockDomain::Total, 100, inner)],
        );
        assert!(restore(&bytes, &mut world, &mut roster, &image).is_err());
    }
}

#[test]
fn native_load_rejects_queue_after_saved_catalog_tail() {
    let image_bytes = image_bytes();
    let named = crate::game_data::test_support::session_defaults_for_image(
        &crate::pe::PeImage::parse(&image_bytes).unwrap(),
    );
    let image = crate::pe::PeImage::with_game_data(&image_bytes, &named).unwrap();
    let (mut world, mut roster) = world(&image);
    let bytes = save(
        &mut world,
        &roster,
        &[(build(), ClockDomain::Total, 100, 100)],
    );
    let save = SaveFile::parse(&bytes).unwrap();
    let mut reordered = Vec::new();
    for queue in [false, true] {
        for section in save.sections.iter().filter(|s| (s.tag == 0x4000) == queue) {
            reordered.extend_from_slice(&section.tag.to_le_bytes());
            reordered.extend_from_slice(&(section.payload.len() as u32).to_le_bytes());
            reordered.extend_from_slice(section.payload);
        }
    }
    reordered.extend_from_slice(&u32::MAX.to_le_bytes());
    reordered.extend_from_slice(&[0; 4]);
    let error = restore(&reordered, &mut world, &mut roster, &image)
        .err()
        .unwrap();
    assert!(
        error.contains("original pools-before-queue order"),
        "{error}"
    );
    assert_eq!(world.pending_world.count, 0);
}

mod session_save;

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

use super::*;
use crate::{
    live_commands::Command,
    save::{
        SaveFile,
        appearance::{ModelIdentity, RendererCandidate, RendererTemplate},
    },
    scheduler::ClockDomain,
    session::restore::construction,
};
use construction::tests::{build, image_bytes, put, save};

struct Geometry;
impl crate::building_pool::GeometryBinding for Geometry {
    fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
        Ok(())
    }
    fn model_height(&mut self, _: u32) -> Result<f32, String> {
        Ok(10.)
    }
}

fn world(
    image: &crate::pe::PeImage<'_>,
) -> (crate::level_startup::World, crate::level_startup::Roster) {
    let (mut world, mut roster) = construction::tests::world(image);
    let mut second = roster.manager.players[0].bytes.clone();
    put(&mut second, 0x1bc, 1);
    put(&mut second, 0x154, 1);
    roster.manager.players.push(crate::player_manager::Player {
        reference: 0x2000,
        bytes: second,
        auxiliaries: vec![],
    });
    roster.collect_accounts(&mut world.city).unwrap();
    for (slot, rectangle, height, kind, owner) in
        [(0, [0, 0, 1, 1], 2, 0, 1), (1, [2, 0, 2, 2], 3, 1, 2)]
    {
        let row = &mut world.buildings[slot];
        row[4..8].copy_from_slice(&rectangle);
        row[8] = height;
        row[0x3f] = 1;
        row[0x2c] = 1;
        row[0x2d] = owner;
        put(row, 0x1c, u32::MAX);
        put(row, 0x24, kind);
        put(row, 0x28, 2);
        put(row, 0x40, 0x617628 + slot as u32 * 380);
        put(row, 0x4c, 1);
        let category = &mut world.categories[slot];
        put(category, 0, slot as u32);
        category[5] = 3 - owner;
        put(category, 8, 1);
        put(category, 0x15c, 0x591318 + slot as u32 * 916);
        put(category, 0x160, 0x591318 + slot as u32 * 916);
    }
    for (kind, discriminator) in [(7, 0), (43, 1)] {
        let info = world.catalog.info.row_mut(kind).unwrap();
        put(info, 0xc, discriminator);
        put(info, 0x34, 2f32.to_bits());
        info[0x5c] = 5;
        info[0x5d] = 23;
    }
    let info = world.catalog.info.row_mut(7).unwrap();
    info[0x4c] = 1;
    put(info, 0x58, 2f32.to_bits());
    world.catalog.products[7][0] = [0, 1f32.to_bits()];
    put(&mut world.commodities.rows[0], 0, 3);
    put(&mut world.commodities.rows[0], 0x14, 3f32.to_bits());
    put(&mut world.commodities.rows[0], 0x18, 1.5f32.to_bits());
    // The queue consumer sees the resident pool already restored by tag0x200.
    let mut resident = [0; 0x14a];
    resident[0x2c] = 0x20;
    world.ledgers.residents.nodes[0] = crate::resident::Resident::from_bytes(resident);
    world.ledgers.residents.active_count = 1;
    (world, roster)
}

fn models() -> crate::building_models::Models {
    let mut models = crate::building_models::Models::default();
    // Four synthetic dynamic details with an already checked model/height.
    let templates = (0..4)
        .map(|slot| {
            let mut row = [0; 52];
            put(&mut row, 0, 1);
            put(&mut row, 4, 0x0104_0201);
            RendererTemplate {
                detail_slot: slot,
                descriptor: 0x0104_0201,
                row,
            }
        })
        .collect::<Vec<_>>();
    models.appearance_candidates.insert(
        0,
        ModelIdentity {
            descriptor: 0x32e,
            renderer_candidates: templates
                .iter()
                .map(|entry| RendererCandidate {
                    detail_slot: entry.detail_slot,
                    descriptor: entry.descriptor,
                })
                .collect(),
            renderer_templates: templates,
        },
    );
    models.appearance_candidates.insert(
        1,
        ModelIdentity {
            descriptor: 876,
            renderer_candidates: vec![],
            renderer_templates: vec![],
        },
    );
    models
}

fn retail() -> Command {
    Command::Open(crate::business_open::Command {
        kind: 7,
        building: 0,
        owner: 1,
        stock_argument: 0,
    })
}
fn housing() -> Command {
    Command::Open(crate::business_open::Command {
        kind: 43,
        building: 1,
        owner: 2,
        stock_argument: 1,
    })
}

struct Observed {
    queue: live_commands::Queue,
    postings: Vec<crate::session::restore::Presentation>,
    notices: crate::notifications::Queue,
    counts: crate::player_metrics::BusinessCounts,
    appearances: Vec<(usize, u32, u8, u32)>,
}

fn restore(
    bytes: &[u8],
    world: &mut crate::level_startup::World,
    roster: &mut crate::level_startup::Roster,
    image: &crate::pe::PeImage<'_>,
    models: &crate::building_models::Models,
) -> Result<Observed, String> {
    let save = SaveFile::parse(bytes)?;
    let clock = save.clock()?;
    let mut observed = Observed {
        queue: live_commands::Queue::default(),
        postings: vec![],
        notices: crate::notifications::Queue::default(),
        counts: crate::player_metrics::BusinessCounts {
            age: 0,
            values: [0; 6],
        },
        appearances: vec![],
    };
    let mut utilities = crate::economy::Utilities::new([0; 4]);
    let mut messages = crate::player_messages::Context {
        arena: crate::player_messages::Arena { next: 0x3000 },
        current_player: roster.status.current_player,
        network: [false; 2],
        prior: [0; 48],
    };
    // Same decoder, saved-order pass and live consumers as restore_original_state.
    for (event, section) in save
        .scheduled()?
        .iter()
        .zip(save.sections.iter().filter(|section| section.tag == 0x4000))
    {
        construction::decode(&save, event, section.offset, &clock, false)?
            .unwrap()
            .restore(&mut observed.queue, |command| match command {
                Command::Open(command) => apply(
                    command,
                    &mut world.city,
                    roster,
                    &mut observed.counts,
                    &mut utilities,
                    &mut messages,
                    &clock,
                    image,
                    &mut observed.notices,
                    Some(&mut observed.postings),
                    |building, row| {
                        appearance(models, building, row)?;
                        observed.appearances.push((
                            building,
                            crate::player_manager::word(row, 0x1c),
                            row[0x2d],
                            models.appearance_candidates[&building].descriptor,
                        ));
                        Ok(())
                    },
                ),
                other => construction::apply(
                    other,
                    &mut world.city,
                    roster,
                    &clock,
                    image,
                    &mut Geometry,
                    Some(&mut observed.postings),
                ),
            })?;
    }
    Ok(observed)
}

#[test]
fn openings_and_construction_restore_once_in_saved_order_with_live_stock_cash_and_appearance() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    for reverse in [false, true] {
        let (mut world, mut roster) = world(&image);
        let discount = crate::gameplay_values::economy::CONSTRUCTION_ALLOWANCE.discount;
        let retail_rent = f32::from(
            crate::building_binding::initial_rent(&world.buildings[0], 0., discount, &image)
                .unwrap(),
        );
        let housing_rent = f32::from(
            crate::building_binding::initial_rent(&world.buildings[1], 0., discount, &image)
                .unwrap(),
        );
        let (first, last) = if reverse {
            (housing(), retail())
        } else {
            (retail(), housing())
        };
        let entries = [
            (first, ClockDomain::Total, 100, 90),
            (build(), ClockDomain::Normal, 79, 100),
            (last, ClockDomain::Total, u32::MAX, 0),
        ];
        let bytes = save(&mut world, &roster, &entries);
        let mut result = restore(&bytes, &mut world, &mut roster, &image, &models()).unwrap();
        let retail_slot = usize::from(reverse);
        let housing_slot = 1 - retail_slot;
        let retail = &world.ledgers.businesses[retail_slot];
        let housing = &world.ledgers.businesses[housing_slot];
        assert_eq!(crate::player_manager::word(retail, 4), 7);
        assert_eq!(crate::player_manager::word(housing, 4), 43);
        assert_eq!((retail[0xa], housing[0xa]), (1, 2));
        assert_eq!(&retail[8..10], &0u16.to_le_bytes());
        assert_eq!(&housing[8..10], &1u16.to_le_bytes());
        assert_eq!(
            crate::player_manager::word(&world.buildings[0], 0x1c),
            retail_slot as u32
        );
        assert_eq!(
            crate::player_manager::word(&world.buildings[1], 0x1c),
            housing_slot as u32
        );
        assert_eq!(world.available, [housing_slot]);
        assert_eq!(world.availability_cursor, Some(0));
        assert_eq!(&housing[0xe..0x10], &18u16.to_le_bytes());
        for offset in [0x80, 0x1b8, 0x1e0] {
            assert_eq!(&retail[offset..offset + 2], &16u16.to_le_bytes());
        }
        assert_eq!(
            crate::player_manager::word(retail, 0x1c),
            (-48f32).to_bits()
        );
        assert_eq!(crate::player_manager::word(retail, 0x1c4), 4.5f32.to_bits());
        let expected_p0_cash = 9900. - 48. + housing_rent;
        assert_eq!(world.ledgers.players[0].cash, expected_p0_cash);
        assert_eq!(world.ledgers.players[1].cash, 10000. + retail_rent);
        assert_eq!(
            crate::player_manager::word(&roster.manager.players[0].bytes, 4),
            expected_p0_cash.to_bits()
        );
        assert_eq!(
            result
                .postings
                .iter()
                .filter_map(crate::session::restore::Presentation::posting)
                .map(|p| p.amount)
                .collect::<Vec<_>>(),
            if reverse {
                vec![housing_rent, -10., -30., -20., -40., -48.]
            } else {
                vec![-48., -10., -30., -20., -40., housing_rent]
            }
        );
        assert_eq!(
            world.ledgers.residents.nodes[0].as_bytes()[0x2c],
            0x25,
            "both opened categories invalidate the restored resident, preserving other counters"
        );
        assert_eq!(result.counts.age, 200);
        assert_eq!(world.pending_world.count, 1);
        assert_eq!(world.buildings[2][0x3f], 1);
        assert_eq!(
            crate::player_manager::word(&world.categories[0], 0x15c),
            0x591318
        );
        assert_eq!(
            crate::player_manager::word(&world.categories[0], 0x160),
            0x591318 + 2 * 916
        );
        assert_eq!(
            crate::player_manager::word(&world.categories[0], 0x70),
            1 << 3
        );
        assert_eq!(
            result.appearances,
            if reverse {
                vec![(1, 0, 2, 876), (0, 1, 1, 0x32e)]
            } else {
                vec![(0, 0, 1, 0x32e), (1, 1, 2, 876)]
            }
        );
        assert_eq!(result.notices.entries().len(), 1);
        assert_eq!(
            result.notices.entries()[0].packet[5..8],
            [housing_slot as u32, 43, 1]
        );
        for player in &roster.manager.players {
            assert_eq!(crate::player_manager::word(&player.bytes, 0x214), 1);
        }
        assert!(result.queue.snapshot().unwrap().is_empty());
        result
            .queue
            .drain(&mut [101, 81], |_| panic!("opening applied twice"))
            .unwrap();
        assert_eq!(result.counts.age, 200);
    }
}

#[test]
fn openings_preserve_future_deadlines_and_readmission() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    for (domain, outer, inner, expected_domain, expected_due) in [
        (ClockDomain::Total, 101, 90, ClockDomain::Total, 101),
        (ClockDomain::Total, 99, 90, ClockDomain::Total, 99),
        (ClockDomain::Normal, 81, 90, ClockDomain::Normal, 81),
        (ClockDomain::Normal, 79, 120, ClockDomain::Total, 120),
    ] {
        let (mut world, mut roster) = world(&image);
        let bytes = save(&mut world, &roster, &[(retail(), domain, outer, inner)]);
        let result = restore(&bytes, &mut world, &mut roster, &image, &models()).unwrap();
        assert!(result.appearances.is_empty());
        assert!(result.postings.is_empty());
        assert_eq!(result.counts.age, 0);
        let queue = result.queue.snapshot().unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(
            matches!(queue[0].0, ClockDomain::Normal),
            matches!(expected_domain, ClockDomain::Normal)
        );
        assert_eq!((queue[0].1, queue[0].2), (expected_due, inner));
    }
}

#[test]
fn opening_reports_the_unverified_renderer_identity() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let (mut world, mut roster) = world(&image);
    let bytes = save(
        &mut world,
        &roster,
        &[(retail(), ClockDomain::Total, 100, 100)],
    );
    let mut models = models();
    models.appearance_candidates.get_mut(&0).unwrap().descriptor = 0x1234;
    let error = restore(&bytes, &mut world, &mut roster, &image, &models)
        .err()
        .unwrap();
    assert!(error.contains("building 0"), "{error}");
    assert!(error.contains("model 0x00001234"), "{error}");
    assert!(error.contains("unverified renderer identity"), "{error}");
    // The gate at 4450a0 does not enter the renderer for an unbound model.
    put(&mut world.buildings[0], 0x4c, 0);
    appearance(&models, 0, &world.buildings[0]).unwrap();
}

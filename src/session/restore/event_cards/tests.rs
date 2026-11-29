use super::*;
use crate::{
    live_commands::Command,
    scheduler::ClockDomain,
    session::restore::construction::tests::{build, image_bytes, put, restore, save, world},
};

pub(in crate::session::restore) fn card(card: u32) -> Command {
    Command::EventCard(event_cards::lifecycle::Command {
        card,
        player: 0,
        target: -1,
    })
}

pub(in crate::session::restore) fn card_image() -> Vec<u8> {
    let mut bytes = image_bytes();
    let offset = |address: usize| address - 0x400000 + 0x200;
    put(&mut bytes, offset(0x534200), 1f32.to_bits());
    for (card, amount, kind) in [(0, 11, 0), (1, 3, 7)] {
        let row = offset(0x534208 + card * 20);
        put(&mut bytes, row + 8, amount as u32);
        put(&mut bytes, row + 12, kind);
        bytes[row + 16] = 1; // current-actor cards suppress this notice
    }
    put(&mut bytes, offset(0x534208 + 2 * 20) + 8, 6);
    put(&mut bytes, offset(0x534208 + 2 * 20) + 12, 6);
    bytes
}

#[test]
fn native_cards_dispatch_in_order_with_construction_and_do_not_replay() {
    let bytes = card_image();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    for (domain, outer, inner) in [
        (ClockDomain::Total, 100, 100),
        (ClockDomain::Normal, 79, 90),
        (ClockDomain::Total, u32::MAX, 0),
    ] {
        for reverse in [false, true] {
            let (mut world, mut roster) = world(&image);
            let mut entries = vec![
                (card(0), domain, outer, inner),
                (build(), domain, outer, inner),
                (card(1), domain, outer, inner),
            ];
            if reverse {
                entries.reverse();
            }
            entries.push((card(0), ClockDomain::Total, 101, 101));
            let bytes = save(&mut world, &roster, &entries);
            let (mut queue, postings) = restore(&bytes, &mut world, &mut roster, &image).unwrap();
            assert_eq!(
                postings.iter().map(|p| p.amount).collect::<Vec<_>>(),
                if reverse {
                    vec![-3., -10., -30., -20., -40., 11.]
                } else {
                    vec![11., -10., -30., -20., -40., -3.]
                }
            );
            assert_eq!(world.pending_world.count, 1);
            assert_eq!(world.ledgers.players[0].cash, 9908.);
            assert_eq!(queue.snapshot().unwrap().len(), 1);
            let mut ran = 0;
            queue
                .drain(&mut [101, 81], |command| {
                    assert!(matches!(command, Command::EventCard(c) if c.card == 0));
                    ran += 1;
                    Ok(())
                })
                .unwrap();
            assert_eq!(ran, 1);
            assert!(queue.snapshot().unwrap().is_empty());
        }
    }
}

#[test]
fn native_card_rejections_preserve_deck_and_accounts() {
    let bytes = card_image();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let (mut world, mut roster) = world(&image);
    let mut cards = event_cards::Deck::new([1, 2, 3]);
    cards.used[0] = 1;
    let command = event_cards::lifecycle::Command {
        card: 0,
        player: 1,
        target: -1,
    };
    let mut counts = crate::player_metrics::BusinessCounts {
        age: 0,
        values: [0; 6],
    };
    let mut utilities = economy::Utilities::new([0; 4]);
    for command in [
        command,
        event_cards::lifecycle::Command {
            card: 83,
            player: 0,
            target: -1,
        },
    ] {
        assert!(
            apply(
                &command,
                &mut cards,
                &mut world.city,
                &mut roster,
                &mut counts,
                &mut utilities,
                &world.clock,
                &image,
                None
            )
            .unwrap_err()
            .contains("leaves pool")
        );
        assert_eq!(cards.used[0], 1);
        assert_eq!(world.ledgers.players[0].cash, 10000.);
    }
    let mut rival = crate::player_manager::Player {
        reference: 0x2000,
        bytes: roster.manager.players[0].bytes.clone(),
        auxiliaries: vec![],
    };
    rival.bytes[0x1bc] = 1;
    roster.manager.players.push(rival);
    roster.collect_accounts(&mut world.city).unwrap();
    let error = apply(
        &command,
        &mut cards,
        &mut world.city,
        &mut roster,
        &mut counts,
        &mut utilities,
        &world.clock,
        &image,
        None,
    )
    .unwrap_err();
    assert!(error.contains("synchronous modal owner"), "{error}");
    assert_eq!(cards.used[0], 1);
    assert_eq!(world.ledgers.players[0].cash, 10000.);
    cards.used[2] = 1;
    let targeted = event_cards::lifecycle::Command {
        card: 2,
        player: 0,
        target: 0,
    };
    let error = apply(
        &targeted,
        &mut cards,
        &mut world.city,
        &mut roster,
        &mut counts,
        &mut utilities,
        &world.clock,
        &image,
        None,
    )
    .unwrap_err();
    assert!(
        error.contains("synchronous sound and appearance owners"),
        "{error}"
    );
    assert_eq!(cards.used[2], 1);
    assert_eq!(world.ledgers.players[0].cash, 10000.);
}

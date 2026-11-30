//! Host-authorized bad targets must be harmless at the live consumer on both peers.
use super::*;

fn cases() -> Vec<Request> {
    let mut requests = vec![
        Request::demolition(
            0,
            2,
            &crate::demolition::Command {
                category: 7,
                building: u16::MAX,
                amount: 1.,
            },
        ),
        Request::business_open(
            0,
            &crate::business_open::Command {
                kind: 0,
                building: u32::MAX,
                owner: 2,
                stock_argument: 0,
            },
        ),
        Request::conversion(
            0,
            &crate::business_conversion::Command {
                kind: 0,
                building: u32::MAX,
                owner: 2,
            },
        ),
        Request::business_sale(
            0,
            &crate::business_sale::Command {
                business: u32::MAX,
                player: 1,
            },
        ),
        Request::takeover(
            0,
            2,
            &crate::business_takeover::Command { building: u32::MAX },
        ),
        Request::terms(
            0,
            2,
            &economy::PendingBusinessTerms {
                business_index: u32::MAX,
                terms: economy::BusinessTerms {
                    stock_targets: [0; 6],
                    prices: [0.; 6],
                    rent: 0.,
                },
            },
        ),
    ];
    // Both an out-of-pool reference and an allocated slot with no live target.
    for mut request in requests.clone() {
        let at = match request.kind {
            0x10 => 2,
            0x11 | 0x12 => 4,
            _ => 0,
        };
        let size = if request.kind == 0x10 { 2 } else { 4 };
        request.payload[at..at + size].fill(0);
        requests.push(request);
    }
    requests
}

#[test]
fn bad_authority_targets_are_noops_on_both_live_peers() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (_, binding, _) = owner();
    for request in cases() {
        let mut peers = [
            TestSession::new(&image, &board),
            TestSession::new(&image, &board),
        ];
        for (index, session) in peers.iter_mut().enumerate() {
            let mut adapter = Adapter::new(
                binding,
                index == 0,
                if index == 0 { 0 } else { 4 },
                vec![Some(0), Some(4)],
            )
            .unwrap();
            let categories = session.world.city.categories;
            let buildings = session.world.city.buildings.clone();
            let businesses = session.world.city.ledgers.businesses.clone();
            // Repeat with a new authority order, as well as checking the normal
            // adapter replay rejection below. Both commits reach the real queue.
            for order in 0..2 {
                let commit = Commit {
                    order,
                    due: 125,
                    request: Request {
                        serial: order,
                        ..request.clone()
                    },
                };
                adapter
                    .enqueue(
                        &commit,
                        &mut session.queue,
                        &mut session.world.city.categories,
                        100,
                    )
                    .unwrap();
                assert_eq!(
                    adapter.enqueue(
                        &commit,
                        &mut session.queue,
                        &mut session.world.city.categories,
                        100
                    ),
                    Err(Error::Sequence)
                );
            }
            while session.world.clock.timing[0] < 125 {
                assert!(
                    session.try_tick(&image, &board).is_ok(),
                    "kind {:x}, peer {index}",
                    request.kind
                );
            }
            assert_eq!(
                session.world.city.categories, categories,
                "kind {:x}",
                request.kind
            );
            assert_eq!(
                session.world.city.buildings, buildings,
                "kind {:x}",
                request.kind
            );
            assert_eq!(
                session.world.city.ledgers.businesses, businesses,
                "kind {:x}",
                request.kind
            );
            assert!(session.postings.is_empty());
            assert_eq!(session.network_ended, 0);
            assert!(!session.controls.abort);
            assert!(session.queue.snapshot().unwrap().is_empty());
        }
        assert_eq!(
            peers[0].world.city.categories,
            peers[1].world.city.categories
        );
    }
}

fn auction(kind: u32, owner: u8, values: &[(usize, u32)]) -> Request {
    let mut d = [0; 52];
    put(&mut d, 4, kind);
    d[16] = u8::from(!matches!(kind, 0x1f | 0x27..=0x2a));
    for &(at, value) in values {
        put(&mut d, at, value);
    }
    Request::auction(0, owner, d, 0)
}

fn all_kinds() -> Vec<Request> {
    let mut requests = cases()[..6].to_vec();
    requests.extend([
        Request::player_status(0, 1, 0),
        Request::player_removal(0, 1),
        Request::construction(
            0,
            &crate::construction::Command {
                category: 7,
                rectangle: [0, 0, 1, 1],
                height: 1,
                kind: 0,
                business: 0,
                variation: 0,
                quality: 0,
                owner: 2,
                components: [0.; 4],
            },
        ),
        Request::transfer(
            0,
            Transfer {
                category: 7,
                owner: 2,
                amount: 1,
                due: 0,
            },
        ),
        Request::event_card(
            0,
            &crate::event_cards::lifecycle::Command {
                card: 0,
                player: 1,
                target: 0,
            },
        ),
    ]);
    for kind in [0x16, 0x19, 0x1d, 0x1e, 0x1f, 0x20, 0x27, 0x28, 0x29, 0x2a] {
        requests.push(auction(kind, if kind == 0x1f { 2 } else { 0 }, &[]));
    }
    requests
}

#[test]
fn every_command_schema_rejects_bad_extents_and_rows_without_ending_the_host_city() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (host, client, peer) = crate::network::lobby::worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let mut adapter = Adapter::new(hb, true, 0, vec![Some(0), Some(peer)]).unwrap();
    let mut serial = 0;
    for request in all_kinds() {
        let mut probes = Vec::new();
        for len in [0, request.payload.len() - 1, request.payload.len() + 1, 128] {
            let mut bad = request.clone();
            bad.payload.resize(len, 0xff);
            probes.push(bad);
        }
        let mut bad = request;
        bad.owner = u8::MAX;
        probes.push(bad);
        for mut bad in probes {
            bad.serial = serial;
            client
                .send_gameplay(cb, None, Message::CommandRequest(bad.clone()))
                .unwrap();
            // Repeated identical descriptors must remain harmless too.
            client
                .send_gameplay(cb, None, Message::CommandRequest(bad))
                .unwrap();
            serial += 1;
        }
    }
    client
        .submit_chat(b"bad command table complete".to_vec(), None)
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while !host.chat_view().is_some_and(|v| {
        v.lines
            .iter()
            .any(|l| l.text.ends_with(b"bad command table complete"))
    }) {
        assert!(Instant::now() < until, "bad command burst stalled");
        thread::sleep(Duration::from_millis(2));
    }
    adapter
        .pump(
            &host,
            100,
            &mut session.queue,
            &mut session.world.city.categories,
            Targets::default(),
            &mut session.world.city.pause,
            &mut session.tasks,
        )
        .unwrap();
    assert!(session.queue.snapshot().unwrap().is_empty());
    for _ in 0..5 {
        session.tick(&image, &board);
    }
    assert!(session.world.clock.timing[0] > 100);
    assert_eq!(session.network_ended, 0);
    assert!(!session.controls.abort);
    host.validate_binding(hb).unwrap();
}

#[test]
fn bad_authority_business_targets_cross_loopback_then_drain_on_both_peers() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = TestSession::new(&image, &board);
    let mut right = TestSession::new(&image, &board);
    let (host, client, peer) = crate::network::lobby::worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let mut authority = Adapter::new(hb, true, 0, vec![Some(0), Some(peer)]).unwrap();
    let mut replica = Adapter::new(cb, false, peer, vec![Some(0), Some(peer)]).unwrap();
    let requests = cases();
    for (order, request) in requests.iter().enumerate() {
        let commit = Commit {
            order: order as u64,
            due: 125,
            request: Request {
                serial: order as u64,
                ..request.clone()
            },
        };
        authority
            .enqueue(
                &commit,
                &mut left.queue,
                &mut left.world.city.categories,
                100,
            )
            .unwrap();
        host.send_gameplay(hb, None, Message::CommandCommit(commit))
            .unwrap();
    }
    let until = Instant::now() + Duration::from_secs(20);
    while replica.next_enqueued < requests.len() as u64 {
        replica
            .pump(
                &client,
                100,
                &mut right.queue,
                &mut right.world.city.categories,
                Targets::default(),
                &mut right.world.city.pause,
                &mut right.tasks,
            )
            .unwrap();
        assert!(Instant::now() < until, "authority table stalled");
        thread::sleep(Duration::from_millis(2));
    }
    for session in [&mut left, &mut right] {
        let buildings = session.world.city.buildings.clone();
        let businesses = session.world.city.ledgers.businesses.clone();
        while session.world.clock.timing[0] < 125 {
            session.tick(&image, &board);
        }
        assert_eq!(session.world.city.buildings, buildings);
        assert_eq!(session.world.city.ledgers.businesses, businesses);
        assert!(session.postings.is_empty());
        assert_eq!(session.network_ended, 0);
        assert!(!session.controls.abort);
    }
    assert_eq!(left.world.city.categories, right.world.city.categories);
    assert_eq!(left.world.city.buildings, right.world.city.buildings);
}

fn bidding(session: &mut TestSession, phase: u32) {
    let c = &mut session.world.city.auction.controller;
    c.reference = 0x700000;
    c.active_count = 1;
    c.record[8] = 1;
    c.record[20] = 1;
    for (at, value) in [
        (4, 7),
        (0x50, u32::MAX),
        (0x54, 0),
        (0x58, 1),
        (0x5c, 0),
        (0x60, u32::MAX),
        (0x68, 50),
        (0x6c, 500),
        (0x74, phase),
    ] {
        put(&mut c.record, at, value);
    }
}

#[test]
fn bad_auction_phases_participants_and_amounts_are_identical_noops() {
    let mut bytes = image_bytes();
    put(&mut bytes, 0x541c7c - 0x400000 + 0x200, 10000);
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (_, binding, _) = owner();
    let mut probes = vec![
        (2, auction(0x1d, 0, &[(20, 7), (24, 5), (28, 1000)])),
        (2, auction(0x27, 0, &[(20, 5 << 8)])), // absent addressed recipient
        (2, auction(0x16, 0, &[(20, 1000), (24, 7 | (6 << 16))])),
        (2, auction(0x20, 0, &[])),
        (2, auction(0x1e, 0, &[])),
        (2, auction(0x1f, 0, &[(20, 4), (24, 5)])),
    ];
    for phase in [0, 2, 3] {
        for (action, participant, amount) in [
            (0, 5, 1000),
            (0, 0, 1000),
            (0, 1, 0),
            (0, 1, u32::MAX),
            (0, 1, 500),
            (0, 1, 20001),
            (0, 1, i32::MAX as u32),
            (1, 0, 0),
            (2, 0, 0),
        ] {
            probes.push((
                phase,
                auction(
                    0x1f,
                    (participant + 1) as u8,
                    &[(20, action), (24, participant), (28, amount)],
                ),
            ));
        }
    }
    for (phase, request) in probes {
        for host in [true, false] {
            let mut session = TestSession::new(&image, &board);
            bidding(&mut session, phase);
            let before = session.world.city.auction.controller.record;
            let categories = session.world.city.categories;
            let mut adapter = Adapter::new(
                binding,
                host,
                if host { 0 } else { 4 },
                vec![Some(0), Some(4)],
            )
            .unwrap();
            let due = if request.payload[16] == 0 { 0 } else { 125 };
            adapter
                .enqueue(
                    &Commit {
                        order: 0,
                        due,
                        request: request.clone(),
                    },
                    &mut session.queue,
                    &mut session.world.city.categories,
                    100,
                )
                .unwrap();
            while session.world.clock.timing[0] < 125 {
                session.tick(&image, &board);
            }
            assert_eq!(
                session.world.city.auction.controller.record, before,
                "kind {:x} phase {phase}, payload {:?}",
                request.kind, request.payload
            );
            assert_eq!(session.world.city.categories, categories);
            assert_eq!(session.world.city.ledgers.players[1].cash, 10000.);
            assert_eq!(session.network_ended, 0);
            assert!(!session.controls.abort);
        }
    }
}

#[test]
fn human_bid_preserves_the_original_credit_allowance_and_rejects_maximum_integer() {
    let mut bytes = image_bytes();
    put(&mut bytes, 0x541c7c - 0x400000 + 0x200, 10000);
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (_, binding, _) = owner();
    for (amount, accepted) in [
        (i32::MAX as u32, false),
        (10001, true),
        (20000, true),
        (20001, false),
    ] {
        for host in [true, false] {
            let mut session = TestSession::new(&image, &board);
            bidding(&mut session, 2);
            let mut adapter = Adapter::new(
                binding,
                host,
                if host { 0 } else { 4 },
                vec![Some(0), Some(4)],
            )
            .unwrap();
            adapter
                .enqueue(
                    &Commit {
                        order: 0,
                        due: 0,
                        request: auction(0x1f, 2, &[(20, 0), (24, 1), (28, amount)]),
                    },
                    &mut session.queue,
                    &mut session.world.city.categories,
                    100,
                )
                .unwrap();
            session.tick(&image, &board);
            let expected = if accepted { amount } else { 500 };
            let retained =
                player_manager::word(&session.world.city.auction.controller.record, 0x6c);
            // Settle the retained winning bid through the actual property
            // transfer command emitted by native closure, at Total+25.
            let c = &mut session.world.city.auction.controller;
            put(&mut c.record, 0x60, 1);
            put(&mut c.record, 0x74, 5);
            let mut outgoing = Vec::new();
            let mut messages = crate::player_messages::Context {
                arena: crate::player_messages::Arena { next: 0x10000 },
                current_player: session.roster.status.current_player,
                network: [true, true],
                prior: [0; 48],
            };
            let mut utilities = economy::Utilities::new([0; 4]);
            live_commands::Runtime {
                city: &mut session.world.city,
                roster: &mut session.roster,
                population: &mut session.population,
                utilities: &mut utilities,
                board: &board,
                event_cards: &mut session.deck,
                message_context: &mut messages,
            }
            .auction_phase(
                &auction(0x20, 0, &[]).auction_payload().unwrap().0,
                &image,
                &mut session.world.clock,
                [true, true],
                |event, _| {
                    if let live_commands::Event::AuctionQueue { descriptor, .. } = event {
                        outgoing.push(descriptor);
                    }
                    Ok(0)
                },
            )
            .unwrap();
            assert_eq!(outgoing.len(), 1);
            let due = session.world.clock.timing[0] + 25;
            adapter
                .enqueue(
                    &Commit {
                        order: 1,
                        due,
                        request: Request::auction(1, 0, outgoing[0], 0),
                    },
                    &mut session.queue,
                    &mut session.world.city.categories,
                    session.world.clock.timing[0],
                )
                .unwrap();
            session.controls.deadline = due + 1;
            while session.world.clock.timing[0] < due {
                session.tick(&image, &board);
            }
            let cash = session.world.city.ledgers.players[1].cash;
            assert_eq!(retained, expected, "bid {amount}, settled cash {cash}");
            assert_eq!(cash, 10000. - expected as f32);
            assert_eq!(session.world.city.categories[7][5], 2);
            assert_eq!(session.network_ended, 0);
        }
    }
}

#[test]
fn targeted_cards_reject_missing_targets_before_releasing_the_deck_or_posting() {
    let (_, binding, _) = owner();
    for subtype in 0..=8 {
        let mut bytes = image_bytes();
        let card = 0x534208 - 0x400000 + 0x200;
        put(&mut bytes, card + 8, subtype);
        put(&mut bytes, card + 12, 6);
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        let board = crate::board::Board::from_v14(&image).unwrap();
        for host in [true, false] {
            let mut session = TestSession::new(&image, &board);
            let buildings = session.world.city.buildings.clone();
            let businesses = session.world.city.ledgers.businesses.clone();
            session.deck.used[0] = 1;
            let before = (
                session.deck.used,
                session.deck.cards,
                session.deck.rng,
                session.deck.remaining,
            );
            let mut adapter = Adapter::new(
                binding,
                host,
                if host { 0 } else { 4 },
                vec![Some(0), Some(4)],
            )
            .unwrap();
            adapter
                .enqueue(
                    &Commit {
                        order: 0,
                        due: 125,
                        request: Request::event_card(
                            0,
                            &crate::event_cards::lifecycle::Command {
                                card: 0,
                                player: 1,
                                target: 599,
                            },
                        ),
                    },
                    &mut session.queue,
                    &mut session.world.city.categories,
                    100,
                )
                .unwrap();
            while session.world.clock.timing[0] < 125 {
                session.tick(&image, &board);
            }
            assert_eq!(
                (
                    session.deck.used,
                    session.deck.cards,
                    session.deck.rng,
                    session.deck.remaining
                ),
                before
            );
            assert_eq!(session.world.city.buildings, buildings);
            assert_eq!(session.world.city.ledgers.businesses, businesses);
            assert!(session.postings.is_empty());
            assert_eq!(session.network_ended, 0);
        }
    }
}

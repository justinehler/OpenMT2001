//! Host-authorized bad targets must be harmless at the live consumer on both peers.
use super::*;
use crate::property_offer;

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
    for mut request in requests.clone().into_iter().filter(|r| r.kind != 0x18) {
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
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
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
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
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
    crate::network::lobby::worker::tests::gameplay_fence(&client, cb, &host);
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
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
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
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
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
            (1, 5, 0),
            (2, 5, 0),
            (0, 0, 1000),
            (0, 1, 0),
            (0, 1, u32::MAX),
            (0, 1, 500),
            (1, 0, 0),
            (2, 0, 0),
        ] {
            // Out-of-turn pass/withdraw is a native command, not bad input.
            if phase == 2 && participant == 0 && matches!(action, 1 | 2) {
                continue;
            }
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
            session.receive_ready(&image, &board, &mut adapter);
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
fn human_bid_uses_retained_amount_even_after_cash_changes() {
    let mut bytes = image_bytes();
    put(&mut bytes, 0x541c7c - 0x400000 + 0x200, 10000);
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (_, binding, _) = owner();
    for (price, amount, accepted) in [
        (500, i32::MAX as u32, false),
        (500, 1001, false),
        (9600, 10001, true),
        (19500, 20000, true),
        (19600, 20001, true),
    ] {
        for host in [true, false] {
            let mut session = TestSession::new(&image, &board);
            bidding(&mut session, 2);
            put(
                &mut session.world.city.auction.controller.record,
                0x6c,
                price,
            );
            session.world.city.ledgers.players[1].cash = -100.;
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
            session.receive_ready(&image, &board, &mut adapter);
            session.tick(&image, &board);
            let expected = if accepted { amount } else { price };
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
            assert_eq!(cash, -100. - expected as f32);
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
        crate::game_data::cards::seed_fixture(&mut bytes, card);
        put(&mut bytes, card + 8, subtype);
        put(&mut bytes, card + 12, 6);
        let image = crate::game_data::test_support::session_image(&bytes).unwrap();
        let board = crate::board::Board::from_v14(&image).unwrap();
        for host in [true, false] {
            let mut session = TestSession::new(&image, &board);
            session.world.city.buildings.truncate(1);
            session.world.city.ledgers.businesses.truncate(1);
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

#[test]
fn delayed_business_commands_keep_native_consumption_after_target_changes() {
    let mut bytes = image_bytes();
    for at in [0x525b00, 0x525b08] {
        let at = at - 0x400000 + 0x200;
        bytes[at..at + 8].copy_from_slice(&3f64.to_le_bytes());
    }
    put(&mut bytes, 0x525034 - 0x400000 + 0x200, 1f32.to_bits());
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    // These are already-admitted commands. Admission's owner/placement rules
    // cannot be rerun against a world that changed during the +25 tick delay.
    for kind in [0x10, 0x11, 0x12, 0x13, 0x15, 0x18] {
        let mut peers = [
            TestSession::new(&image, &board),
            TestSession::new(&image, &board),
        ];
        for (index, session) in peers.iter_mut().enumerate() {
            session.controls.network_enabled = index == 1;
            ready_building(session, 0, 1);
            session.world.city.categories[7][5] = 2;
            let business = &mut session.world.city.ledgers.businesses[0];
            put(business, 0, 0);
            put(business, 4, 0);
            business[8..10].copy_from_slice(&0u16.to_le_bytes());
            put(business, 0x20c, u32::MAX);
            business[0xa] = if kind == 0x15 { 2 } else { 0 };
            business[0x21c] = u8::from(kind != 0x18);
            put(&mut session.world.city.buildings[0], 0x38, 500f32.to_bits());
            if !matches!(kind, 0x10 | 0x11 | 0x18) {
                put(&mut session.world.city.buildings[0], 0x1c, 0);
                session.roster.category_counts[7 * 45] = 1;
            }
            // Demolition after the building changed phase is a native no-op.
            // Open after an ownership change still uses the retained owner.
            // Conversion to the now-current kind still charges and reopens.
            // Sale after an earlier sale uses the current city owner (zero).
            // Takeover after another command made buyer == seller still runs.
            // Terms after business closure still writes the retained pool row.
            let command = match kind {
                0x10 => {
                    put(&mut session.world.city.buildings[0], 0x14, 0);
                    live_commands::Command::Demolish(crate::demolition::Command {
                        category: 7,
                        building: 0,
                        amount: 10.,
                    })
                }
                0x11 => live_commands::Command::Open(crate::business_open::Command {
                    kind: 0,
                    building: 0,
                    owner: 2,
                    stock_argument: 0,
                }),
                0x12 => live_commands::Command::Convert(crate::business_conversion::Command {
                    kind: 0,
                    building: 0,
                    owner: 2,
                }),
                0x13 => live_commands::Command::SellBusiness(crate::business_sale::Command {
                    business: 0,
                    player: 1,
                }),
                0x15 => live_commands::Command::Takeover(crate::business_takeover::Command {
                    building: 0,
                }),
                0x18 => live_commands::Command::Terms(economy::PendingBusinessTerms {
                    business_index: 0,
                    terms: economy::BusinessTerms {
                        stock_targets: [1; 6],
                        prices: [2.; 6],
                        rent: 3.,
                    },
                }),
                _ => unreachable!(),
            };
            session
                .queue
                .submit(command, 100, true, |_| unreachable!())
                .unwrap();
            while session.world.clock.timing[0] < 125 {
                session.try_tick(&image, &board).unwrap_or_else(|error| {
                    panic!("kind {kind:x}, connected {}: {error}", index == 1)
                });
            }
        }
        assert_eq!(
            peers[0].world.city.buildings, peers[1].world.city.buildings,
            "kind {kind:x}"
        );
        assert_eq!(
            peers[0].world.city.ledgers.businesses, peers[1].world.city.ledgers.businesses,
            "kind {kind:x}"
        );
        assert_eq!(peers[0].postings, peers[1].postings, "kind {kind:x}");
    }
}

#[test]
fn every_progress_transition_and_timeout_reaches_the_connected_consumer() {
    use crate::ai_messages::offers::auction::progress;
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    // Opening, bidding, winner, no-sale/tied passes, and both result timeouts.
    for (case, (phase, winner, no_sale, expected)) in [
        (0, u32::MAX, false, 1),
        (1, u32::MAX, false, 2),
        (2, 1, false, 3),
        (2, u32::MAX, true, 4),
        (2, u32::MAX, true, 4),
        (3, 1, false, 5),
        (4, u32::MAX, true, 5),
    ]
    .into_iter()
    .enumerate()
    {
        let mut session = TestSession::new(&image, &board);
        bidding(&mut session, phase);
        let c = &mut session.world.city.auction.controller;
        put(&mut c.record, 0x60, winner);
        put(&mut c.record, 0x78, 150);
        c.record[0x70] = u8::from(no_sale);
        if phase == 2 && no_sale {
            c.record[0x70] = 0;
            if case == 3 {
                // No eligible bidders remain.
                c.record[8] = 0;
                c.record[20] = 0;
            } else {
                // Every remaining participant passed (a tied no-sale).
                put(&mut c.record, 0x64, 2);
            }
            crate::ai_messages::offers::auction::rotate(
                (&mut c.record[..128]).try_into().unwrap(),
                2,
                false,
                &mut |_, _| Ok(()),
            )
            .unwrap();
            assert_eq!(c.record[0x70], 1);
        }
        let mut commands = Vec::new();
        progress::update(
            &mut progress::World {
                record: (&mut c.record[..128]).try_into().unwrap(),
                selected: &mut [0; 2],
                active: &[1, 1],
                network: [true, true],
                command_prior: [[0; 32]; 2],
                opening: &mut 0,
            },
            |call, _| {
                if let progress::Call::Queue { descriptor, .. } = call {
                    let mut d = [0; 52];
                    d[..32].copy_from_slice(&descriptor);
                    commands.push(d);
                }
                Ok(())
            },
        )
        .unwrap();
        let mut messages = crate::player_messages::Context {
            arena: crate::player_messages::Arena { next: 0x10000 },
            current_player: session.roster.status.current_player,
            network: [true, true],
            prior: [0; 48],
        };
        let mut utilities = economy::Utilities::new([0; 4]);
        let mut runtime = live_commands::Runtime {
            city: &mut session.world.city,
            roster: &mut session.roster,
            population: &mut session.population,
            utilities: &mut utilities,
            board: &board,
            event_cards: &mut session.deck,
            message_context: &mut messages,
        };
        // Kind 32 is delayed; the immediate phase-5 action applies first.
        commands.sort_by_key(|d| u8::from(player_manager::word(d, 4) == 0x20));
        for d in &commands {
            runtime
                .auction_phase(d, &mut session.world.clock, [true, true], |_, _| Ok(0))
                .unwrap();
        }
        assert_eq!(
            player_manager::word(&runtime.city.auction.controller.record, 0x74),
            expected
        );
        assert_eq!(
            runtime.city.auction.controller.active_count,
            u32::from(expected != 5)
        );
    }
}

#[test]
fn targeted_cards_keep_native_stale_target_effects_and_deck_release() {
    let board_bytes = image_bytes();
    let board_image = crate::pe::PeImage::parse(&board_bytes).unwrap();
    let board = crate::board::Board::from_v14(&board_image).unwrap();
    for subtype in [0, 2, 3, 4, 8] {
        let mut bytes = image_bytes();
        let card = 0x534208 - 0x400000 + 0x200;
        crate::game_data::cards::seed_fixture(&mut bytes, card);
        put(&mut bytes, card + 8, subtype);
        put(&mut bytes, card + 12, 6);
        let image = crate::game_data::test_support::session_image(&bytes).unwrap();
        let mut peers = [
            TestSession::new(&image, &board),
            TestSession::new(&image, &board),
        ];
        for (index, session) in peers.iter_mut().enumerate() {
            session.controls.network_enabled = index == 1;
            session.deck.used[0] = 1;
            // Demolition clears the building's business link. A targeted card
            // can still arrive afterwards: the native consumer releases it and
            // runs its notification tail (subtype 8 returns early).
            put(&mut session.world.city.buildings[0], 0x1c, u32::MAX);
            session
                .queue
                .submit(
                    live_commands::Command::EventCard(crate::event_cards::lifecycle::Command {
                        card: 0,
                        player: 1,
                        target: 0,
                    }),
                    100,
                    true,
                    |_| unreachable!(),
                )
                .unwrap();
            while session.world.clock.timing[0] < 125 {
                session.try_tick(&image, &board).unwrap();
            }
            assert_eq!(session.deck.used[0], 0, "subtype {subtype}");
        }
        assert_eq!(
            peers[0].world.city.ledgers.businesses,
            peers[1].world.city.ledgers.businesses
        );
        assert_eq!(peers[0].world.city.buildings, peers[1].world.city.buildings);
    }
}

#[test]
fn authority_status_and_removal_need_a_retained_roster_row() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (_, binding, _) = owner();
    let mut requests = (0..=4)
        .map(|reason| Request::player_status(0, 5, reason))
        .collect::<Vec<_>>();
    requests.push(Request::player_removal(0, 5));
    for request in requests {
        for host in [true, false] {
            let mut session = TestSession::new(&image, &board);
            // Transport slots are not evidence that the city has that many
            // players. A host can name a transport-valid absent city row.
            let mut adapter = Adapter::new(
                binding,
                host,
                if host { 0 } else { 4 },
                vec![Some(0), Some(4), None, None, None, None],
            )
            .unwrap();
            let before = session
                .roster
                .manager
                .players
                .iter()
                .map(|p| p.bytes.clone())
                .collect::<Vec<_>>();
            adapter
                .enqueue(
                    &Commit {
                        order: 0,
                        due: 125,
                        request: request.clone(),
                    },
                    &mut session.queue,
                    &mut session.world.city.categories,
                    100,
                )
                .unwrap();
            while session.world.clock.timing[0] < 125 {
                session.try_tick(&image, &board).unwrap();
            }
            assert_eq!(
                session
                    .roster
                    .manager
                    .players
                    .iter()
                    .map(|p| p.bytes.clone())
                    .collect::<Vec<_>>(),
                before
            );
            assert!(session.queue.snapshot().unwrap().is_empty());
            assert_eq!(session.network_ended, 0);
            assert!(!session.controls.abort);
            assert!(!session.world.city.result_notice);
        }
    }
}

/// A remote peer's amounts must be ones a quote function gives (issue 1295:
/// four f32::MAX construction components ended the game for every peer).
#[test]
fn authority_drops_amounts_no_quote_gives_and_keeps_honest_ones() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (host, client, peer) = crate::network::lobby::worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let mut adapter = Adapter::new(hb, true, 0, vec![Some(0), Some(peer)]).unwrap();
    // Invented charges, so an honest quote is not all zeroes: a utility rate
    // on the business and one priced stock line.
    let catalog = &mut session.world.city.catalog;
    catalog.info.row_mut(4).unwrap()[0x60..0x64].copy_from_slice(&2f32.to_le_bytes());
    catalog.info.row_mut(4).unwrap()[0x58..0x5c].copy_from_slice(&3f32.to_le_bytes());
    catalog.info.row_mut(4).unwrap()[0x4c] = 1;
    catalog.products[4][0] = [0, 1f32.to_bits()];
    session.world.city.commodities.rows[0][0x14..0x18].copy_from_slice(&5f32.to_le_bytes());
    let mut command = crate::construction::Command {
        category: 7,
        rectangle: [0, 0, 1, 1],
        height: 2,
        kind: 0,
        business: 4,
        variation: 0,
        quality: 0,
        owner: 2,
        components: [0.; 4],
    };
    crate::live_commands::quote(
        &mut command,
        &mut session.world.city,
        &session.roster,
        &image,
        12,
    )
    .unwrap();
    let honest = command.components;
    assert!(honest[1] > 0. && honest[3] > 0., "{honest:?}");
    // A second lot, quoted before 06:00, so both honest commands are admitted.
    let mut early = crate::construction::Command {
        rectangle: [5, 5, 6, 6],
        ..command.clone()
    };
    crate::live_commands::quote(
        &mut early,
        &mut session.world.city,
        &session.roster,
        &image,
        1,
    )
    .unwrap();
    let with = |components| crate::construction::Command {
        components,
        ..command.clone()
    };
    let mut refused = vec![with([f32::MAX; 4]), with([-f32::MAX; 4])];
    for index in 0..4 {
        for amount in [f32::MAX, honest[index] * 2. + 1., -1.] {
            let mut components = honest;
            components[index] = amount;
            refused.push(with(components));
        }
    }
    let mut serial = 0;
    let send = |request: Request| {
        client
            .send_gameplay(cb, None, Message::CommandRequest(request))
            .unwrap();
    };
    for command in &refused {
        send(Request::construction(serial, command));
        serial += 1;
    }
    for command in [&command, &early] {
        send(Request::construction(serial, command));
        serial += 1;
    }
    crate::network::lobby::worker::tests::gameplay_fence(&client, cb, &host);
    let city = &mut session.world.city;
    let mut targets = Targets::new(&city.buildings, &city.ledgers.businesses, &city.categories);
    targets.quotes = Some(
        Quotes::new(
            &image,
            &city.building_parameters,
            &city.catalog,
            &city.commodities,
            &city.categories,
            city.definitions.reset_values(),
        )
        .unwrap(),
    );
    adapter
        .pump(
            &host,
            100,
            &mut session.queue,
            &mut city.categories,
            targets,
            &mut city.pause,
            &mut session.tasks,
        )
        .unwrap();
    // Only the two honest quotes were committed, with their own amounts.
    let committed: Vec<_> = session
        .queue
        .snapshot()
        .unwrap()
        .into_iter()
        .map(|(.., command)| match command {
            live_commands::Command::Build(command) => command.components,
            _ => panic!("unexpected command family"),
        })
        .collect();
    assert_eq!(committed, [honest, early.components]);
}
/// Issue 1295: business terms, direct transfers, offers and acceptances.
#[test]
fn authority_drops_terms_transfers_and_offers_no_player_sends() {
    let mut bytes = image_bytes();
    for address in [0x52502c, 0x525248, 0x525b1c, 0x525b20] {
        put(&mut bytes, address - 0x400000 + 0x200, 1.0f32.to_bits());
    }
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (host, client, peer) = crate::network::lobby::worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let mut adapter = Adapter::new(hb, true, 0, vec![Some(0), Some(peer), None]).unwrap();
    let city = &mut session.world.city;
    // The client's business, holding one price far above the arrows' reach,
    // as a computer player's pricing can leave it.
    let business = &mut city.ledgers.businesses[3];
    business[0x21c] = 1;
    business[0xa] = 2;
    business[8..10].copy_from_slice(&5u16.to_le_bytes());
    business[0x1c8..0x1cc].copy_from_slice(&1e9f32.to_le_bytes());
    let building = &mut city.buildings[5];
    building[0x3f] = 1;
    for (at, value) in [(0, 5), (0x14, 4), (0x1c, 3)] {
        put(building, at, value);
    }
    let category = &mut city.categories[7];
    category[0x84..0x88].copy_from_slice(&50f32.to_le_bytes());
    let value = crate::ai_messages::offers::execution::category_value(category, &image)
        .unwrap()
        .to_f32() as i32;
    let mut panel = property_offer::Panel {
        visible: 1,
        ..Default::default()
    };
    let mut owned = *category;
    owned[5] = 1;
    property_offer::display(&mut panel, &owned, 0, false, &image).unwrap();
    let (sale, maximum) = (panel.amount as i32, panel.maximum as i32);
    assert!(value > 0 && value < maximum, "{value}");

    let honest_terms = |price: f32, inherited: f32, rent: f32| economy::PendingBusinessTerms {
        business_index: 3,
        terms: economy::BusinessTerms {
            stock_targets: [4; 6],
            prices: [price, inherited, 0., 0., 0., 0.],
            rent,
        },
    };
    // The arrows stop moving at 2^21.
    let ceiling = 2_097_152.;
    assert_eq!(economy::adjust_price(ceiling, true, false), ceiling);
    let honest = [
        honest_terms(0.1, 1e9, 0.),
        honest_terms(ceiling, 12.5, ceiling),
    ];
    let refused = [
        honest_terms(f32::MAX, 0., 1.),
        honest_terms(1., 2e9, 1.),
        honest_terms(1., 0., f32::MAX),
        honest_terms(-1., 0., 1.),
        honest_terms(1., 0., 2_097_153.),
    ];
    let accept = |amount: i32, bidder: u32| {
        let mut descriptor = [0; 52];
        for (at, word) in [(4, 0x1d), (20, 7), (24, bidder), (28, amount as u32)] {
            put(&mut descriptor, at, word);
        }
        descriptor[16] = 1;
        descriptor
    };
    let mut requests = Vec::new();
    let serial = std::cell::Cell::new(0);
    let next = || {
        serial.set(serial.get() + 1);
        serial.get()
    };
    for terms in honest.iter().chain(&refused) {
        requests.push(Request::terms(next(), 2, terms));
    }
    requests.push(Request::transfer(
        next(),
        Transfer {
            category: 7,
            owner: 2,
            amount: -i32::MAX,
            due: 0,
        },
    ));
    // The host's person proposed within the panel's range, or did not; the
    // computer player in row 3 may name any amount that is not negative.
    for (amount, bidder) in [
        (value, 0),
        (maximum + 1, 0),
        (i32::MAX, 0),
        (maximum + 1, 2),
        (-1, 2),
    ] {
        requests.push(Request::auction(next(), 2, accept(amount, bidder), 0));
    }
    requests.push(Request::auction(next(), 2, accept(value, 0), u32::MAX / 2));
    for request in requests {
        client
            .send_gameplay(cb, None, Message::CommandRequest(request))
            .unwrap();
    }
    let offer = |kind: u32, amount: i32| {
        let mut packet = [0; 48];
        for (at, word) in [(4, kind), (0x18, 7), (0x1c, amount as u32)] {
            put(&mut packet, at, word);
        }
        packet[0x14] = 1;
        packet[0x15] = 0xff;
        packet
    };
    let offers = [offer(0x23, value), offer(0x23, maximum), offer(0x22, sale)];
    for packet in offers.iter().copied().chain([
        offer(0x23, maximum + 1),
        offer(0x23, i32::MAX),
        offer(0x23, -1),
        offer(0x22, sale + 1),
        offer(0x22, i32::MAX),
    ]) {
        client
            .send_gameplay(cb, None, Message::PlayerMessage(packet))
            .unwrap();
    }
    crate::network::lobby::worker::tests::gameplay_fence(&client, cb, &host);
    let city = &mut session.world.city;
    let mut targets = Targets::new(&city.buildings, &city.ledgers.businesses, &city.categories);
    targets.quotes = Some(
        Quotes::new(
            &image,
            &city.building_parameters,
            &city.catalog,
            &city.commodities,
            &city.categories,
            city.definitions.reset_values(),
        )
        .unwrap(),
    );
    adapter
        .pump(
            &host,
            100,
            &mut session.queue,
            &mut city.categories,
            targets,
            &mut city.pause,
            &mut session.tasks,
        )
        .unwrap();
    let mut terms = Vec::new();
    let mut accepted = Vec::new();
    for (.., command) in session.queue.snapshot().unwrap() {
        match command {
            live_commands::Command::Terms(command) => {
                terms.push((command.terms.prices, command.terms.rent));
            }
            live_commands::Command::Auction { descriptor } => accepted.push((
                crate::player_manager::word(descriptor, 28) as i32,
                crate::player_manager::word(descriptor, 24),
            )),
            _ => panic!("unexpected command family"),
        }
    }
    assert_eq!(terms, honest.map(|c| (c.terms.prices, c.terms.rent)));
    assert_eq!(accepted, [(value, 0), (maximum + 1, 2)]);
    let received: Vec<_> = std::iter::from_fn(|| adapter.next_player_message()).collect();
    assert_eq!(received, offers);
}

/// Retained computed amounts can exceed the arrow ceiling; hostile amounts
/// still have to fit the property's possible valuation history.
#[test]
fn property_offer_validation_admits_retained_values_above_arrow_maximum() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let mut data = crate::game_data::test_support::session_defaults_for_image(&image);
    crate::game_data::test_support::author(
        &mut data,
        crate::game_data::ai::OFFER_VALUATION,
        crate::game_data::ai::OfferValuation {
            prestige_scale: 1.,
            prestige_offset: 0.,
            property_scale: 1.,
            value_scale: 1.,
            rounding_offset: 0.,
            integer_scale: 1.,
        },
    );
    let image = crate::pe::PeImage::with_test_game_data(&bytes, data).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let city = &mut session.world.city;
    let category = 7;
    let retained = 287_600;
    city.categories[category][0x84..0x88].copy_from_slice(&(retained as f32).to_le_bytes());
    let mut base = city.definitions.reset_values();
    base[category] = (retained as f32).to_bits();
    let quotes = Quotes::new(
        &image,
        &city.building_parameters,
        &city.catalog,
        &city.commodities,
        &city.categories,
        base,
    )
    .unwrap();
    let mut targets = Targets::new(&city.buildings, &city.ledgers.businesses, &city.categories);
    targets.quotes = Some(quotes);
    let mut panel = property_offer::Panel {
        visible: 1,
        ..Default::default()
    };
    property_offer::display(&mut panel, &city.categories[category], 0, false, &image).unwrap();
    assert!(retained > panel.maximum as i32);
    // Increment clamps to maximum even when minimum lies above it.
    for (amount, admitted) in [
        (retained, true),
        (panel.maximum as i32, true),
        (retained / 2, false),
        (retained * 2, false),
        (i32::MAX, false),
        (i32::MIN, false),
        (-1, false),
        (0, false),
    ] {
        let mut packet = [0; 48];
        put(&mut packet, 4, 0x23);
        put(&mut packet, 0x18, category as u32);
        put(&mut packet, 0x1c, amount as u32);
        assert_eq!(
            !targets.dishonest_offer(&packet),
            admitted,
            "offer {amount}"
        );
        let mut descriptor = [0; 52];
        descriptor[16] = 1;
        put(&mut descriptor, 4, 0x1d);
        put(&mut descriptor, 20, category as u32);
        put(&mut descriptor, 24, 0);
        put(&mut descriptor, 28, amount as u32);
        let request = Request::auction(0, 2, descriptor, 0);
        assert_eq!(
            !targets.dishonest(&request, &[Some(0)]).unwrap(),
            admitted,
            "acceptance {amount}"
        );
    }
}

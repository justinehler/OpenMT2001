//! Sole-survivor promotion over real loopback workers, retaining client ingress
//! ordering, the inherited ceiling, and the reason-2 auction barrier.
use super::*;
use crate::network::{SessionLink, lobby::worker, synchronization::Synchronization};
use std::{
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(60);

fn link(worker: worker::Handle, peer: u8) -> SessionLink {
    let binding = worker.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(peer)];
    SessionLink {
        binding,
        commands: Adapter::new(binding, false, peer, owners.clone()).unwrap(),
        synchronization: Synchronization::new(binding, false, peer, owners).unwrap(),
        worker,
    }
}
fn pump(link: &mut SessionLink, session: &mut TestSession) {
    let tick = session.world.clock.timing[0];
    link.commands
        .pump(
            &link.worker,
            tick,
            &mut session.queue,
            &mut session.world.city.categories,
            Targets::default(),
            &mut session.world.city.pause,
            &mut session.tasks,
        )
        .unwrap();
}
fn wait_for_handoff(link: &mut SessionLink, session: &mut TestSession) {
    let limit = Instant::now() + WAIT;
    loop {
        pump(link, session);
        if link.commands.take_promotion() {
            break;
        }
        assert!(Instant::now() < limit, "promotion was not delivered");
        thread::sleep(Duration::from_millis(5));
    }
    // The adapter must still be a client until the Session drains sync ingress.
    assert!(!link.commands.is_host());
    assert!(!link.worker.host_lost());
    crate::session::tick::promote_connection(
        link,
        &mut session.world.city.pause,
        &mut session.tasks,
    )
    .unwrap();
    assert!(link.commands.is_host());
}
fn remove_promoted_departures(link: &mut SessionLink, session: &mut TestSession) {
    assert!(
        link.commands.connection_ended(0),
        "handoff omitted the old host"
    );
    remove_departed(link, session);
}
fn remove_departed(link: &mut SessionLink, session: &mut TestSession) {
    link.commands
        .remove_departed(
            &link.worker,
            &session.roster.manager.players,
            &mut session.queue,
            &mut session.world.city.categories,
            session.world.clock.timing[0],
        )
        .unwrap();
}
fn configure(link: &SessionLink, session: &mut TestSession) {
    session.controls.network_enabled = true;
    session.controls.network_override = link.commands.is_host();
    session.controls.deadline = link.commands.deadline();
}
fn advance(
    link: &mut SessionLink,
    session: &mut TestSession,
    image: &crate::pe::PeImage<'_>,
    board: &crate::board::Board,
) {
    pump(link, session);
    remove_departed(link, session);
    configure(link, session);
    session.tick_with(image, board, |event, clock, city, _, controls, tasks| {
        link.commands.reach_ceiling(
            &link.worker,
            event,
            clock.timing[0],
            controls,
            &mut city.pause,
            tasks,
        )?;
        Ok(())
    });
}

#[test]
fn sole_survivor_admits_old_commits_then_promotes_and_commits_departure() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.clock.timing[0] = 10;
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    let mut authority = Adapter::new(hb, true, 0, vec![Some(0), Some(peer)]).unwrap();
    authority
        .submit(
            &host,
            live_commands::Command::PropertyTransfer {
                category: 7,
                owner: 1,
                amount: 500,
            },
            &mut crate::live_commands::Queue::default(),
            &mut [[0; 0x17c]; 52],
            Targets::default(),
            10,
        )
        .unwrap();
    worker::tests::gameplay_fence(&host, hb, &link.worker);
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    assert_eq!(session.queue.snapshot().unwrap().len(), 1);
    assert_eq!(link.commands.next_enqueued, 1);
    // The handoff retains departure, but only the new authority commits removal.
    remove_promoted_departures(&mut link, &mut session);
    let queue = session.queue.snapshot().unwrap();
    assert_eq!(queue.len(), 3);
    assert!(queue.iter().all(|entry| entry.1 == 35));
    assert!(matches!(
        queue[1].4,
        live_commands::Command::OutcomeNotice {
            player: 0,
            reason: 3
        }
    ));
    assert!(matches!(
        queue[2].4,
        live_commands::Command::Eliminate { slot: 0 }
    ));
    assert_eq!(link.commands.next_enqueued, 3);
    while session.world.clock.timing[0] < 60 {
        advance(&mut link, &mut session, &image, &board);
    }
    assert_eq!(session.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(session.roster.manager.players[1].bytes[0x10], 1);
    assert!(session.queue.snapshot().unwrap().is_empty());
    assert!(
        link.commands.deadline() > 25,
        "new authority never granted kind 8"
    );
    // The same objective evaluator the Session runs sees the new authority:
    // No Objective plays on, while an objective reports the last survivor.
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.city.objective.kind = 0;
    let (commands, _) =
        super::outcome_tests::evaluate(&mut session, &image, link.commands.is_host());
    assert!(commands.is_empty());
    session.world.city.objective.kind = 6;
    let (commands, _) =
        super::outcome_tests::evaluate(&mut session, &image, link.commands.is_host());
    assert_eq!(commands.len(), 1);
    assert!(matches!(
        commands[0],
        live_commands::Command::OutcomeNotice {
            player: 1,
            reason: 4
        }
    ));
    for command in commands {
        link.commands
            .submit(
                &link.worker,
                command,
                &mut session.queue,
                &mut session.world.city.categories,
                Targets::default(),
                60,
            )
            .unwrap();
    }
    assert_eq!(session.queue.snapshot().unwrap()[0].1, 85);
}

/// The host loses a decided game and leaves while the winner is still behind
/// the evaluation tick: the successor's own evaluator queues its result behind
/// the inherited ceiling, and the old host's departure must not overtake it.
#[test]
fn queued_result_commits_before_the_departed_hosts_removal() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.clock.timing[0] = 10;
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    let mut authority = Adapter::new(hb, true, 0, vec![Some(0), Some(peer)]).unwrap();
    // The old host decides the game at 25 and grants 50.
    for command in [
        live_commands::Command::OutcomeNotice {
            player: 1,
            reason: 2,
        },
        live_commands::Command::Eliminate { slot: 0 },
    ] {
        authority
            .submit(
                &host,
                command,
                &mut crate::live_commands::Queue::default(),
                &mut [[0; 0x17c]; 52],
                Targets::default(),
                25,
            )
            .unwrap();
    }
    authority.grant(&host, 25).unwrap();
    worker::tests::gameplay_fence(&host, hb, &link.worker);
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    assert_eq!(link.commands.deadline(), 50);
    // The successor reaches the same evaluation and repeats the result.
    session.world.clock.timing[0] = 25;
    link.commands
        .submit(
            &link.worker,
            live_commands::Command::OutcomeNotice {
                player: 1,
                reason: 2,
            },
            &mut session.queue,
            &mut session.world.city.categories,
            Targets::default(),
            25,
        )
        .unwrap();
    assert_eq!(session.queue.snapshot().unwrap().len(), 2);
    // A frame without network maintenance past the inherited ceiling's window
    // schedules departures; the next maintenance commits the queued result.
    session.world.clock.timing[0] = 26;
    remove_departed(&mut link, &mut session);
    pump(&mut link, &mut session);
    remove_departed(&mut link, &mut session);
    let queued: Vec<_> = session
        .queue
        .snapshot()
        .unwrap()
        .into_iter()
        .map(|entry| (entry.1, entry.4))
        .collect();
    assert!(
        matches!(
            queued.as_slice(),
            [
                (
                    50,
                    live_commands::Command::OutcomeNotice {
                        player: 1,
                        reason: 2
                    }
                ),
                (50, live_commands::Command::Eliminate { slot: 0 }),
                (
                    51,
                    live_commands::Command::OutcomeNotice {
                        player: 1,
                        reason: 2
                    }
                ),
                (
                    51,
                    live_commands::Command::OutcomeNotice {
                        player: 0,
                        reason: 3
                    }
                ),
                (51, live_commands::Command::Eliminate { slot: 0 }),
            ]
        ),
        "queued result or departure out of order"
    );
}

#[test]
fn promotion_with_a_departed_auction_bidder_resolves_once_and_keeps_ticking() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.clock.timing[0] = 10;
    session.world.clock.timing[5] = 2;
    // A live bidding snapshot: the survivor bid 500 and the host has the turn.
    // No original assets or announcement wait are needed to reach this phase.
    let controller = &mut session.world.city.auction.controller;
    controller.reference = 0x100000;
    controller.active_count = 1;
    controller.record[8] = 1;
    controller.record[20] = 1;
    for (at, value) in [
        (4, 7),
        (0x50, u32::MAX),
        (0x58, 0),
        (0x5c, 1),
        (0x60, u32::MAX),
        (0x6c, 500),
        (0x74, 2),
    ] {
        put(&mut controller.record, at, value);
    }
    controller.record[0x7c] = 1;
    session.world.city.categories[7][0x6c] = 1;
    let (host, client, peer) = worker::tests::playing_pair(false);
    host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    link.synchronization.enable(&mut session.tasks).unwrap();
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    remove_promoted_departures(&mut link, &mut session);
    let until = Instant::now() + WAIT;
    while session.world.clock.timing[0] < 300 {
        remove_departed(&mut link, &mut session);
        session.auction_frame(
            &image,
            &board,
            &mut link.commands,
            &mut link.synchronization,
            &link.worker,
            true,
        );
        assert!(
            Instant::now() < until,
            "auction stalled at {}",
            session.world.clock.timing[0]
        );
    }
    assert_eq!(session.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(session.world.city.auction.controller.active_count, 0);
    assert_eq!(
        session.world.city.categories[7][5], 2,
        "departed host cannot win"
    );
    assert_eq!(
        session.applied.iter().filter(|&&kind| kind == 0x20).count(),
        1
    );
    assert!(session.queue.snapshot().unwrap().is_empty());
}

#[test]
fn promotion_releases_reason_one_at_the_inherited_ceiling() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.clock.timing[0] = 25;
    let (host, client, peer) = worker::tests::playing_pair(false);
    host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    pause_at_limit(&mut session.world.city.pause, &mut session.tasks).unwrap();
    assert_eq!(session.world.city.pause.bytes[1], 1);
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    assert_eq!(session.world.city.pause.bytes[1], 0);
    assert!(!session.world.city.pause.has_reason());
    remove_promoted_departures(&mut link, &mut session);
    let queue = session.queue.snapshot().unwrap();
    assert_eq!(queue.len(), 2);
    assert!(queue.iter().all(|entry| entry.1 == 50));
    while session.world.clock.timing[0] < 60 {
        advance(&mut link, &mut session, &image, &board);
    }
    assert!(link.commands.deadline() > 25);
    assert_eq!(session.roster.manager.players[0].bytes[0x10], 0);
}

// Exercise the interval after Promoted is delivered but before the worker
// publishes Lost. Keep the host alive so no asynchronous loss can mask it.
#[test]
fn promotion_retains_departure_before_the_worker_publishes_lost() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.world.clock.timing[0] = 25;
    let (host, client, peer) = worker::tests::playing_pair(false);
    host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    let mut departed = [false; crate::network::SLOTS];
    departed[0] = true;
    link.commands
        .receive_promotion(link.binding, departed)
        .unwrap();
    assert!(link.commands.take_promotion());
    assert!(!link.commands.is_host());
    crate::session::tick::promote_connection(
        &mut link,
        &mut session.world.city.pause,
        &mut session.tasks,
    )
    .unwrap();
    pump(&mut link, &mut session);
    assert_eq!(
        link.commands.deadline(),
        25,
        "departure must precede the grant"
    );
    assert!(link.commands.connection_ended(0));
    remove_departed(&mut link, &mut session);
    let queue = session.queue.snapshot().unwrap();
    assert_eq!(queue.len(), 2);
    assert!(queue.iter().all(|entry| entry.1 == 50));
    // The later Lost notification must not schedule a second removal.
    link.commands.lose_peer(0).unwrap();
    assert!(!link.commands.connection_ended(1));
    assert!(link.commands.departures.is_empty());
    pump(&mut link, &mut session);
    assert_eq!(link.commands.deadline(), 50);
}

#[test]
fn promotion_drains_old_host_barrier_as_a_client_then_closes_reason_two() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.clock.timing[0] = 10;
    let (host, client, peer) = worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    link.synchronization
        .barrier
        .open(&mut session.world.city.pause, &mut session.tasks)
        .unwrap();
    pause_at_limit(&mut session.world.city.pause, &mut session.tasks).unwrap();
    host.send_synchronization(
        hb,
        None,
        Message::Barrier {
            sender: 0,
            complete: 0,
        },
    )
    .unwrap();
    // This FIFO fence leaves the barrier unconsumed in its separate ingress.
    host.submit_chat(b"barrier sent".to_vec(), None).unwrap();
    let limit = Instant::now() + WAIT;
    while !link.worker.chat_view().is_some_and(|view| {
        view.lines
            .iter()
            .any(|line| line.text.ends_with(b"barrier sent"))
    }) {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    assert_eq!(session.world.city.pause.bytes[1], 0);
    assert_eq!(session.world.city.pause.bytes[2], 1);
    for _ in 0..5 {
        link.synchronization
            .pump(
                &link.worker,
                [true, true, false, false, false, false],
                &mut session.world.city.pause,
                &mut session.tasks,
            )
            .unwrap();
    }
    assert!(!session.world.city.pause.has_reason());
    // Barrier closes without waiting for the old host's scheduled removal.
    assert_eq!(session.roster.manager.players[0].bytes[0x10], 1);
    assert_eq!(session.world.clock.timing[0], 10);
}

#[test]
fn requests_sent_to_the_dead_host_keep_their_pending_flags() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    session.roster.status.current_player = session.roster.manager.players[1].reference;
    session.world.clock.timing[0] = 10;
    ready_building(&mut session, 0, 2);
    session.world.city.buildings[0][0x3c] = 1;
    let (host, client, peer) = worker::tests::playing_pair(false);
    host.bind_world(1).unwrap();
    let mut link = link(client, peer);
    let targets = Targets::new(
        &session.world.city.buildings,
        &session.world.city.ledgers.businesses,
        &session.world.city.categories,
    );
    link.commands
        .submit(
            &link.worker,
            live_commands::Command::Demolish(crate::demolition::Command {
                category: 7,
                building: 0,
                amount: 0.,
            }),
            &mut session.queue,
            &mut session.world.city.categories,
            targets,
            10,
        )
        .unwrap();
    worker::tests::gameplay_fence(&link.worker, link.binding, &host);
    // No authority adapter ever committed the request it received.
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    pump(&mut link, &mut session);
    link.commands.release_dropped(
        &mut session.world.city.buildings,
        &session.world.city.ledgers.businesses,
    );
    assert_eq!(session.world.city.buildings[0][0x3c], 1);
    assert!(session.queue.snapshot().unwrap().is_empty());
}

fn three_session(
    image: &crate::pe::PeImage<'_>,
    board: &crate::board::Board,
    local: usize,
) -> TestSession {
    let mut session = TestSession::new(image, board);
    let mut player = player_manager::Player {
        reference: 0x3000,
        bytes: session.roster.manager.players[0].bytes.clone(),
        auxiliaries: vec![],
    };
    player.bytes[0x1bc] = 2;
    session.roster.manager.players.push(player);
    session
        .roster
        .collect_accounts(&mut session.world.city)
        .unwrap();
    session.roster.status.current_player = session.roster.manager.players[local].reference;
    session.world.clock.timing[0] = 10;
    session
}
fn three_link(worker: worker::Handle, peer: u8, owners: &[Option<u8>]) -> SessionLink {
    let binding = worker.bind_world(u64::from(peer) + 2).unwrap();
    SessionLink {
        binding,
        commands: Adapter::new(binding, false, peer, owners.to_vec()).unwrap(),
        synchronization: Synchronization::new(binding, false, peer, owners.to_vec()).unwrap(),
        worker,
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prefix {
    Equal,
    SuccessorAhead,
    SurvivorAhead,
}
fn three_migration(reuse: bool, prefix: Prefix, farther_deadline: bool) {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (host, mut clients) = if reuse {
        worker::tests::playing_reused_slot()
    } else {
        worker::tests::playing_peers(2)
    };
    let (late, late_peer) = clients.pop().unwrap();
    let (early, early_peer) = clients.pop().unwrap();
    if reuse {
        assert!(early_peer > late_peer);
    }
    let owners = [Some(0), Some(early_peer), Some(late_peer)];
    let hb = host.bind_world(1).unwrap();
    let mut early = three_link(early, early_peer, &owners);
    let mut late = three_link(late, late_peer, &owners);
    let mut left = three_session(&image, &board, 1);
    let mut right = three_session(&image, &board, 2);
    // Deliberately deliver a longer valid old-host prefix to only one survivor.
    // Wait for actual gameplay ingress before killing the authority.
    if prefix != Prefix::Equal {
        let target_peer = if prefix == Prefix::SuccessorAhead {
            early_peer
        } else {
            late_peer
        };
        let target = host.gameplay_owner().lock().unwrap().peers[usize::from(target_peer)]
            .as_ref()
            .map(|p| crate::network::Connection {
                attempt: hb.attempt(),
                slot: target_peer,
                identity: p.identity,
            })
            .unwrap();
        for order in 0..3 {
            host.send_gameplay(
                hb,
                Some(target),
                Message::CommandCommit(Commit {
                    order,
                    due: 35,
                    request: Request::transfer(order, transfer()),
                }),
            )
            .unwrap();
        }
        if prefix == Prefix::SurvivorAhead {
            host.send_gameplay(
                hb,
                Some(target),
                Message::CommandDeadline { after: 3, tick: 30 },
            )
            .unwrap();
        }
    }
    if farther_deadline {
        let state = host.gameplay_owner().lock().unwrap();
        let peer = state.peers[usize::from(late_peer)].as_ref().unwrap();
        let target = crate::network::Connection {
            attempt: hb.attempt(),
            slot: late_peer,
            identity: peer.identity,
        };
        drop(state);
        host.send_gameplay(
            hb,
            Some(target),
            Message::CommandDeadline {
                after: 0,
                tick: 100,
            },
        )
        .unwrap();
        right.world.clock.timing[0] = 75;
    }
    // Chat uses a separate worker channel and cannot fence gameplay sends.
    // Observe the actual ingress before cutting the old authority instead.
    let limit = Instant::now() + WAIT;
    let expected_early = if prefix == Prefix::SuccessorAhead {
        3
    } else {
        0
    };
    let expected_late = if prefix == Prefix::SurvivorAhead {
        3
    } else {
        0
    };
    loop {
        pump(&mut early, &mut left);
        pump(&mut late, &mut right);
        if early.commands.next_enqueued == expected_early
            && late.commands.next_enqueued == expected_late
            && (!farther_deadline || late.commands.deadline() == 100)
            && (prefix != Prefix::SurvivorAhead || late.commands.deadline() == 30)
        {
            break;
        }
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
    drop(host);
    wait_for_handoff(&mut early, &mut left);
    if prefix == Prefix::SurvivorAhead {
        assert_eq!(
            early.commands.next_enqueued, 3,
            "adopt the old prefix before promotion"
        );
        assert_eq!(early.commands.deadline(), 30);
    }
    if farther_deadline {
        assert_eq!(early.commands.deadline(), 100);
        // New commits must be due beyond every survivor's inherited grant.
        while left.world.clock.timing[0] <= 75 {
            assert_eq!(early.commands.next_enqueued, 0);
            advance(&mut early, &mut left, &image, &board);
        }
    }
    remove_promoted_departures(&mut early, &mut left);
    let expected = if prefix == Prefix::Equal { 2 } else { 5 };
    while late.commands.next_enqueued < expected {
        pump(&mut late, &mut right);
        assert!(
            Instant::now() < limit,
            "survivor did not receive the catch-up and departure"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(late.commands.authority, early_peer);
    assert!(!late.commands.is_host());
    assert!(!late.worker.host_lost());
    fn queued(session: &TestSession) -> Vec<(u32, String)> {
        session
            .queue
            .snapshot()
            .unwrap()
            .iter()
            .map(|(_, due, _, _, command)| {
                let description = match command {
                    live_commands::Command::OutcomeNotice { player, reason } => {
                        format!("status {player} {reason}")
                    }
                    live_commands::Command::Eliminate { slot } => format!("remove {slot}"),
                    live_commands::Command::PropertyTransfer {
                        category,
                        owner,
                        amount,
                    } => format!("transfer {category} {owner} {amount}"),
                    _ => panic!("unexpected migration command"),
                };
                (*due, description)
            })
            .collect()
    }
    assert_eq!(queued(&left), queued(&right));
    assert_eq!(early.commands.next_enqueued, late.commands.next_enqueued);
    let limit = Instant::now() + WAIT;
    let mut transfer_ticks = [Vec::new(), Vec::new()];
    while left.world.clock.timing[0].min(right.world.clock.timing[0]) < 400 {
        if left.world.clock.timing[0] < 400 {
            advance(&mut early, &mut left, &image, &board);
        }
        if right.world.clock.timing[0] < 400 {
            advance(&mut late, &mut right, &image, &board);
        }
        for (session, ticks) in [&left, &right].into_iter().zip(&mut transfer_ticks) {
            let applied = session.applied.iter().filter(|&&kind| kind == 0x16).count();
            while ticks.len() < applied {
                ticks.push(session.world.clock.timing[0]);
            }
        }
        assert!(Instant::now() < limit, "survivors stopped ticking");
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(left.world.clock.timing[0], right.world.clock.timing[0]);
    assert_eq!(left.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(right.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(left.applied, right.applied);
    if prefix != Prefix::Equal {
        assert_eq!(transfer_ticks, [vec![35; 3], vec![35; 3]]);
    }
    assert_eq!(early.commands.next_enqueued, late.commands.next_enqueued);
    // The remaining survivor can migrate again after the successor dies.
    drop(early);
    wait_for_handoff(&mut late, &mut right);
    let limit = Instant::now() + WAIT;
    while !late.commands.connection_ended(1) {
        advance(&mut late, &mut right, &image, &board);
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn three_humans_resume_and_tick_on_the_earliest_admitted_successor() {
    three_migration(false, Prefix::Equal, false);
}
#[test]
fn behind_survivor_receives_the_successors_retained_commit_tail() {
    three_migration(false, Prefix::SuccessorAhead, false);
}
#[test]
fn ahead_survivor_supplies_three_old_host_commits_before_successor_promotion() {
    three_migration(false, Prefix::SurvivorAhead, false);
}

#[test]
fn three_humans_choose_admission_rank_after_slot_reuse() {
    three_migration(true, Prefix::Equal, false);
}

#[test]
fn migration_removes_a_no_show_after_the_resume_window() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (host, mut clients) = worker::tests::playing_peers(2);
    let (no_show, absent_peer) = clients.pop().unwrap();
    // This peer never binds its world: its worker cannot reconnect during play.
    let (early, early_peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let mut early = three_link(
        early,
        early_peer,
        &[Some(0), Some(early_peer), Some(absent_peer)],
    );
    let mut session = three_session(&image, &board, 1);
    let started = Instant::now();
    drop(host);
    while started.elapsed() < Duration::from_millis(100) {
        pump(&mut early, &mut session);
        assert!(!early.commands.take_promotion());
        assert!(!early.commands.is_host());
        assert_eq!(early.commands.next_enqueued, 0);
        thread::sleep(Duration::from_millis(5));
    }
    wait_for_handoff(&mut early, &mut session);
    assert!(started.elapsed() >= Duration::from_secs(10));
    remove_promoted_departures(&mut early, &mut session);
    assert!(early.commands.connection_ended(2));
    assert_eq!(session.queue.snapshot().unwrap().len(), 4);
    while session.world.clock.timing[0] < 60 {
        advance(&mut early, &mut session, &image, &board);
    }
    assert_eq!(session.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(session.roster.manager.players[2].bytes[0x10], 0);
    drop(no_show);
}

#[test]
fn successor_inherits_the_farthest_grant_reported_during_resume() {
    three_migration(false, Prefix::Equal, true);
}

#[test]
fn failed_successor_connect_falls_back_to_the_next_admission_rank() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (host, mut clients) = worker::tests::playing_peers(2);
    let (late, late_peer) = clients.pop().unwrap();
    let (early, early_peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    early.bind_world(2).unwrap();
    let mut late = three_link(
        late,
        late_peer,
        &[Some(0), Some(early_peer), Some(late_peer)],
    );
    let mut session = three_session(&image, &board, 2);
    drop(early);
    drop(host);
    wait_for_handoff(&mut late, &mut session);
    remove_promoted_departures(&mut late, &mut session);
    assert!(late.commands.connection_ended(1));
    assert_eq!(session.queue.snapshot().unwrap().len(), 4);
}

fn four_session(
    image: &crate::pe::PeImage<'_>,
    board: &crate::board::Board,
    local: usize,
) -> TestSession {
    let mut session = three_session(image, board, local.min(2));
    let mut player = player_manager::Player {
        reference: 0x4000,
        bytes: session.roster.manager.players[2].bytes.clone(),
        auxiliaries: vec![],
    };
    player.bytes[0x1bc] = 3;
    session.roster.manager.players.push(player);
    session.roster.status.current_player = session.roster.manager.players[local].reference;
    session
        .roster
        .collect_accounts(&mut session.world.city)
        .unwrap();
    session
}

// Both clients must see the same status-3/removal pair for each lost human,
// then keep accepting new authority commits on the resumed connection.
fn finish_failed_peer_migration(
    early: &mut SessionLink,
    late: &mut SessionLink,
    left: &mut TestSession,
    right: &mut TestSession,
    absent_player: usize,
) {
    wait_for_handoff(early, left);
    let end = Instant::now() + WAIT;
    while !early.commands.connection_ended(0) || !early.commands.connection_ended(absent_player) {
        pump(early, left);
        assert!(Instant::now() < end, "lost survivor was not removed");
        thread::sleep(Duration::from_millis(1));
    }
    remove_departed(early, left);
    while late.commands.next_enqueued < 4 {
        pump(late, right);
        assert!(Instant::now() < end, "remaining survivor did not resume");
        thread::sleep(Duration::from_millis(1));
    }
    for session in [&*left, &*right] {
        let queued = session.queue.snapshot().unwrap();
        assert_eq!(queued.len(), 4);
        for player in [0, absent_player] {
            assert_eq!(
                queued
                    .iter()
                    .filter(|entry| matches!(entry.4,
                live_commands::Command::OutcomeNotice { player: p, reason: 3 }
                    if *p == player as i32))
                    .count(),
                1
            );
            assert_eq!(
                queued
                    .iter()
                    .filter(|entry| matches!(entry.4,
                        live_commands::Command::Eliminate { slot } if *slot == player
                    ))
                    .count(),
                1
            );
        }
    }
    let new_owner = early
        .commands
        .owners
        .iter()
        .position(|&peer| peer == Some(early.commands.local_peer))
        .unwrap() as u8
        + 1;
    early
        .commands
        .submit(
            &early.worker,
            live_commands::Command::PropertyTransfer {
                category: 7,
                owner: new_owner,
                amount: 500,
            },
            &mut left.queue,
            &mut left.world.city.categories,
            Targets::default(),
            10,
        )
        .unwrap();
    while late.commands.next_enqueued < 5 {
        pump(late, right);
        assert!(Instant::now() < end, "resumed commits stopped");
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(early.commands.next_enqueued, 5);
    for session in [&*left, &*right] {
        assert!(matches!(session.queue.snapshot().unwrap()[4].4,
            live_commands::Command::PropertyTransfer { category: 7, owner, amount: 500 } if *owner == new_owner
        ));
    }
    assert_eq!(early.commands.authority, late.commands.authority);
    assert!(!early.worker.host_lost());
    assert!(!late.worker.host_lost());
}

#[test]
fn a_survivor_closing_after_resume_does_not_abort_the_other_survivors() {
    use std::io::Write;
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (host, mut clients) = worker::tests::playing_peers(3);
    let (closer, closer_peer) = clients.pop().unwrap();
    let (late, late_peer) = clients.pop().unwrap();
    let (early, early_peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let owners = [
        Some(0),
        Some(early_peer),
        Some(late_peer),
        Some(closer_peer),
    ];
    let mut early = three_link(early, early_peer, &owners);
    let mut late = three_link(late, late_peer, &owners);
    let mut left = four_session(&image, &board, 1);
    let mut right = four_session(&image, &board, 2);
    let state = early.worker.gameplay_owner().lock().unwrap();
    let address = state
        .directory
        .iter()
        .find(|e| e.0 == early_peer)
        .unwrap()
        .2;
    let session = state.session.unwrap();
    drop(state);
    // The closer's real worker stays unbound, so only this raw Resume reaches
    // the successor. Close both directions before the standby reply arrives.
    let mut socket = std::net::TcpStream::connect(address).unwrap();
    socket
        .write_all(
            &crate::network::codec::encode(&crate::network::Frame {
                session,
                sequence: 0,
                message: Message::Resume {
                    slot: closer_peer,
                    next_enqueued: 0,
                    deadline: 25,
                },
            })
            .unwrap(),
        )
        .unwrap();
    socket.shutdown(std::net::Shutdown::Both).unwrap();
    drop(socket);
    drop(host);
    finish_failed_peer_migration(&mut early, &mut late, &mut left, &mut right, 3);
    drop(closer);
}

#[test]
fn candidate_closing_after_accept_elects_the_next_survivor_and_removes_the_candidate() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (host, mut clients) = worker::tests::playing_peers(3);
    let (late, late_peer) = clients.pop().unwrap();
    let (early, early_peer) = clients.pop().unwrap();
    let (candidate, candidate_peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let responder =
        worker::tests::replace_standby_candidate(&[&early, &late], candidate_peer, None);
    let owners = [
        Some(0),
        Some(candidate_peer),
        Some(early_peer),
        Some(late_peer),
    ];
    let mut early = three_link(early, early_peer, &owners);
    let mut late = three_link(late, late_peer, &owners);
    let mut left = four_session(&image, &board, 2);
    let mut right = four_session(&image, &board, 3);
    drop(candidate);
    drop(host);
    finish_failed_peer_migration(&mut early, &mut late, &mut left, &mut right, 1);
    assert_eq!(early.commands.authority, early_peer);
    responder.join().unwrap();
}

#[test]
fn ahead_survivor_is_rejected_when_no_retained_window_can_bridge_the_gap() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let (host, mut clients) = worker::tests::playing_peers(2);
    let (late, late_peer) = clients.pop().unwrap();
    let (early, early_peer) = clients.pop().unwrap();
    let hb = host.bind_world(1).unwrap();
    let owners = [Some(0), Some(early_peer), Some(late_peer)];
    let mut early = three_link(early, early_peer, &owners);
    let late = three_link(late, late_peer, &owners);
    let mut session = three_session(&image, &board, 1);
    let state = host.gameplay_owner().lock().unwrap();
    let target = crate::network::Connection {
        attempt: hb.attempt(),
        slot: late_peer,
        identity: state.peers[usize::from(late_peer)]
            .as_ref()
            .unwrap()
            .identity,
    };
    drop(state);
    for order in 0..257 {
        host.send_gameplay(
            hb,
            Some(target),
            Message::CommandCommit(Commit {
                order,
                due: 35,
                request: Request::transfer(order, transfer()),
            }),
        )
        .unwrap();
    }
    let end = Instant::now() + WAIT;
    let mut delivered = 0;
    while delivered < 257 {
        if let Some(Gameplay::Frame(ingress)) = late.worker.poll_gameplay()
            && let Message::CommandCommit(commit) = ingress.message
        {
            assert_eq!(commit.order, delivered);
            delivered += 1;
        }
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(1));
    }
    drop(host);
    wait_for_handoff(&mut early, &mut session);
    assert_eq!(
        early.commands.next_enqueued, 0,
        "never adopt an incomplete tail"
    );
    remove_promoted_departures(&mut early, &mut session);
    assert!(early.commands.connection_ended(2));
    loop {
        if let Some(worker::Update::Failed(error)) = late.worker.poll() {
            assert!(
                error.contains("every survivor's retained history"),
                "{error}"
            );
            assert!(
                late.worker
                    .validate_binding(late.binding)
                    .unwrap_err()
                    .contains("every survivor's retained history")
            );
            break;
        }
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn promoted_departure_retries_the_retained_pair_at_its_original_tick() {
    for failed_kind in [0x09, 0x0a] {
        let bytes = image_bytes();
        let image = crate::game_data::test_support::session_image(&bytes).unwrap();
        let board = crate::board::Board::from_v14(&image).unwrap();
        let mut session = TestSession::new(&image, &board);
        let (host, client, peer) = worker::tests::playing_pair(false);
        host.bind_world(1).unwrap();
        let mut link = link(client, peer);
        let mut departed = [false; crate::network::SLOTS];
        departed[0] = true;
        link.commands
            .receive_promotion(link.binding, departed)
            .unwrap();
        assert!(link.commands.take_promotion());
        crate::session::tick::promote_connection(
            &mut link,
            &mut session.world.city.pause,
            &mut session.tasks,
        )
        .unwrap();
        let mut published = Vec::new();
        assert_eq!(
            link.commands.remove_departed_with(
                &session.roster.manager.players,
                &mut session.queue,
                &mut session.world.city.categories,
                25,
                |message| {
                    let Message::CommandCommit(commit) = message else {
                        panic!("unexpected departure message");
                    };
                    if commit.request.kind == failed_kind {
                        return Err("injected promotion publication failure".into());
                    }
                    published.push(commit);
                    Ok(())
                },
            ),
            Err("injected promotion publication failure".into())
        );
        assert_eq!(link.commands.departures.front(), Some(&0));
        assert_eq!(link.commands.advance_deadline(25), Err(Error::Phase));
        link.commands
            .remove_departed_with(
                &session.roster.manager.players,
                &mut session.queue,
                &mut session.world.city.categories,
                26,
                |message| {
                    let Message::CommandCommit(commit) = message else {
                        panic!("unexpected departure message");
                    };
                    published.push(commit);
                    Ok(())
                },
            )
            .unwrap();
        assert!(link.commands.departures.is_empty());
        assert!(link.commands.pending_departure.is_none());
        assert_eq!(published.len(), 2);
        assert_eq!(published[0].request.kind, 0x09);
        assert_eq!(published[1].request.kind, 0x0a);
        assert_eq!(published[0].order + 1, published[1].order);
        assert!(published.iter().all(|commit| commit.due == 50));
        let queue = session.queue.snapshot().unwrap();
        assert_eq!(queue.len(), 2);
        assert!(queue.iter().all(|entry| entry.1 == 50));
        // A later Lost event uses the same retained table and cannot repeat it.
        link.commands.lose_peer(0).unwrap();
        assert!(link.commands.departures.is_empty());
        assert!(link.commands.advance_deadline(26).is_ok());
    }
}

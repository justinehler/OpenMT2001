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
fn wait_for_departure(link: &mut SessionLink, session: &mut TestSession) {
    let limit = Instant::now() + WAIT;
    while !link.commands.connection_ended(0) {
        pump(link, session);
        assert!(Instant::now() < limit, "departure was not delivered");
        thread::sleep(Duration::from_millis(5));
    }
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
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    // Ordered chat confirms the final commit reached the client before EOF.
    host.submit_chat(b"final commit".to_vec(), None).unwrap();
    let limit = Instant::now() + WAIT;
    while !link.worker.chat_view().is_some_and(|view| {
        view.lines
            .iter()
            .any(|line| line.text.ends_with(b"final commit"))
    }) {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
    drop(host);
    wait_for_handoff(&mut link, &mut session);
    assert_eq!(session.queue.snapshot().unwrap().len(), 1);
    assert_eq!(link.commands.next_enqueued, 1);
    // Lost is still behind Promoted and must be admitted in the new role.
    wait_for_departure(&mut link, &mut session);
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

#[test]
fn promotion_with_a_departed_auction_bidder_resolves_once_and_keeps_ticking() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    wait_for_departure(&mut link, &mut session);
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
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    wait_for_departure(&mut link, &mut session);
    assert!(
        session
            .queue
            .snapshot()
            .unwrap()
            .iter()
            .all(|entry| entry.1 == 50)
    );
    while session.world.clock.timing[0] < 60 {
        advance(&mut link, &mut session, &image, &board);
    }
    assert!(link.commands.deadline() > 25);
    assert_eq!(session.roster.manager.players[0].bytes[0x10], 0);
}

#[test]
fn promotion_drains_old_host_barrier_as_a_client_then_closes_reason_two() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    link.worker
        .submit_chat(b"request sent".to_vec(), None)
        .unwrap();
    let limit = Instant::now() + WAIT;
    while !host.chat_view().is_some_and(|view| {
        view.lines
            .iter()
            .any(|line| line.text.ends_with(b"request sent"))
    }) {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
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
fn three_migration(reuse: bool, behind: bool, farther_deadline: bool) {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    // Deliberately deliver a longer valid old-host prefix to only the successor.
    // Its final chat is an ordered transport fence before killing the authority.
    if behind {
        let target = host.gameplay_owner().lock().unwrap().peers[usize::from(early_peer)]
            .as_ref()
            .map(|p| crate::network::Connection {
                attempt: hb.attempt(),
                slot: early_peer,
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
    host.submit_chat(b"prefix delivered".to_vec(), None)
        .unwrap();
    let limit = Instant::now() + WAIT;
    while !early.worker.chat_view().is_some_and(|v| {
        v.lines
            .iter()
            .any(|l| l.text.ends_with(b"prefix delivered"))
    }) {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
    drop(host);
    wait_for_handoff(&mut early, &mut left);
    if farther_deadline {
        assert_eq!(early.commands.deadline(), 100);
        // New commits must be due beyond every survivor's inherited grant.
        while left.world.clock.timing[0] <= 75 {
            assert_eq!(early.commands.next_enqueued, 0);
            advance(&mut early, &mut left, &image, &board);
        }
    }
    wait_for_departure(&mut early, &mut left);
    let expected = if behind { 5 } else { 2 };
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
    while left.world.clock.timing[0].min(right.world.clock.timing[0]) < 400 {
        if left.world.clock.timing[0] < 400 {
            advance(&mut early, &mut left, &image, &board);
        }
        if right.world.clock.timing[0] < 400 {
            advance(&mut late, &mut right, &image, &board);
        }
        assert!(Instant::now() < limit, "survivors stopped ticking");
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(left.world.clock.timing[0], right.world.clock.timing[0]);
    assert_eq!(left.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(right.roster.manager.players[0].bytes[0x10], 0);
    assert_eq!(left.applied, right.applied);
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
    three_migration(false, false, false);
}
#[test]
fn behind_survivor_receives_the_successors_retained_commit_tail() {
    three_migration(false, true, false);
}
#[test]
fn three_humans_choose_admission_rank_after_slot_reuse() {
    three_migration(true, false, false);
}

#[test]
fn migration_removes_a_no_show_after_the_resume_window() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    wait_for_departure(&mut early, &mut session);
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
    three_migration(false, false, true);
}

#[test]
fn failed_successor_connect_falls_back_to_the_next_admission_rank() {
    let bytes = image_bytes();
    let image = crate::pe::PeImage::parse(&bytes).unwrap();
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
    wait_for_departure(&mut late, &mut session);
    assert!(late.commands.connection_ended(1));
    assert_eq!(session.queue.snapshot().unwrap().len(), 4);
}

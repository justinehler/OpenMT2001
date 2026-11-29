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
fn three_humans_do_not_promote_when_the_host_drops() {
    let (host, mut clients) = worker::tests::playing_peers(2);
    host.bind_world(1).unwrap();
    let (client, _) = clients.pop().unwrap();
    client.bind_world(2).unwrap();
    drop(host);
    let limit = Instant::now() + WAIT;
    while !client.host_lost() {
        assert!(Instant::now() < limit);
        thread::sleep(Duration::from_millis(5));
    }
    while let Some(item) = client.poll_gameplay() {
        assert!(!matches!(item, Gameplay::Promoted { .. }));
    }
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

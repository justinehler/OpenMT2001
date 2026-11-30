//! Peer loss during play over the real loopback workers (0x4e2740 -> 0x450670).
//! The departed client's final request is admitted first; the authority then
//! schedules status `(player, 3)` and removal for the same Total+25 on itself
//! and every remaining client.
use super::*;
use std::{
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(60);
/// Below the first ceiling (25), so no grant closes the pumping tick.
const TICK: u32 = 10;

/// A session with a third human row (compact owner 3) and Total at `TICK`.
fn three_humans(image: &crate::pe::PeImage<'_>, board: &crate::board::Board) -> TestSession {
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
    session.world.clock.timing[0] = TICK;
    session
}

fn pump(
    adapter: &mut Adapter,
    worker: &crate::network::lobby::worker::Handle,
    session: &mut TestSession,
) {
    adapter
        .pump(
            worker,
            TICK,
            &mut session.queue,
            &mut session.world.city.categories,
            Targets::default(),
            &mut session.world.city.pause,
            &mut session.tasks,
        )
        .unwrap();
    adapter
        .remove_departed(
            worker,
            &session.roster.manager.players,
            &mut session.queue,
            &mut session.world.city.categories,
            TICK,
        )
        .unwrap();
}

/// (kind, due) of each queued command, in queue order.
fn queued(session: &TestSession) -> Vec<(String, u32)> {
    session
        .queue
        .snapshot()
        .unwrap()
        .iter()
        .map(|(_, due, _, _, command)| {
            let name = match command {
                live_commands::Command::PropertyTransfer {
                    category,
                    owner,
                    amount,
                } => format!("transfer {category} {owner} {amount}"),
                live_commands::Command::OutcomeNotice { player, reason } => {
                    format!("status {player} {reason}")
                }
                live_commands::Command::Eliminate { slot } => format!("removal {slot}"),
                _ => "other".into(),
            };
            (name, *due)
        })
        .collect()
}

#[test]
fn departed_client_request_then_status_and_removal_apply_identically_on_host_and_remaining_client()
{
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = three_humans(&image, &board);
    let mut right = three_humans(&image, &board);
    let (host, mut clients) = crate::network::lobby::worker::tests::playing_peers(2);
    let (remaining, remaining_peer) = clients.pop().unwrap();
    let (departing, departing_peer) = clients.pop().unwrap();
    let hb = host.bind_world(1).unwrap();
    let db = departing.bind_world(2).unwrap();
    let rb = remaining.bind_world(3).unwrap();
    // Compact owner 1 is the host, owner 2 the departing client, owner 3 the other.
    let owners = vec![Some(0), Some(departing_peer), Some(remaining_peer)];
    let mut authority = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut replica = Adapter::new(rb, false, remaining_peer, owners).unwrap();

    // Keep the final request unconsumed until the transport observes EOF.
    departing
        .send_gameplay(
            db,
            None,
            Message::CommandRequest(Request::transfer(
                0,
                Transfer {
                    category: 7,
                    owner: 2,
                    amount: 500,
                    due: 0,
                },
            )),
        )
        .unwrap();
    crate::network::lobby::worker::tests::gameplay_fence(&departing, db, &host);
    let limit = Instant::now() + WAIT;
    drop(departing);
    // Wait for the host transport to see the end of that connection before
    // the Session consumes anything: the request is now a departed peer's.
    let barrier = Message::Barrier {
        sender: 0,
        complete: 0,
    };
    while host
        .send_synchronization(hb, Some(departing_peer), barrier.clone())
        .unwrap()
    {
        assert!(Instant::now() < limit, "connection end was not observed");
        thread::sleep(Duration::from_millis(5));
    }

    let expected = vec![
        ("transfer 7 2 500".to_string(), TICK + 25),
        ("status 1 3".to_string(), TICK + 25),
        ("removal 1".to_string(), TICK + 25),
    ];
    while queued(&left) != expected || queued(&right) != expected {
        pump(&mut authority, &host, &mut left);
        pump(&mut replica, &remaining, &mut right);
        assert!(
            queued(&left).len() <= 3 && queued(&right).len() <= 3,
            "{:?} {:?}",
            queued(&left),
            queued(&right)
        );
        assert!(
            Instant::now() < limit,
            "{:?} {:?}",
            queued(&left),
            queued(&right)
        );
        thread::sleep(Duration::from_millis(5));
    }
    // A repeated loss of the same connection is ignored.
    let again = Connection {
        attempt: hb.attempt(),
        slot: departing_peer,
        identity: 0,
    };
    authority.lose(hb, again).unwrap();
    for _ in 0..5 {
        pump(&mut authority, &host, &mut left);
        pump(&mut replica, &remaining, &mut right);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(queued(&left), expected);
    assert_eq!(queued(&right), expected);
    // A client cannot request a status or removal itself.
    assert_eq!(
        replica.request(
            remaining.gameplay_owner(),
            Request::player_removal(0, 2),
            TICK,
            Targets::default()
        ),
        Err(Error::Peer)
    );

    for session in [&mut left, &mut right] {
        while session.world.clock.timing[0] < TICK + 24 {
            session.tick(&image, &board);
        }
        assert_eq!(session.world.categories[7][5], 0);
        assert_eq!(session.roster.manager.players[1].bytes[0x10], 1);
        session.tick(&image, &board);
        assert_eq!(session.world.clock.timing[0], TICK + 25);
        assert!(session.queue.snapshot().unwrap().is_empty());
        // The request applied first, then removal released that property.
        assert_eq!(session.postings.len(), 1);
        assert_eq!(session.world.ledgers.players[1].cash, 9500.);
        assert_eq!(session.world.categories[7][5], 0);
        let departed = &session.roster.manager.players[1].bytes;
        assert_eq!(departed[0x10], 0, "departed player stays inactive");
        assert_eq!(player_manager::word(departed, 0x154), 2);
        assert_eq!(departed[0x178 + 7], 0);
        // The others keep playing.
        assert_eq!(session.roster.manager.players[0].bytes[0x10], 1);
        assert_eq!(session.roster.manager.players[2].bytes[0x10], 1);
    }
    assert_eq!(left.world.city.categories, right.world.city.categories);
    assert_eq!(
        left.roster
            .manager
            .players
            .iter()
            .map(|p| &p.bytes)
            .collect::<Vec<_>>(),
        right
            .roster
            .manager
            .players
            .iter()
            .map(|p| &p.bytes)
            .collect::<Vec<_>>()
    );
    assert_eq!(left.roster.manager.bytes, right.roster.manager.bytes);
}

/// A startup loss keeps the admitted compact slots and reaches the exact
/// play-time status/removal path once the host and survivor bind their cities.
#[test]
fn startup_departure_removes_the_player_on_host_and_survivor_without_ai_takeover() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = three_humans(&image, &board);
    let mut right = three_humans(&image, &board);
    let (host, mut clients, departed) = crate::network::lobby::worker::tests::startup_departure(2);
    let (remaining, remaining_peer) = clients.pop().unwrap();
    let hb = host.bind_world(1).unwrap();
    let rb = remaining.bind_world(3).unwrap();
    let owners = vec![Some(0), Some(remaining_peer), Some(departed)];
    let mut authority = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut replica = Adapter::new(rb, false, remaining_peer, owners).unwrap();
    let expected = vec![
        ("status 2 3".to_string(), TICK + 25),
        ("removal 2".to_string(), TICK + 25),
    ];
    let limit = Instant::now() + WAIT;
    while queued(&left) != expected || queued(&right) != expected {
        pump(&mut authority, &host, &mut left);
        pump(&mut replica, &remaining, &mut right);
        assert!(queued(&left).len() <= 2 && queued(&right).len() <= 2);
        assert!(
            Instant::now() < limit,
            "{:?} {:?}",
            queued(&left),
            queued(&right)
        );
        thread::sleep(Duration::from_millis(5));
    }
    for session in [&mut left, &mut right] {
        while session.world.clock.timing[0] < TICK + 25 {
            session.tick(&image, &board);
        }
        assert!(session.queue.snapshot().unwrap().is_empty());
        let removed = &session.roster.manager.players[2].bytes;
        assert_eq!(removed[0x10], 0, "departed player stays inactive");
        assert_eq!(player_manager::word(removed, 0x154), 2);
        assert_eq!(session.roster.manager.players[0].bytes[0x10], 1);
        assert_eq!(session.roster.manager.players[1].bytes[0x10], 1);
    }
    assert_eq!(left.roster.manager.bytes, right.roster.manager.bytes);
    assert_eq!(
        left.roster
            .manager
            .players
            .iter()
            .map(|p| &p.bytes)
            .collect::<Vec<_>>(),
        right
            .roster
            .manager
            .players
            .iter()
            .map(|p| &p.bytes)
            .collect::<Vec<_>>()
    );
}

/// An already eliminated player whose connection ends gets no second status.
#[test]
fn loss_of_an_inactive_player_schedules_nothing() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = TestSession::new(&image, &board);
    left.world.clock.timing[0] = TICK;
    left.roster.manager.players[1].bytes[0x10] = 0;
    let (host, client, peer) = crate::network::lobby::worker::tests::playing_pair(false);
    let hb = host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    let mut authority = Adapter::new(hb, true, 0, vec![Some(0), Some(peer)]).unwrap();
    drop(client);
    let limit = Instant::now() + WAIT;
    while !authority.departed[usize::from(peer)] {
        authority
            .pump(
                &host,
                TICK,
                &mut left.queue,
                &mut left.world.city.categories,
                Targets::default(),
                &mut left.world.city.pause,
                &mut left.tasks,
            )
            .unwrap();
        assert!(Instant::now() < limit, "connection end was not observed");
        thread::sleep(Duration::from_millis(5));
    }
    authority
        .remove_departed(
            &host,
            &left.roster.manager.players,
            &mut left.queue,
            &mut left.world.city.categories,
            TICK,
        )
        .unwrap();
    assert!(authority.departures.is_empty());
    assert!(left.queue.snapshot().unwrap().is_empty());
}

fn retry_departure_after_publish_failure(failed_kind: u32, retry_in_pump: bool) {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = three_humans(&image, &board);
    let mut right = three_humans(&image, &board);
    let (host, mut clients) = crate::network::lobby::worker::tests::playing_peers(2);
    let (remaining, remaining_peer) = clients.pop().unwrap();
    let (departing, departing_peer) = clients.pop().unwrap();
    let hb = host.bind_world(1).unwrap();
    let rb = remaining.bind_world(3).unwrap();
    let owners = vec![Some(0), Some(departing_peer), Some(remaining_peer)];
    let mut authority = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut replica = Adapter::new(rb, false, remaining_peer, owners).unwrap();
    drop(departing);
    authority.lose_peer(departing_peer).unwrap();

    let mut attempted = Vec::new();
    let error = authority.remove_departed_with(
        &left.roster.manager.players,
        &mut left.queue,
        &mut left.world.city.categories,
        TICK,
        |message| {
            let Message::CommandCommit(commit) = &message else {
                panic!("departure published a non-command");
            };
            attempted.push(commit.clone());
            if commit.request.kind == failed_kind {
                return Err("injected publish failure".into());
            }
            host.send_gameplay(hb, None, message)
        },
    );
    assert_eq!(error, Err("injected publish failure".into()));
    assert_eq!(authority.departures.front(), Some(&departing_peer));
    let published = usize::from(failed_kind == 0x0a);
    let pending = authority.pending_departure.as_ref().unwrap();
    assert_eq!(pending.published, published);
    assert!(pending.enqueued);
    assert_eq!(attempted.len(), published + 1);
    assert_eq!(queued(&left).len(), published + 1);
    assert_eq!(authority.advance_deadline(25), Err(Error::Phase));
    // An unrelated command cannot overtake the unfinished pair.
    assert_eq!(
        authority.commit_authorized(0, Request::player_removal(2, 0), TICK + 1),
        Err(Error::Phase)
    );

    // Retry on a later tick: the successful path's original Total+25 stays
    // fixed. Exercise both explicit departure retry and normal pump recovery.
    if retry_in_pump {
        authority
            .pump(
                &host,
                TICK + 1,
                &mut left.queue,
                &mut left.world.city.categories,
                Targets::default(),
                &mut left.world.city.pause,
                &mut left.tasks,
            )
            .unwrap();
    } else {
        authority
            .remove_departed(
                &host,
                &left.roster.manager.players,
                &mut left.queue,
                &mut left.world.city.categories,
                TICK + 1,
            )
            .unwrap();
    }
    assert!(authority.pending_departure.is_none());
    assert!(authority.departures.is_empty());
    assert_eq!(authority.next_request, 2);
    assert_eq!(authority.next_commit, 2);
    assert_eq!(authority.next_enqueued, 2);
    let expected = vec![
        ("status 1 3".to_string(), TICK + 25),
        ("removal 1".to_string(), TICK + 25),
    ];
    assert_eq!(queued(&left), expected);
    let limit = Instant::now() + WAIT;
    while queued(&right) != expected {
        pump(&mut replica, &remaining, &mut right);
        assert!(queued(&right).len() <= 2);
        assert!(Instant::now() < limit, "{:?}", queued(&right));
        thread::sleep(Duration::from_millis(5));
    }
    // Extra retries and the worker's eventual loss event cannot emit a second
    // status/removal; a duplicate transport commit would fail replica pumping.
    authority.lose_peer(departing_peer).unwrap();
    for _ in 0..5 {
        pump(&mut authority, &host, &mut left);
        pump(&mut replica, &remaining, &mut right);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(queued(&left), expected);
    assert_eq!(queued(&right), expected);
    assert_eq!(replica.next_enqueued, 2);
    for session in [&mut left, &mut right] {
        while session.world.clock.timing[0] < TICK + 24 {
            session.tick(&image, &board);
        }
        assert_eq!(session.roster.manager.players[1].bytes[0x10], 1);
        session.tick(&image, &board);
        assert_eq!(session.world.clock.timing[0], TICK + 25);
        assert!(session.queue.snapshot().unwrap().is_empty());
        assert_eq!(session.roster.manager.players[1].bytes[0x10], 0);
        assert_eq!(session.roster.manager.players[0].bytes[0x10], 1);
        assert_eq!(session.roster.manager.players[2].bytes[0x10], 1);
    }
    assert_eq!(left.world.city.categories, right.world.city.categories);
    assert_eq!(left.roster.manager.bytes, right.roster.manager.bytes);
    assert_eq!(
        left.roster
            .manager
            .players
            .iter()
            .map(|p| &p.bytes)
            .collect::<Vec<_>>(),
        right
            .roster
            .manager
            .players
            .iter()
            .map(|p| &p.bytes)
            .collect::<Vec<_>>()
    );
}

#[test]
fn departure_retries_failed_status_publication_without_duplicate_enqueue() {
    retry_departure_after_publish_failure(0x09, false);
}

#[test]
fn departure_pump_retries_failed_removal_publication_without_repeating_status() {
    retry_departure_after_publish_failure(0x0a, true);
}

#[test]
fn departure_queue_backpressure_does_not_fail_the_live_pump() {
    use crate::network::lobby::worker::tests as workers;
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = three_humans(&image, &board);
    let mut right = three_humans(&image, &board);
    let (mut host, mut clients) = workers::playing_peers(2);
    let (remaining, remaining_peer) = clients.pop().unwrap();
    let (departing, departing_peer) = clients.pop().unwrap();
    let hb = host.bind_world(1).unwrap();
    let rb = remaining.bind_world(3).unwrap();
    let owners = vec![Some(0), Some(departing_peer), Some(remaining_peer)];
    let mut authority = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut replica = Adapter::new(rb, false, remaining_peer, owners).unwrap();
    drop(departing);
    authority.lose_peer(departing_peer).unwrap();

    // Keep the real worker's outgoing queue full across repeated live calls.
    // An error here makes Host::frame permanently stop the connected city.
    let capacity = workers::gameplay_capacity(&mut host, 0);
    authority
        .remove_departed(
            &host,
            &left.roster.manager.players,
            &mut left.queue,
            &mut left.world.city.categories,
            TICK,
        )
        .expect("temporary publication backpressure must retain the city");
    for _ in 0..3 {
        authority
            .pump(
                &host,
                TICK,
                &mut left.queue,
                &mut left.world.city.categories,
                Targets::default(),
                &mut left.world.city.pause,
                &mut left.tasks,
            )
            .expect("the live pump must wait for publication capacity");
        assert_eq!(queued(&left), vec![("status 1 3".into(), TICK + 25)]);
        assert_eq!(authority.next_enqueued, 1);
        assert!(authority.pending_departure.is_some());
    }
    workers::gameplay_capacity(&mut host, capacity);
    let expected = vec![
        ("status 1 3".into(), TICK + 25),
        ("removal 1".into(), TICK + 25),
    ];
    let limit = Instant::now() + WAIT;
    while queued(&right) != expected {
        pump(&mut authority, &host, &mut left);
        pump(&mut replica, &remaining, &mut right);
        assert!(
            Instant::now() < limit,
            "retained departure never reached the survivor"
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(queued(&left), expected);
    assert!(authority.pending_departure.is_none());
    assert_eq!(authority.next_enqueued, 2);
    assert_eq!(replica.next_enqueued, 2);
}

/// Link a started peer's worker as a connected start does, with the 0x450410
/// network task enabled in the session's timers.
fn session_link(
    worker: crate::network::lobby::worker::Handle,
    host: bool,
    peer: u8,
    owners: Vec<Option<u8>>,
    session: &mut TestSession,
) -> (crate::network::SessionLink, usize) {
    let binding = worker.bind_world(u64::from(peer) + 1).unwrap();
    let mut synchronization =
        crate::network::synchronization::Synchronization::new(binding, host, peer, owners.clone())
            .unwrap();
    let timer = synchronization.enable(&mut session.tasks).unwrap();
    session.controls.network_enabled = true;
    session.controls.network_override = host;
    let link = crate::network::SessionLink {
        binding,
        commands: Adapter::new(binding, host, peer, owners).unwrap(),
        synchronization,
        worker,
    };
    (link, timer)
}

/// End `link` the way every quit path does (Options > Quit, Game.End) and
/// check that this peer is now a local game: no link, network and host flags
/// clear, and its network task disabled (0x4e1db0, 0x450470).
fn quit(link: crate::network::SessionLink, timer: usize, session: &mut TestSession) {
    let mut hourly = crate::hourly::Controls {
        suppressed: false,
        world_mode: 1,
        before_six_sound: 0,
        network_enabled: true,
        network_override: link.commands.is_host(),
    };
    let mut connected = Some(link);
    crate::session::tick::end_connected(
        &mut connected,
        &session.roster.manager.players,
        Some(timer),
        &mut session.tasks,
        &mut session.controls,
        &mut hourly,
    )
    .unwrap();
    assert!(connected.is_none());
    assert!(!session.controls.network_enabled && !session.controls.network_override);
    assert!(!hourly.network_enabled && !hourly.network_override);
    assert_eq!(session.tasks[timer][0], 0, "the network task still runs");
}

/// A client that quits from Options ends its own link; the authority sees a
/// lost connection and removes that player exactly as for a dropped one:
/// status (player, 3) and removal at one Total+25 on itself and on the
/// remaining client, which both apply them there.
#[test]
fn a_client_that_quits_is_removed_on_every_remaining_peer_at_one_tick() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut left = three_humans(&image, &board);
    let mut right = three_humans(&image, &board);
    let mut gone = three_humans(&image, &board);
    let (host, mut clients) = crate::network::lobby::worker::tests::playing_peers(2);
    let (remaining, remaining_peer) = clients.pop().unwrap();
    let (departing, departing_peer) = clients.pop().unwrap();
    let hb = host.bind_world(1).unwrap();
    let rb = remaining.bind_world(3).unwrap();
    let owners = vec![Some(0), Some(departing_peer), Some(remaining_peer)];
    let mut authority = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut replica = Adapter::new(rb, false, remaining_peer, owners.clone()).unwrap();
    let (link, timer) = session_link(departing, false, departing_peer, owners, &mut gone);

    quit(link, timer, &mut gone);

    let expected = vec![
        ("status 1 3".to_string(), TICK + 25),
        ("removal 1".to_string(), TICK + 25),
    ];
    let limit = Instant::now() + WAIT;
    while queued(&left) != expected || queued(&right) != expected {
        pump(&mut authority, &host, &mut left);
        pump(&mut replica, &remaining, &mut right);
        assert!(
            queued(&left).len() <= 2 && queued(&right).len() <= 2,
            "{:?} {:?}",
            queued(&left),
            queued(&right)
        );
        assert!(
            Instant::now() < limit,
            "{:?} {:?}",
            queued(&left),
            queued(&right)
        );
        thread::sleep(Duration::from_millis(5));
    }
    for session in [&mut left, &mut right] {
        while session.world.clock.timing[0] < TICK + 24 {
            session.tick(&image, &board);
        }
        assert_eq!(session.roster.manager.players[1].bytes[0x10], 1);
        session.tick(&image, &board);
        assert_eq!(session.world.clock.timing[0], TICK + 25);
        assert!(session.queue.snapshot().unwrap().is_empty());
        let departed = &session.roster.manager.players[1].bytes;
        assert_eq!(departed[0x10], 0);
        assert_eq!(player_manager::word(departed, 0x154), 2);
        assert_eq!(session.roster.manager.players[0].bytes[0x10], 1);
        assert_eq!(session.roster.manager.players[2].bytes[0x10], 1);
    }
    assert_eq!(left.roster.manager.bytes, right.roster.manager.bytes);
}

/// Options quit closes the authority and lets both remaining humans migrate.
#[test]
fn a_host_that_quits_allows_its_clients_to_resume_on_the_successor() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (host, mut clients) = crate::network::lobby::worker::tests::playing_peers(2);
    let (client, peer) = clients.pop().unwrap();
    let other_peer = clients[0].1;
    clients[0].0.bind_world(3).unwrap();
    client.bind_world(2).unwrap();
    let (link, timer) = session_link(
        host,
        true,
        0,
        vec![Some(0), Some(peer), Some(other_peer)],
        &mut session,
    );
    assert!(!client.host_lost());

    quit(link, timer, &mut session);

    let limit = Instant::now() + WAIT;
    let mut resumed = false;
    while !resumed {
        while let Some(item) = client.poll_gameplay() {
            resumed |= matches!(item, Gameplay::Authority { slot, .. } if slot == other_peer);
        }
        assert!(!client.host_lost());
        assert!(
            Instant::now() < limit,
            "the client never resumed on its successor"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn late_departure_retry_resumes_after_its_warning_without_duplicate_enqueue() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let mut session = TestSession::new(&image, &board);
    let (_, binding, _) = owner();
    let mut adapter = Adapter::new(binding, true, 0, vec![Some(0), Some(4)]).unwrap();
    adapter.lose_peer(4).unwrap();
    assert_eq!(
        adapter.remove_departed_with(
            &session.roster.manager.players,
            &mut session.queue,
            &mut session.world.city.categories,
            TICK,
            |_| Err("injected status publication failure".into()),
        ),
        Err("injected status publication failure".into())
    );
    let mut published = Vec::new();
    // The original due tick is retained even after it has passed. The removal
    // now uses main's returning warning rather than the timed queue.
    assert_eq!(
        adapter.remove_departed_with(
            &session.roster.manager.players,
            &mut session.queue,
            &mut session.world.city.categories,
            TICK + 26,
            |message| {
                let Message::CommandCommit(commit) = message else {
                    panic!("unexpected departure message");
                };
                if commit.request.kind == 0x0a {
                    return Err("injected removal publication failure".into());
                }
                published.push(commit);
                Ok(())
            },
        ),
        Err("injected removal publication failure".into())
    );
    assert!(adapter.late_notice.is_waiting());
    adapter
        .remove_departed_with(
            &session.roster.manager.players,
            &mut session.queue,
            &mut session.world.city.categories,
            TICK + 27,
            |_| panic!("publication overtook the local warning"),
        )
        .unwrap();
    let notice = adapter.late_notice.next_request().unwrap();
    assert!(adapter.late_notice.dismiss(crate::human_dialog::Reply {
        callback: 0,
        context: notice.body,
        button: 1,
    }));
    assert!(matches!(
        adapter.take_late_ready(),
        Some(live_commands::Command::Eliminate { slot: 1 })
    ));
    adapter
        .remove_departed_with(
            &session.roster.manager.players,
            &mut session.queue,
            &mut session.world.city.categories,
            TICK + 28,
            |message| {
                let Message::CommandCommit(commit) = message else {
                    panic!("unexpected departure message");
                };
                published.push(commit);
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(adapter.next_enqueued, 2);
    assert!(adapter.pending_departure.is_none());
    assert!(adapter.departures.is_empty());
    assert!(adapter.take_late_ready().is_none());
    assert_eq!(queued(&session), vec![("status 1 3".into(), TICK + 25)]);
    assert_eq!(published.len(), 2);
    assert_eq!(published[0].request.kind, 0x09);
    assert_eq!(published[1].request.kind, 0x0a);
    assert!(published.iter().all(|commit| commit.due == TICK + 25));
}
